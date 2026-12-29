//! Pure native Rust COM WMI access (zero powershell.exe subprocesses).
//! Provides:
//! - Cached `MICommonInterface` (`ACPI\PNP0C14\MIFS_0`) method calls (`MiInterface`)
//! - `MSAcpi_ThermalZoneTemperature` fallback query
//! - `root\CIMV2` queries for system overview (`Win32_Processor`, `Win32_VideoController`,
//!   `Win32_OperatingSystem`, `Win32_PhysicalMemory`).

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};
    use windows::{
        core::{BSTR, HSTRING, PCWSTR, VARIANT},
        Win32::System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER,
                COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
            },
            Ole::{
                SafeArrayAccessData, SafeArrayCreateVector, SafeArrayDestroy, SafeArrayGetLBound,
                SafeArrayGetUBound, SafeArrayUnaccessData,
            },
            Variant::{VT_ARRAY, VT_UI1},
            Wmi::{
                IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
                WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
            },
        },
    };

    const MI_CLASS: &str = "MICommonInterface";
    const MI_INSTANCE_PATH: &str = r"MICommonInterface.InstanceName='ACPI\PNP0C14\MIFS_0'";
    const MI_METHOD: &str = "MiInterface";
    const RPC_C_AUTHN_WINNT: u32 = 10;
    const RPC_C_AUTHZ_NONE: u32 = 0;
    const RPC_E_CHANGED_MODE: i32 = 0x8001_0106_u32 as i32;

    #[repr(C)]
    struct RawVariantHeader {
        vt: u16,
        reserved1: u16,
        reserved2: u16,
        reserved3: u16,
        parray: *mut windows::Win32::System::Com::SAFEARRAY,
        reserved4: usize,
    }

    fn ensure_com_initialized() -> Result<(), String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() || hr.0 == RPC_E_CHANGED_MODE {
            Ok(())
        } else {
            Err(format!("COM 初始化失败: 0x{:08X}", hr.0 as u32))
        }
    }

    fn connect_namespace(namespace: &str) -> Result<IWbemServices, String> {
        ensure_com_initialized()?;
        let locator: IWbemLocator =
            unsafe { CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| format!("创建 WbemLocator 失败: {e}"))?;
        let ns = BSTR::from(namespace);
        let services = unsafe {
            locator.ConnectServer(
                &ns,
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
        }
        .map_err(|e| format!("连接 WMI 命名空间 {namespace} 失败: {e}"))?;
        unsafe {
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )
        }
        .map_err(|e| format!("设置 WMI 安全代理失败: {e}"))?;
        Ok(services)
    }

    struct MiHandle {
        services: IWbemServices,
        in_params_template: IWbemClassObject,
    }

    // All calls are serialized under a single Mutex. COM objects live in the MTA.
    unsafe impl Send for MiHandle {}

    impl MiHandle {
        fn connect() -> Result<Self, String> {
            let services = connect_namespace(r"root\WMI")?;
            let class_name = BSTR::from(MI_CLASS);
            let mut class_obj: Option<IWbemClassObject> = None;
            unsafe {
                services.GetObject(
                    &class_name,
                    Default::default(),
                    None,
                    Some(&mut class_obj),
                    None,
                )
            }
            .map_err(|e| format!("获取 {MI_CLASS} 失败: {e}"))?;
            let class_obj = class_obj.ok_or_else(|| format!("{MI_CLASS} 不存在"))?;
            let mut in_params: Option<IWbemClassObject> = None;
            unsafe {
                class_obj.GetMethod(
                    &HSTRING::from(MI_METHOD),
                    0,
                    &mut in_params,
                    std::ptr::null_mut(),
                )
            }
            .map_err(|e| format!("获取 {MI_METHOD} 参数定义失败: {e}"))?;
            let in_params_template =
                in_params.ok_or_else(|| format!("{MI_METHOD} 缺少输入参数模板"))?;
            Ok(Self {
                services,
                in_params_template,
            })
        }

        fn call(&self, bytes: &[u8; 32]) -> Result<Vec<u8>, String> {
            let in_params = unsafe { self.in_params_template.SpawnInstance(0) }
                .map_err(|e| format!("创建 {MI_METHOD} 参数实例失败: {e}"))?;
            unsafe {
                let sa = SafeArrayCreateVector(VT_UI1, 0, 32);
                if sa.is_null() {
                    return Err("分配 WMI SAFEARRAY 失败".into());
                }
                let mut data_ptr: *mut c_void = std::ptr::null_mut();
                if let Err(e) = SafeArrayAccessData(sa, &mut data_ptr) {
                    let _ = SafeArrayDestroy(sa);
                    return Err(format!("访问 SAFEARRAY 失败: {e}"));
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), data_ptr.cast::<u8>(), 32);
                let _ = SafeArrayUnaccessData(sa);

                let mut var = VARIANT::default();
                let header = (&mut var as *mut VARIANT).cast::<RawVariantHeader>();
                (*header).vt = VT_ARRAY.0 | VT_UI1.0;
                (*header).parray = sa;

                let put_res = in_params.Put(&HSTRING::from("InData"), 0, &var, 0);
                drop(var);
                put_res.map_err(|e| format!("写入 InData 失败: {e}"))?;

                let mut out_params: Option<IWbemClassObject> = None;
                self.services
                    .ExecMethod(
                        &BSTR::from(MI_INSTANCE_PATH),
                        &BSTR::from(MI_METHOD),
                        Default::default(),
                        None,
                        &in_params,
                        Some(&mut out_params),
                        None,
                    )
                    .map_err(|e| format!("调用 {MI_METHOD} 失败: {e}"))?;
                let out_params = out_params.ok_or_else(|| "固件未返回输出参数".to_owned())?;

                let mut out_var = VARIANT::default();
                out_params
                    .Get(&HSTRING::from("OutData"), 0, &mut out_var, None, None)
                    .map_err(|e| format!("读取 OutData 失败: {e}"))?;
                extract_byte_array(&out_var)
            }
        }
    }

    unsafe fn extract_byte_array(var: &VARIANT) -> Result<Vec<u8>, String> {
        let header = &*(var as *const VARIANT).cast::<RawVariantHeader>();
        if header.vt != (VT_ARRAY.0 | VT_UI1.0) {
            return Err("OutData 不是字节数组".into());
        }
        let sa = header.parray;
        if sa.is_null() {
            return Err("OutData 为空".into());
        }
        let lbound = SafeArrayGetLBound(sa, 1).map_err(|e| format!("SAFEARRAY lbound: {e}"))?;
        let ubound = SafeArrayGetUBound(sa, 1).map_err(|e| format!("SAFEARRAY ubound: {e}"))?;
        if ubound < lbound {
            return Ok(Vec::new());
        }
        let len = (ubound - lbound + 1) as usize;
        let mut ptr: *mut c_void = std::ptr::null_mut();
        SafeArrayAccessData(sa, &mut ptr).map_err(|e| format!("SAFEARRAY access: {e}"))?;
        let slice = std::slice::from_raw_parts(ptr.cast::<u8>(), len);
        let vec = slice.to_vec();
        let _ = SafeArrayUnaccessData(sa);
        Ok(vec)
    }

    static MI_HANDLE: OnceLock<Mutex<Option<MiHandle>>> = OnceLock::new();

    pub fn mi_call(bytes: &[u8; 32]) -> Result<Vec<u8>, String> {
        ensure_com_initialized()?;
        let lock = MI_HANDLE.get_or_init(|| Mutex::new(None));
        let mut guard = lock.lock().map_err(|_| "WMI 锁异常".to_owned())?;
        if guard.is_none() {
            *guard = Some(MiHandle::connect()?);
        }
        let res = guard.as_ref().expect("connected").call(bytes);
        if res.is_err() {
            // Reconnect once in case the WMI host recycled the session.
            *guard = None;
            if let Ok(fresh) = MiHandle::connect() {
                let retry = fresh.call(bytes);
                if retry.is_ok() {
                    *guard = Some(fresh);
                    return retry;
                }
            }
        }
        res
    }

    pub fn mi_read(method_id: u8) -> Result<u8, String> {
        let mut bytes = [0u8; 32];
        bytes[1] = 250;
        bytes[3] = method_id;
        let out = mi_call(&bytes)?;
        out.get(4)
            .copied()
            .ok_or_else(|| "固件返回数据长度不足".to_owned())
    }

    pub fn mi_write(method_id: u8, values: &[u8]) -> Result<(), String> {
        let mut bytes = [0u8; 32];
        bytes[1] = 251;
        bytes[3] = method_id;
        for (dst, src) in bytes[4..].iter_mut().zip(values.iter().copied()) {
            *dst = src;
        }
        let out = mi_call(&bytes)?;
        if out.is_empty() {
            Err("固件拒绝了指令".into())
        } else {
            Ok(())
        }
    }

    /// Reads CPU/GPU fan RPM from MICommonInterface method 13 with ValidMaxRpm=10000 filtering.
    pub fn mi_read_fans() -> Result<(Option<f64>, Option<f64>), String> {
        let mut bytes = [0u8; 32];
        bytes[1] = 250;
        bytes[3] = 13;
        let out = mi_call(&bytes)?;
        if out.len() < 8 {
            return Err("风扇转速返回数据不足".into());
        }
        let raw_gpu = (u16::from(out[5]) << 8) | u16::from(out[4]);
        let raw_cpu = (u16::from(out[7]) << 8) | u16::from(out[6]);
        let cpu = (raw_cpu < 10_000).then_some(f64::from(raw_cpu));
        let gpu = (raw_gpu < 10_000).then_some(f64::from(raw_gpu));
        Ok((cpu, gpu))
    }

    fn variant_to_string(var: &VARIANT) -> Option<String> {
        BSTR::try_from(var)
            .ok()
            .map(|b| b.to_string())
            .filter(|s| !s.is_empty())
    }

    fn variant_to_u64(var: &VARIANT) -> Option<u64> {
        u64::try_from(var)
            .ok()
            .or_else(|| variant_to_string(var)?.trim().parse::<u64>().ok())
    }

    fn query_objects(namespace: &str, wql: &str) -> Result<Vec<IWbemClassObject>, String> {
        let services = connect_namespace(namespace)?;
        let enumerator = unsafe {
            services.ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(wql),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
        }
        .map_err(|e| format!("WMI 查询失败 ({wql}): {e}"))?;
        let mut results = Vec::new();
        loop {
            let mut objects: [Option<IWbemClassObject>; 1] = [None];
            let mut returned = 0u32;
            let hr = unsafe { enumerator.Next(WBEM_INFINITE, &mut objects, &mut returned) };
            if hr.is_err() || returned == 0 {
                break;
            }
            if let Some(obj) = objects[0].take() {
                results.push(obj);
            }
        }
        Ok(results)
    }

    fn get_string(obj: &IWbemClassObject, name: &str) -> Option<String> {
        unsafe {
            let mut var = VARIANT::default();
            if obj
                .Get(&HSTRING::from(name), 0, &mut var, None, None)
                .is_err()
            {
                return None;
            }
            variant_to_string(&var).map(|s| s.trim().to_owned())
        }
    }

    fn get_u64(obj: &IWbemClassObject, name: &str) -> Option<u64> {
        unsafe {
            let mut var = VARIANT::default();
            if obj
                .Get(&HSTRING::from(name), 0, &mut var, None, None)
                .is_err()
            {
                return None;
            }
            variant_to_u64(&var)
        }
    }

    pub fn query_acpi_thermal_c() -> Option<f64> {
        let objects = query_objects(
            r"root\WMI",
            "SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature",
        )
        .ok()?;
        let mut max_temp: Option<f64> = None;
        for obj in objects {
            if let Some(raw) = get_u64(&obj, "CurrentTemperature") {
                if raw > 0 {
                    let c = (raw as f64 / 10.0) - 273.15;
                    if (0.0..=150.0).contains(&c) {
                        max_temp = Some(max_temp.map_or(c, |prev| prev.max(c)));
                    }
                }
            }
        }
        max_temp
    }

    pub fn query_cpu_clock_mhz() -> Option<f64> {
        let objects = query_objects(
            r"root\CIMV2",
            "SELECT CurrentClockSpeed FROM Win32_Processor",
        )
        .ok()?;
        let obj = objects.first()?;
        get_u64(obj, "CurrentClockSpeed")
            .filter(|v| *v > 0)
            .map(|v| v as f64)
    }

    pub fn query_nvidia_driver_date() -> Result<Option<String>, String> {
        let objects = query_objects(
            r"root\CIMV2",
            "SELECT Name, DriverDate FROM Win32_VideoController",
        )?;
        for obj in objects {
            let Some(name) = get_string(&obj, "Name") else {
                continue;
            };
            if !name.to_ascii_lowercase().contains("nvidia") {
                continue;
            }
            let Some(raw) = get_string(&obj, "DriverDate") else {
                continue;
            };
            if raw.len() >= 8 {
                return Ok(Some(format!(
                    "{}-{}-{}",
                    &raw[0..4],
                    &raw[4..6],
                    &raw[6..8]
                )));
            }
        }
        Ok(None)
    }

    pub fn query_system_overview() -> Result<crate::modules::system_info::SystemOverview, String> {
        let mut cpu_name = "未检测到 CPU".to_owned();
        let mut cpu_core_count = 0u32;
        if let Ok(cpus) = query_objects(
            r"root\CIMV2",
            "SELECT Name, NumberOfCores FROM Win32_Processor",
        ) {
            if let Some(cpu) = cpus.first() {
                if let Some(name) = get_string(cpu, "Name") {
                    cpu_name = name;
                }
                if let Some(cores) = get_u64(cpu, "NumberOfCores") {
                    cpu_core_count = cores as u32;
                }
            }
        }

        let mut gpu_name = "未检测到 GPU".to_owned();
        if let Ok(gpus) = query_objects(r"root\CIMV2", "SELECT Name FROM Win32_VideoController") {
            let names: Vec<String> = gpus.iter().filter_map(|g| get_string(g, "Name")).collect();
            if let Some(best) = names
                .iter()
                .find(|n| n.contains("NVIDIA") || n.contains("AMD Radeon RX"))
                .or_else(|| names.first())
            {
                gpu_name = best.clone();
            }
        }

        let mut os_version = "未检测到 Windows 版本".to_owned();
        if let Ok(oses) = query_objects(r"root\CIMV2", "SELECT Caption FROM Win32_OperatingSystem")
        {
            if let Some(os) = oses.first() {
                if let Some(caption) = get_string(os, "Caption") {
                    os_version = caption.replace("Microsoft", "").trim().to_owned();
                }
            }
        }

        let mut memory_info = "未检测到内存信息".to_owned();
        if let Ok(sticks) = query_objects(
            r"root\CIMV2",
            "SELECT Capacity, Speed FROM Win32_PhysicalMemory",
        ) {
            let mut total_bytes = 0u64;
            let mut speed = None;
            for stick in sticks {
                if let Some(cap) = get_u64(&stick, "Capacity") {
                    total_bytes = total_bytes.saturating_add(cap);
                }
                if speed.is_none() {
                    speed = get_u64(&stick, "Speed").filter(|s| *s > 0);
                }
            }
            if total_bytes > 0 {
                let gb = ((total_bytes as f64) / (1024.0 * 1024.0 * 1024.0)).round() as u64;
                memory_info = match speed {
                    Some(mhz) => format!("{gb} GB {mhz} MHz"),
                    None => format!("{gb} GB"),
                };
            }
        }

        Ok(crate::modules::system_info::SystemOverview {
            cpu_name,
            cpu_core_count,
            gpu_name,
            os_version,
            memory_info,
        })
    }
}

