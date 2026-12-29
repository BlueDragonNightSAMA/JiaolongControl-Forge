//! Minimal PawnIO/RyzenSMU bridge used by the GPUI migration.
//! The PawnIO kernel driver is installed by the user; this module only loads
//! the user-mode library and the bundled RyzenSMU script on first use.

use std::{
    ffi::{c_char, c_void, CString, OsStr},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

#[cfg(target_os = "windows")]
use std::os::windows::ffi::OsStrExt;

const SCRIPT: &[u8] = include_bytes!("../../../JiaoLongControl/Drivers/PawnIO/RyzenSMU.bin");
const AMD17_SCRIPT: &[u8] =
    include_bytes!("../../../JiaoLongControl/Drivers/PawnIO/AMDFamily17.bin");

type OpenFn = unsafe extern "system" fn(*mut *mut c_void) -> i32;
type LoadFn = unsafe extern "system" fn(*mut c_void, *const u8, usize) -> i32;
type ExecuteFn = unsafe extern "system" fn(
    *mut c_void,
    *const c_char,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type CloseFn = unsafe extern "system" fn(*mut c_void) -> i32;

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

struct PawnIo {
    module: *mut c_void,
    handle: *mut c_void,
    execute: ExecuteFn,
    close: CloseFn,
}

unsafe impl Send for PawnIo {}

#[cfg(target_os = "windows")]
fn reg_key_exists(sub_key: &str) -> bool {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: isize,
            sub_key: *const u16,
            options: u32,
            sam: u32,
            result: *mut isize,
        ) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as isize;
    const KEY_READ: u32 = 0x20019;
    let wide: Vec<u16> = sub_key.encode_utf16().chain(Some(0)).collect();
    let mut handle: isize = 0;
    let status =
        unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide.as_ptr(), 0, KEY_READ, &mut handle) };
    if status == 0 {
        unsafe { RegCloseKey(handle) };
        true
    } else {
        false
    }
}

#[cfg(target_os = "windows")]
fn reg_read_string(sub_key: &str, value_name: &str) -> Option<String> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: isize,
            sub_key: *const u16,
            value: *const u16,
            flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    let sub: Vec<u16> = sub_key.encode_utf16().chain(Some(0)).collect();
    let val: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 260];
    let mut byte_len = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut byte_len,
        )
    };
    if status != 0 {
        return None;
    }
    let units = (byte_len as usize / 2).min(buf.len());
    let end = buf[..units].iter().position(|&c| c == 0).unwrap_or(units);
    Some(String::from_utf16_lossy(&buf[..end]).trim().to_owned())
}

pub fn is_pawnio_installed() -> bool {
    #[cfg(target_os = "windows")]
    {
        let has_dll = pawnio_candidates().into_iter().any(|path| path.is_file());
        let has_service = reg_key_exists(r"SYSTEM\CurrentControlSet\Services\PawnIO");
        has_dll && has_service
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

fn pawnio_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("Drivers").join("PawnIO").join("PawnIOLib.dll"));
        }
    }
    #[cfg(target_os = "windows")]
    if let Some(location) = reg_read_string(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO",
        "InstallLocation",
    ) {
        if !location.is_empty() {
            candidates.push(PathBuf::from(location).join("PawnIOLib.dll"));
        }
    }
    candidates.push(
        PathBuf::from(
            std::env::var_os("ProgramFiles")
                .unwrap_or_else(|| OsStr::new("C:\\Program Files").into()),
        )
        .join("PawnIO")
        .join("PawnIOLib.dll"),
    );
    candidates
}

impl PawnIo {
    fn load() -> Result<Self, String> {
        Self::load_script(SCRIPT, "RyzenSMU.bin")
    }