#[cfg(target_os = "windows")]
pub use windows_impl::{
    mi_read, mi_read_fans, mi_write, query_acpi_thermal_c, query_cpu_clock_mhz,
    query_nvidia_driver_date, query_system_overview,
};

#[cfg(not(target_os = "windows"))]
pub fn mi_call(_bytes: &[u8; 32]) -> Result<Vec<u8>, String> {
    Err("WMI 仅支持 Windows".into())
}
#[cfg(not(target_os = "windows"))]
pub fn mi_read(_method_id: u8) -> Result<u8, String> {
    Err("WMI 仅支持 Windows".into())
}
#[cfg(not(target_os = "windows"))]
pub fn mi_write(_method_id: u8, _values: &[u8]) -> Result<(), String> {
    Err("WMI 仅支持 Windows".into())
}
#[cfg(not(target_os = "windows"))]
pub fn mi_read_fans() -> Result<(Option<f64>, Option<f64>), String> {
    Err("WMI 仅支持 Windows".into())
}
#[cfg(not(target_os = "windows"))]
pub fn query_acpi_thermal_c() -> Option<f64> {
    None
}
#[cfg(not(target_os = "windows"))]
pub fn query_cpu_clock_mhz() -> Option<f64> {
    None
}
#[cfg(not(target_os = "windows"))]
pub fn query_nvidia_driver_date() -> Result<Option<String>, String> {
    Err("WMI 仅支持 Windows".into())
}
#[cfg(not(target_os = "windows"))]
pub fn query_system_overview() -> Result<crate::modules::system_info::SystemOverview, String> {
    Err("WMI 仅支持 Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn native_com_wmi_reads_oem_and_overview_without_powershell() {
        let overview = query_system_overview().expect("COM WMI overview failed");
        assert!(!overview.cpu_name.is_empty());
        assert!(overview.cpu_core_count > 0);
        let temp = mi_read(22);
        let fans = mi_read_fans();
        eprintln!(
            "COM WMI CPU={} | temp={:?} | fans={:?}",
            overview.cpu_name, temp, fans
        );
    }
}