    fn load_script(script: &[u8], script_name: &str) -> Result<Self, String> {
        if !cfg!(target_os = "windows") {
            return Err("Ryzen SMU 仅支持 Windows".into());
        }
        let module = pawnio_candidates()
            .into_iter()
            .find_map(|path| {
                if !Path::new(&path).is_file() {
                    return None;
                }
                let wide = path
                    .as_os_str()
                    .encode_wide()
                    .chain(Some(0))
                    .collect::<Vec<_>>();
                let module = unsafe { LoadLibraryW(wide.as_ptr()) };
                (!module.is_null()).then_some(module)
            })
            .ok_or_else(|| {
                "未找到 PawnIOLib.dll，请从 https://pawnio.eu/ 安装 PawnIO".to_owned()
            })?;
        let open: OpenFn = unsafe { get_export(module, "pawnio_open")? };
        let load: LoadFn = unsafe { get_export(module, "pawnio_load")? };
        let execute: ExecuteFn = unsafe { get_export(module, "pawnio_execute")? };
        let close: CloseFn = unsafe { get_export(module, "pawnio_close")? };
        let mut handle = std::ptr::null_mut();
        let result = unsafe { open(&mut handle) };
        if result != 0 || handle.is_null() {
            unsafe { FreeLibrary(module) };
            return Err("PawnIO 驱动服务未连接，请先安装并启动 PawnIO".into());
        }
        let result = unsafe { load(handle, script.as_ptr(), script.len()) };
        if result != 0 {
            unsafe {
                close(handle);
                FreeLibrary(module);
            }
            return Err(format!("加载 {script_name} 失败，错误码 0x{result:X}"));
        }
        Ok(Self {
            module,
            handle,
            execute,
            close,
        })
    }

    fn execute(&self, name: &str, inputs: &[u64], output_count: usize) -> Result<Vec<u64>, String> {
        let name = CString::new(name).map_err(|_| "PawnIO 函数名无效".to_owned())?;
        let mut output = vec![0_u64; output_count];
        let mut returned = 0_usize;
        let result = unsafe {
            (self.execute)(
                self.handle,
                name.as_ptr(),
                inputs.as_ptr(),
                inputs.len(),
                output.as_mut_ptr(),
                output.len(),
                &mut returned,
            )
        };
        if result != 0 {
            return Err(format!("PawnIO {name:?} 执行失败，错误码 0x{result:X}"));
        }
        Ok(output)
    }
}

impl Drop for PawnIo {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.handle);
            FreeLibrary(self.module);
        }
    }
}

unsafe fn get_export<T>(module: *mut c_void, name: &str) -> Result<T, String> {
    let name = CString::new(name).map_err(|_| "导出函数名无效".to_owned())?;
    let ptr = GetProcAddress(module, name.as_ptr());
    if ptr.is_null() {
        return Err(format!("PawnIO 缺少导出函数 {name:?}"));
    }
    Ok(std::mem::transmute_copy(&ptr))
}

static PAWNIO: OnceLock<Mutex<Option<PawnIo>>> = OnceLock::new();
static PAWNIO_MSR: OnceLock<Mutex<Option<PawnIo>>> = OnceLock::new();

fn with_pawnio<T>(action: impl FnOnce(&PawnIo) -> Result<T, String>) -> Result<T, String> {
    let lock = PAWNIO.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().map_err(|_| "PawnIO 锁异常".to_owned())?;
    if guard.is_none() {
        *guard = Some(PawnIo::load()?);
    }
    action(guard.as_ref().expect("PawnIO initialized"))
}

fn with_msr<T>(action: impl FnOnce(&PawnIo) -> Result<T, String>) -> Result<T, String> {
    let lock = PAWNIO_MSR.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().map_err(|_| "PawnIO MSR 锁异常".to_owned())?;
    if guard.is_none() {
        *guard = Some(PawnIo::load_script(AMD17_SCRIPT, "AMDFamily17.bin")?);
    }
    action(guard.as_ref().expect("PawnIO MSR initialized"))
}

pub fn read_msr(index: u32) -> Result<u64, String> {
    with_msr(|pawnio| {
        let out = pawnio.execute("ioctl_read_msr", &[u64::from(index)], 1)?;
        Ok(out[0])
    })
}

/// Pure-Rust AMD Family 17h/19h MSR sensor reader (Package Power, Core VID Voltage, Dynamic Clock).
/// Zero C#, zero PowerShell, zero external binaries.
#[derive(Default)]
pub struct CpuMsrTelemetry {
    energy_unit: Option<f64>,
    prev_energy: Option<(u32, std::time::Instant)>,
    prev_perf: Option<(u64, u64)>,
    base_mhz: Option<f64>,
    failed_once: bool,
    last_retry: Option<std::time::Instant>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct CpuMsrReading {
    pub package_power_watts: Option<f64>,
    pub core_voltage_v: Option<f64>,
    pub core_clock_mhz: Option<f64>,
}

impl CpuMsrTelemetry {
    pub fn sample(&mut self, fallback_base_mhz: Option<f64>) -> CpuMsrReading {
        const MSR_MPERF: u32 = 0x0000_00E7;
        const MSR_APERF: u32 = 0x0000_00E8;
        const MSR_PSTATE_0: u32 = 0xC001_0064;
        const MSR_COFVID_STATUS: u32 = 0xC001_0293;
        const MSR_RAPL_PWR_UNIT: u32 = 0xC001_0299;
        const MSR_PKG_ENERGY_STAT: u32 = 0xC001_029B;

        if self.failed_once
            && self
                .last_retry
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(10))
        {
            return CpuMsrReading::default();
        }

        let mut reading = CpuMsrReading::default();

        // 1) Package Power via AMD RAPL energy counter delta.
        if self.energy_unit.is_none() {
            match read_msr(MSR_RAPL_PWR_UNIT) {
                Ok(unit_msr) => {
                    let esu = ((unit_msr >> 8) & 0x1F) as i32;
                    self.energy_unit = Some(0.5_f64.powi(esu));
                    self.failed_once = false;
                }
                Err(_) => {
                    self.failed_once = true;
                    self.last_retry = Some(std::time::Instant::now());
                    return CpuMsrReading::default();
                }
            }
        }
        if let Some(unit) = self.energy_unit {
            if let Ok(energy_raw) = read_msr(MSR_PKG_ENERGY_STAT) {
                let counter = (energy_raw & 0xFFFF_FFFF) as u32;
                let now = std::time::Instant::now();
                if let Some((prev, prev_at)) = self.prev_energy {
                    let elapsed = now.duration_since(prev_at).as_secs_f64();
                    if elapsed >= 0.1 {
                        let delta = counter.wrapping_sub(prev);
                        let watts = (f64::from(delta) * unit) / elapsed;
                        if (0.0..=400.0).contains(&watts) {
                            reading.package_power_watts = Some(watts);
                        }
                        self.prev_energy = Some((counter, now));
                    }
                } else {
                    self.prev_energy = Some((counter, now));
                }
            }
        }

        // 2) Core Voltage + Clock via MSR_COFVID_STATUS (0xC001_0293).
        if let Ok(cofvid) = read_msr(MSR_COFVID_STATUS) {
            let eax = (cofvid & 0xFFFF_FFFF) as u32;
            let fid = eax & 0xFF;
            let dfs_id = (eax >> 8) & 0x3F;
            let vid = (eax >> 14) & 0xFF;

            // Zen 4 / Dragon Range (Family 19h Model 0x61 = AM5/FL1) uses SVI3; older uses SVI2.
            let voltage = if matches!(family(), Family::Am5) {
                // SVI3: 0.245 + 0.005 * vid (or 1.55 - 0.00625 * vid if out of SVI3 range)
                let svi3 = 0.245 + 0.005 * f64::from(vid);
                let svi2 = 1.550 - 0.00625 * f64::from(vid);
                if (0.35..=1.65).contains(&svi3) {
                    Some(svi3)
                } else if (0.35..=1.65).contains(&svi2) {
                    Some(svi2)
                } else {
                    None
                }
            } else {
                let svi2 = 1.550 - 0.00625 * f64::from(vid);
                (0.35..=1.65).contains(&svi2).then_some(svi2)
            };
            reading.core_voltage_v = voltage;

            if fid > 0 && dfs_id > 0 {
                let mhz = 200.0 * f64::from(fid) / f64::from(dfs_id);
                if (200.0..=7500.0).contains(&mhz) {
                    reading.core_clock_mhz = Some(mhz);
                }
            }
        }

        // 3) Effective dynamic clock via APERF/MPERF delta (more responsive than COFVID under boost).
        if self.base_mhz.is_none() {
            if let Ok(p0) = read_msr(MSR_PSTATE_0) {
                let fid = (p0 & 0xFF) as u32;
                let dfs_id = ((p0 >> 8) & 0x3F) as u32;
                if fid > 0 && dfs_id > 0 {
                    let base = 200.0 * f64::from(fid) / f64::from(dfs_id);
                    if (500.0..=6000.0).contains(&base) {
                        self.base_mhz = Some(base);
                    }
                }
            }
            if self.base_mhz.is_none() {
                self.base_mhz = fallback_base_mhz;
            }
        }
        if let (Some(base), Ok(aperf), Ok(mperf)) =
            (self.base_mhz, read_msr(MSR_APERF), read_msr(MSR_MPERF))
        {
            if let Some((prev_a, prev_m)) = self.prev_perf {
                let da = aperf.wrapping_sub(prev_a);
                let dm = mperf.wrapping_sub(prev_m);
                if dm > 0 {
                    let eff = base * (da as f64 / dm as f64);
                    if (200.0..=7500.0).contains(&eff) {
                        reading.core_clock_mhz = Some(eff);
                    }
                }
            }
            self.prev_perf = Some((aperf, mperf));
        }

        reading
    }
}

#[derive(Debug, Clone, Copy)]
enum Family {
    Fp6,
    Fp7,
    Am5,
}

fn family() -> Family {
    #[cfg(target_os = "windows")]
    let (identifier, brand) = (
        reg_read_string(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "Identifier",
        )
        .unwrap_or_default(),
        reg_read_string(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        )
        .unwrap_or_default(),
    );
    #[cfg(not(target_os = "windows"))]
    let (identifier, brand) = (String::new(), String::new());
    if identifier.contains("Family 25 Model 80")
        || identifier.contains("Family 23 Model 60")
        || identifier.contains("Family 23 Model 68")
        || brand.contains("5800")
        || brand.contains("5900")
        || brand.contains("5600")
        || brand.contains("4800")
        || brand.contains("4600")
    {
        Family::Fp6
    } else if identifier.contains("Family 25 Model 44")
        || identifier.contains("Family 25 Model 75")
        || identifier.contains("Family 25 Model 78")
        || identifier.contains("Family 25 Model 7B")
        || brand.contains("7735")
        || brand.contains("6800")
        || brand.contains("6900")
        || brand.contains("7840")
        || brand.contains("7940")
        || brand.contains("8840")
        || brand.contains("8845")
    {
        Family::Fp7
    } else {
        Family::Am5
    }
}

fn mailbox(is_mp1: bool) -> (u32, u32, u32) {
    match (family(), is_mp1) {
        (Family::Fp6, true) => (0x3B10528, 0x3B10564, 0x3B10998),
        (Family::Fp6, false) => (0x03B10A20, 0x03B10A80, 0x03B10A88),
        (Family::Fp7, true) => (0x3B10528, 0x3B10578, 0x3B10998),
        (Family::Fp7, false) => (0x03B10A20, 0x03B10A80, 0x03B10A88),
        (Family::Am5, true) => (0x3B10530, 0x3B1057C, 0x3B109C4),
        (Family::Am5, false) => (0x03B10524, 0x03B10570, 0x03B10A40),
    }
}

fn send(cmd: u32, arg: u32, mp1: bool, label: &str) -> Result<(), String> {
    with_pawnio(|pawnio| {
        let (_, response, argument) = mailbox(mp1);
        let mut response_value = 0;
        for _ in 0..8096 {
            response_value =
                pawnio.execute("ioctl_read_smu_register", &[response as u64], 1)?[0] as u32;
            if response_value != 0 {
                break;
            }
        }
        if response_value == 0 {
            return Err(format!("{label}：SMU 忙碌超时"));
        }
        pawnio.execute("ioctl_write_smu_register", &[response as u64, 0], 0)?;
        pawnio.execute(
            "ioctl_write_smu_register",
            &[argument as u64, arg as u64],
            0,
        )?;
        for index in 1..6 {
            pawnio.execute(
                "ioctl_write_smu_register",
                &[(argument + index * 4) as u64, 0],
                0,
            )?;
        }
        pawnio.execute(
            "ioctl_write_smu_register",
            &[mailbox(mp1).0 as u64, cmd as u64],
            0,
        )?;
        for _ in 0..8096 {
            response_value =
                pawnio.execute("ioctl_read_smu_register", &[response as u64], 1)?[0] as u32;
            if response_value != 0 {
                break;
            }
        }
        match response_value {
            1 => Ok(()),
            0xFD => Err(format!("{label}：条件不满足")),
            0xFC => Err(format!("{label}：指令被拒绝")),
            0xFE => Err(format!("{label}：未知指令")),
            value => Err(format!("{label}：SMU 错误码 0x{value:X}")),
        }
    })
}

pub const MIN_CURVE_OPTIMIZER: i32 = -100;
pub const MAX_CURVE_OPTIMIZER: i32 = 100;

pub fn set_curve_optimizer_all(value: i32) -> Result<(), String> {
    let value = value.clamp(MIN_CURVE_OPTIMIZER, MAX_CURVE_OPTIMIZER);
    let arg = (value as u32) & 0xFFFFF;
    match family() {
        Family::Fp6 => send(0x55, arg, true, "Curve Optimizer 全核")
            .or_else(|_| send(0xB1, arg, false, "Curve Optimizer 全核")),
        Family::Fp7 => send(0x4C, arg, true, "Curve Optimizer 全核")
            .or_else(|_| send(0x5D, arg, false, "Curve Optimizer 全核")),
        Family::Am5 => send(0x36, arg, true, "Curve Optimizer 全核")
            .or_else(|_| send(0x07, arg, false, "Curve Optimizer 全核")),
    }
}

pub fn set_curve_optimizer_per_core(core: u32, value: i32) -> Result<(), String> {
    let value = value.clamp(MIN_CURVE_OPTIMIZER, MAX_CURVE_OPTIMIZER);
    let arg = (core << 20) | ((value as u32) & 0xFFFFF);
    match family() {
        Family::Fp6 => send(0x54, arg, true, "Curve Optimizer 分核")
            .or_else(|_| send(0x52, arg, false, "Curve Optimizer 分核")),
        Family::Fp7 => send(0x4B, arg, true, "Curve Optimizer 分核")
            .or_else(|_| send(0x53, arg, false, "Curve Optimizer 分核")),
        Family::Am5 => {
            let margin = ((if value < 0 { 0x100000 } else { 0 }) + value as u32) & 0xFFFF;
            let arg = ((core / 8) << 28) | ((core % 8) << 20) | margin;
            send(0x35, arg, true, "Curve Optimizer 分核")
                .or_else(|_| send(0x06, arg, false, "Curve Optimizer 分核"))
        }
    }
}

pub const MIN_POWER_W: i32 = 15;
pub const MAX_POWER_W: i32 = 200;
pub const MIN_TIME_S: i32 = 10;
pub const MAX_TIME_S: i32 = 3600;
pub const MIN_CURRENT_MA: i32 = 20_000;
pub const MAX_CURRENT_MA: i32 = 300_000;
pub const MIN_TEMP_C: i32 = 40;
pub const MAX_TEMP_C: i32 = 115;
pub const MIN_PBO_SCALAR: i32 = 1;
pub const MAX_PBO_SCALAR: i32 = 10;
pub const MIN_OC_CLK_MHZ: i32 = -500;
pub const MAX_OC_CLK_MHZ: i32 = 500;
/// Absolute voltage floor (mV) to prevent starving/freezing the CPU when writing OC voltage.
pub const MIN_OC_VOLT_MV: i32 = 800;
pub const MAX_OC_VOLT_MV: i32 = 1550;
pub const DEFAULT_START_OC_VOLT_MV: i32 = 1000;

pub fn validate_power_and_oc_parameters(
    stapm_limit: i32,
    stapm_time: i32,
    fast_limit: i32,
    slow_limit: i32,
    slow_time: i32,
    ppt_limit_rsmu: i32,
    vrm_current_mp1: i32,
    vrm_current_rsmu: i32,
    edc_limit_mp1: i32,
    edc_limit_rsmu: i32,
    temp_limit_mp1: i32,
    temp_limit_rsmu: i32,
    pbo_scalar: i32,
    oc_clk: i32,
    oc_volt: i32,
) -> Result<(), String> {
    for (label, value, min, max, unit) in [
        ("STAPM", stapm_limit, MIN_POWER_W, MAX_POWER_W, "W"),
        ("STAPM 时间", stapm_time, MIN_TIME_S, MAX_TIME_S, "s"),
        ("Fast", fast_limit, MIN_POWER_W, MAX_POWER_W, "W"),
        ("Slow", slow_limit, MIN_POWER_W, MAX_POWER_W, "W"),
        ("Slow 时间", slow_time, MIN_TIME_S, MAX_TIME_S, "s"),
        ("PPT", ppt_limit_rsmu, MIN_POWER_W, MAX_POWER_W, "W"),
        (
            "VRM MP1",
            vrm_current_mp1,
            MIN_CURRENT_MA,
            MAX_CURRENT_MA,
            "mA",
        ),
        (
            "VRM RSMU",
            vrm_current_rsmu,
            MIN_CURRENT_MA,
            MAX_CURRENT_MA,
            "mA",
        ),
        (
            "EDC MP1",
            edc_limit_mp1,
            MIN_CURRENT_MA,
            MAX_CURRENT_MA,
            "mA",
        ),
        (
            "EDC RSMU",
            edc_limit_rsmu,
            MIN_CURRENT_MA,
            MAX_CURRENT_MA,
            "mA",
        ),
        ("温度 MP1", temp_limit_mp1, MIN_TEMP_C, MAX_TEMP_C, "°C"),
        ("温度 RSMU", temp_limit_rsmu, MIN_TEMP_C, MAX_TEMP_C, "°C"),
        ("PBO", pbo_scalar, MIN_PBO_SCALAR, MAX_PBO_SCALAR, "×"),
        ("核心电压", oc_volt, MIN_OC_VOLT_MV, MAX_OC_VOLT_MV, "mV"),
    ] {
        if value != 0 && (value < min || value > max) {
            return Err(format!(
                "{label} 须在 {min}–{max} {unit} 之间（或设为 0 保持固件默认），已取消整组写入"
            ));
        }
    }
    if oc_clk < MIN_OC_CLK_MHZ || oc_clk > MAX_OC_CLK_MHZ {
        return Err(format!(
            "核心频率偏移超出允许范围 {MIN_OC_CLK_MHZ}..={MAX_OC_CLK_MHZ} MHz，已取消整组写入"
        ));
    }
    Ok(())
}

pub fn set_power_and_oc_parameters(
    stapm_limit: i32,
    stapm_time: i32,
    fast_limit: i32,
    slow_limit: i32,
    slow_time: i32,
    ppt_limit_rsmu: i32,
    vrm_current_mp1: i32,
    vrm_current_rsmu: i32,
    edc_limit_mp1: i32,
    edc_limit_rsmu: i32,
    temp_limit_mp1: i32,
    temp_limit_rsmu: i32,
    pbo_scalar: i32,
    oc_clk: i32,
    oc_volt: i32,
) -> Result<(), String> {
    validate_power_and_oc_parameters(
        stapm_limit,
        stapm_time,
        fast_limit,
        slow_limit,
        slow_time,
        ppt_limit_rsmu,
        vrm_current_mp1,
        vrm_current_rsmu,
        edc_limit_mp1,
        edc_limit_rsmu,
        temp_limit_mp1,
        temp_limit_rsmu,
        pbo_scalar,
        oc_clk,
        oc_volt,
    )?;
    // A zero in the original config means "unset / leave firmware defaults".
    // Sending zero to power, current, thermal, PBO or voltage SMU commands is
    // not a safe way to reset those controls.
    let mut failures = Vec::new();
    let family = family();
    let try_family = |fp: u32, fp7: u32, am5: u32, arg: u32, mp1: bool, label: &str| {
        let cmd = match family {
            Family::Fp6 => fp,
            Family::Fp7 => fp7,
            Family::Am5 => am5,
        };
        send(cmd, arg, mp1, label)
    };
    let try_candidates = |candidates: &[(u32, bool)], arg: u32, label: &str| {
        let mut last = None;
        for (cmd, mp1) in candidates {
            match send(*cmd, arg, *mp1, label) {
                Ok(()) => return Ok(()),
                Err(error) => last = Some(error),
            }
        }
        Err(last.unwrap_or_else(|| format!("{label} 失败")))
    };
    let mut checks = Vec::new();
    macro_rules! apply_if_set {
        ($label:literal, $value:expr, $result:expr) => {
            if $value != 0 {
                checks.push(($label, $result));
            }
        };
    }
    apply_if_set!(
        "STAPM",
        stapm_limit,
        try_candidates(
            if matches!(family, Family::Am5) {
                &[(0x4F, true)]
            } else {
                &[(0x14, true), (0x31, false)]
            },
            (stapm_limit as u32) * 1000,
            "STAPM"
        )
    );
    apply_if_set!(
        "STAPM 时间",
        stapm_time,
        try_candidates(
            if matches!(family, Family::Am5) {
                &[(0x53, true)]
            } else {
                &[(0x18, true), (0x36, false)]
            },
            stapm_time as u32,
            "STAPM 时间"
        )
    );
    apply_if_set!(
        "Fast",
        fast_limit,
        try_candidates(
            if matches!(family, Family::Am5) {
                &[(0x3E, true)]
            } else {
                &[(0x15, true), (0x32, false)]
            },
            (fast_limit as u32) * 1000,
            "Fast"
        )
    );
    apply_if_set!(
        "Slow",
        slow_limit,
        try_candidates(
            if matches!(family, Family::Am5) {
                &[(0x5F, true), (0xCB, false)]
            } else {
                &[(0x16, true), (0x33, false)]
            },
            (slow_limit as u32) * 1000,
            "Slow"
        )
    );
    apply_if_set!(
        "Slow 时间",
        slow_time,
        try_candidates(
            if matches!(family, Family::Am5) {
                &[(0x60, true)]
            } else {
                &[(0x17, true), (0x35, false)]
            },
            slow_time as u32,
            "Slow 时间"
        )
    );
    apply_if_set!(
        "PPT",
        ppt_limit_rsmu,
        try_family(
            0x33,
            0x31,
            0x56,
            (ppt_limit_rsmu as u32) * 1000,
            false,
            "PPT"
        )
    );
    apply_if_set!(
        "VRM MP1",
        vrm_current_mp1,
        try_family(0x1A, 0x1A, 0x3C, vrm_current_mp1 as u32, true, "VRM MP1")
    );
    apply_if_set!(
        "VRM RSMU",
        vrm_current_rsmu,
        try_family(0x38, 0x38, 0x57, vrm_current_rsmu as u32, false, "VRM RSMU")
    );
    apply_if_set!(
        "EDC MP1",
        edc_limit_mp1,
        try_family(0x1C, 0x1C, 0x3D, edc_limit_mp1 as u32, true, "EDC MP1")
    );
    apply_if_set!(
        "EDC RSMU",
        edc_limit_rsmu,
        try_family(0x3A, 0x3A, 0x58, edc_limit_rsmu as u32, false, "EDC RSMU")
    );
    apply_if_set!(
        "温度 MP1",
        temp_limit_mp1,
        try_family(0x19, 0x19, 0x3F, temp_limit_mp1 as u32, true, "温度 MP1")
    );
    apply_if_set!(
        "温度 RSMU",
        temp_limit_rsmu,
        try_family(0x37, 0x37, 0x59, temp_limit_rsmu as u32, false, "温度 RSMU")
    );
    apply_if_set!(
        "PBO",
        pbo_scalar,
        try_family(0x3F, 0x3E, 0x5B, pbo_scalar as u32, false, "PBO")
    );
    apply_if_set!(
        "OC 频率",
        oc_clk,
        try_family(0x19, 0x19, 0x5F, oc_clk as u32, false, "OC 频率")
    );
    apply_if_set!(
        "OC 电压",
        oc_volt,
        try_family(0x1B, 0x1B, 0x61, oc_volt as u32, false, "OC 电压")
    );
    if checks.is_empty() {
        return Ok(());
    }

    for (label, result) in checks {
        if let Err(error) = result {
            failures.push(format!("{label}: {error}"));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("；"))
    }
}

pub fn detect_core_count() -> usize {
    std::thread::available_parallelism()
        .map(|value| (value.get() / 2).max(1))
        .unwrap_or(8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn pawnio_msr_telemetry_reads_live_ryzen_metrics() {
        eprintln!("PawnIO installed: {}", is_pawnio_installed());
        eprintln!("Family: {:?}", family());
        let cofvid = read_msr(0xC001_0293);
        let p0 = read_msr(0xC001_0064);
        let rapl_unit = read_msr(0xC001_0299);
        let pkg_energy = read_msr(0xC001_029B);
        eprintln!(
            "Raw MSRs: COFVID={cofvid:X?} P0={p0:X?} RAPL_UNIT={rapl_unit:X?} PKG_ENERGY={pkg_energy:X?}"
        );
        let mut sampler = CpuMsrTelemetry::default();
        let _ = sampler.sample(Some(3000.0));
        std::thread::sleep(std::time::Duration::from_millis(200));
        let sample = sampler.sample(Some(3000.0));
        eprintln!("Sampled CPU MSR telemetry: {sample:?}");
        if is_pawnio_installed() {
            if let Some(w) = sample.package_power_watts {
                assert!((0.0..=400.0).contains(&w));
            }
            if let Some(v) = sample.core_voltage_v {
                assert!((0.35..=1.65).contains(&v));
            }
            if let Some(c) = sample.core_clock_mhz {
                assert!((200.0..=7500.0).contains(&c));
            }
        }
    }
}
