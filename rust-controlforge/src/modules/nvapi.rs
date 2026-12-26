use std::{
    ffi::{c_char, c_void, CString},
    sync::{Mutex, OnceLock},
};

#[cfg(target_os = "windows")]
use std::os::windows::ffi::OsStrExt;

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}

type QueryInterface = unsafe extern "C" fn(u32) -> *mut c_void;
type Initialize = unsafe extern "C" fn() -> i32;

struct NvApi {
    query: QueryInterface,
    initialized: bool,
}

unsafe impl Send for NvApi {}

impl NvApi {
    fn load() -> Result<Self, String> {
        if !cfg!(target_os = "windows") {
            return Err("NVAPI 仅支持 Windows".into());
        }
        let mut candidates = Vec::new();
        if let Ok(root) = std::env::var("SystemRoot") {
            candidates.push(
                std::path::PathBuf::from(root)
                    .join("System32")
                    .join("nvapi64.dll"),
            );
        }
        candidates.push(std::path::PathBuf::from("nvapi64.dll"));
        for path in candidates {
            let wide = path
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect::<Vec<_>>();
            let module = unsafe { LoadLibraryW(wide.as_ptr()) };
            if module.is_null() {
                continue;
            }
            let name = CString::new("nvapi_QueryInterface").unwrap();
            let ptr = unsafe { GetProcAddress(module, name.as_ptr()) };
            if !ptr.is_null() {
                return Ok(Self {
                    query: unsafe { std::mem::transmute_copy(&ptr) },
                    initialized: false,
                });
            }
        }
        Err("未找到 nvapi64.dll".into())
    }

    fn function<T>(&self, id: u32) -> Result<T, String> {
        let ptr = unsafe { (self.query)(id) };
        if ptr.is_null() {
            return Err(format!("NVAPI 函数 0x{id:08X} 不可用"));
        }
        Ok(unsafe { std::mem::transmute_copy(&ptr) })
    }

    fn ensure_initialized(&mut self) -> Result<(), String> {
        if !self.initialized {
            let initialize: Initialize = self.function(0x0150E828)?;
            let status = unsafe { initialize() };
            if status != 0 {
                return Err(format!("NvAPI_Initialize 失败，状态码 {status}"));
            }
            self.initialized = true;
        }
        Ok(())
    }
}

static NVAPI: OnceLock<Mutex<Option<NvApi>>> = OnceLock::new();

pub fn set_voltage_boost_percent(gpu_index: u32, percent: i32) -> Result<(), String> {
    with_nvapi(|api| {
        let (gpu, _) = physical_gpu(api, gpu_index as usize)?;
        set_voltage_boost_percent_for_gpu(api, gpu, percent.clamp(0, 100) as u32)
    })
}

const ID_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
const ID_GET_GPU_FULL_NAME: u32 = 0xCEEE_8E9F;
const ID_GET_PSTATES20: u32 = 0x6FF8_1213;
const ID_SET_PSTATES20: u32 = 0x0F4D_AE6B;
const ID_GET_CLOCK_DOMAINS_INFO: u32 = 0x64B4_3A6A;
const ID_GET_VF_POINTS_MASK: u32 = 0x507B_4B59;
const ID_GET_VF_CONTROL_TABLE: u32 = 0x23F1_B133;
const ID_SET_VF_CONTROL_TABLE: u32 = 0x0733_E009;
const ID_GET_VF_STATUS: u32 = 0x2153_7AD4;
const ID_GET_ALL_CLOCK_FREQUENCIES: u32 = 0xDCB6_16C3;
const ID_GET_ARCH_INFO: u32 = 0xD826_5D24;
const ID_GET_VOLTAGE_BOOST: u32 = 0x9DF2_3CA1;
const ID_SET_VOLTAGE_BOOST: u32 = 0xB930_6D9B;
const ID_GET_THERMAL_SETTINGS: u32 = 0xE364_0A56;
const THERMAL_SETTINGS_SIZE: usize = 68;
const NVAPI_THERMAL_TARGET_ALL: u32 = 15;
const NVAPI_THERMAL_TARGET_GPU: i32 = 1;

pub fn read_gpu_temperature_c(gpu_index: u32) -> Option<f64> {
    type GetThermalSettings = unsafe extern "C" fn(*mut c_void, u32, *mut c_void) -> i32;
    with_nvapi(|api| {
        let (gpu, _) = physical_gpu(api, gpu_index as usize)?;
        let get_thermal: GetThermalSettings = api.function(ID_GET_THERMAL_SETTINGS)?;
        let mut bytes = vec![0u8; THERMAL_SETTINGS_SIZE];
        let version = (THERMAL_SETTINGS_SIZE as u32) | (2 << 16);
        bytes[..4].copy_from_slice(&version.to_le_bytes());
        let status = unsafe {
            get_thermal(gpu, NVAPI_THERMAL_TARGET_ALL, bytes.as_mut_ptr().cast())
        };
        check_status(status, "NvAPI_GPU_GetThermalSettings")?;
        let count = read_u32(&bytes, 4)?.min(3) as usize;
        let mut fallback = None;
        for i in 0..count {
            let base = 8 + i * 20;
            let temp = read_i32(&bytes, base + 12)?;
            let target = read_i32(&bytes, base + 16)?;
            if (0..=150).contains(&temp) {
                if target == NVAPI_THERMAL_TARGET_GPU {
                    return Ok(f64::from(temp));
                }
                fallback.get_or_insert(f64::from(temp));
            }
        }
        fallback.ok_or_else(|| "未读到有效 GPU 温度".into())
    })
    .ok()
}

const DEFAULT_OFFSET_RANGE_KHZ: i32 = 1_000_000;
const CLOCK_DOMAIN_GRAPHICS: u32 = 0;
const CLOCK_DOMAIN_MEMORY: u32 = 4;
const MIN_CORE_VOLT_UV: i32 = 300_000;
const MAX_CORE_VOLT_UV: i32 = 1_300_000;
const MIN_BOOST_CLOCK_KHZ: i32 = 1_200_000;
const CONTROL_TABLE_SIZE: usize = 9_248;
const CONTROL_ENTRY_BASE: usize = 0x64;
const CONTROL_ENTRY_STRIDE: usize = 36;
const CONTROL_DELTA_OFFSET: usize = 0x18;
const STATUS_CURVE_SIZE: usize = 7_208;
const STATUS_ENTRY_BASE: usize = 0x40;
const STATUS_ENTRY_STRIDE: usize = 28;
const VF_MASK_SIZE: usize = 6_188;
const VF_MASK_BYTES: usize = 32;
const DOMAIN_INFO_SIZE: usize = 2_344;
const DOMAIN_ENTRY_BASE: usize = 0x28;
const DOMAIN_ENTRY_STRIDE: usize = 72;
const PSTATES20_SIZE: usize = 7_316;
const PSTATES20_MAX: usize = 16;
const PSTATE20_CLOCKS_MAX: usize = 8;
const PSTATE20_CLOCK_ENTRY_SIZE: usize = 44;
const PSTATE20_BASE_VOLTAGES_MAX: usize = 4;
const PSTATE20_BASE_VOLTAGE_ENTRY_SIZE: usize = 24;
const CLOCK_FREQUENCIES_SIZE: usize = 264;
const MAX_CURVE_ANCHORS: usize =
    (CONTROL_TABLE_SIZE - CONTROL_ENTRY_BASE - CONTROL_DELTA_OFFSET - 4) / CONTROL_ENTRY_STRIDE + 2;

type GpuStruct = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32;
type EnumPhysicalGpus = unsafe extern "C" fn(*mut *mut c_void, *mut i32) -> i32;
type GetGpuFullName = unsafe extern "C" fn(*mut c_void, *mut c_char) -> i32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VfPoint {
    pub millivolts: i32,
    pub megahertz: i32,
}

#[derive(Clone, Debug)]
pub struct GpuCurveStatus {
    pub gpu_name: String,
    pub supported: bool,
    pub reason: Option<String>,
    pub points: Vec<VfPoint>,
    pub core_offset_mhz: i32,
    pub core_offset_min_mhz: i32,
    pub core_offset_max_mhz: i32,
    pub memory_offset_mhz: i32,
    pub memory_offset_min_mhz: i32,
    pub memory_offset_max_mhz: i32,
    pub base_memory_clock_mhz: i32,
    pub operating_point: Option<VfPoint>,
}

pub fn get_gpu_curve_status(gpu_index: u32) -> Result<GpuCurveStatus, String> {
    let lock = NVAPI.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().map_err(|_| "NVAPI 锁异常".to_owned())?;
    if guard.is_none() {
        *guard = Some(NvApi::load()?);
    }
    let api = guard.as_mut().expect("NVAPI initialized");
    api.ensure_initialized()?;
    let (gpu, gpu_name) = physical_gpu(api, gpu_index as usize)?;

    let curve = match read_vf_curve(api, gpu) {
        Ok(curve) if curve_volts_plausible(&curve) => curve,
        Ok(_) => {
            return Ok(unsupported_curve_status(
                gpu_name,
                "V/F 曲线数据无法识别；为避免误写驱动缓冲，已禁用核心曲线调校".into(),
            ))
        }
        Err(error) => {
            return Ok(unsupported_curve_status(
                gpu_name,
                curve_unavailable_reason(api, gpu).unwrap_or(error),
            ))
        }
    };

    let (core_min_khz, core_max_khz) = core_offset_range(api, gpu);
    let deltas = get_curve_deltas(api, gpu, curve.len())?;
    let core_offset_khz = uniform_core_offset(&deltas);
    let (memory_offset_khz, memory_min_khz, memory_max_khz) = pstate_memory_offset(api, gpu)?;
    let base_memory_clock_mhz = base_memory_clock_mhz(api, gpu).unwrap_or(0);

    Ok(GpuCurveStatus {
        gpu_name,
        supported: true,
        reason: None,
        operating_point: effective_operating_point(&curve),
        points: curve,
        core_offset_mhz: core_offset_khz / 1_000,
        core_offset_min_mhz: core_min_khz / 1_000,
        core_offset_max_mhz: core_max_khz / 1_000,
        memory_offset_mhz: memory_offset_khz / 1_000,
        memory_offset_min_mhz: memory_min_khz / 1_000,
        memory_offset_max_mhz: memory_max_khz / 1_000,
        base_memory_clock_mhz,
    })
}

pub fn apply_gpu_offsets(
    gpu_index: u32,
    core_offset_mhz: i32,
    memory_offset_mhz: i32,
) -> Result<(), String> {
    with_nvapi(|api| {
        let (gpu, _) = physical_gpu(api, gpu_index as usize)?;
        let (core_min, core_max) = core_offset_range(api, gpu);
        let (_, memory_min, memory_max) = pstate_memory_offset(api, gpu)?;
        let core_khz = core_offset_mhz
            .saturating_mul(1_000)
            .clamp(core_min, core_max);
        let memory_khz = memory_offset_mhz
            .saturating_mul(1_000)
            .clamp(memory_min, memory_max);

        if core_khz == 0 {
            return set_pstate0_offsets(api, gpu, 0, memory_khz, 0);
        }

        clear_gpu_curve(api, gpu)?;
        let curve = read_vf_curve(api, gpu)?;
        if !curve_volts_plausible(&curve) {
            return Err("本 GPU 的 V/F 曲线数据无法识别，已拒绝应用核心偏移".into());
        }
        set_pstate0_offsets(api, gpu, 0, memory_khz, 0)?;

        let mut deltas = vec![0; curve.len()];
        for delta in deltas.iter_mut().skip(1) {
            *delta = core_khz;
        }
        set_curve_deltas(api, gpu, &deltas)?;
        let read_back = get_curve_deltas(api, gpu, curve.len())?;
        if read_back.iter().skip(1).any(|value| *value != core_khz) {
            let rollback = clear_gpu_curve(api, gpu)
                .err()
                .map(|error| format!("；回滚到默认值也失败：{error}"))
                .unwrap_or_else(|| "；已回滚到默认值".into());
            return Err(format!("NVAPI 曲线写入读回不一致{rollback}"));
        }
        Ok(())
    })
}

pub fn reset_gpu_curve(gpu_index: u32) -> Result<(), String> {
    with_nvapi(|api| {
        let (gpu, _) = physical_gpu(api, gpu_index as usize)?;
        clear_gpu_curve(api, gpu)
    })
}

fn with_nvapi<T>(action: impl FnOnce(&mut NvApi) -> Result<T, String>) -> Result<T, String> {
    let lock = NVAPI.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().map_err(|_| "NVAPI 锁异常".to_owned())?;
    if guard.is_none() {
        *guard = Some(NvApi::load()?);
    }
    let api = guard.as_mut().expect("NVAPI initialized");
    api.ensure_initialized()?;
    action(api)
}

fn unsupported_curve_status(gpu_name: String, reason: String) -> GpuCurveStatus {
    GpuCurveStatus {
        gpu_name,
        supported: false,
        reason: Some(reason),
        points: Vec::new(),
        core_offset_mhz: 0,
        core_offset_min_mhz: -1_000,
        core_offset_max_mhz: 1_000,
        memory_offset_mhz: 0,
        memory_offset_min_mhz: -1_000,
        memory_offset_max_mhz: 1_000,
        base_memory_clock_mhz: 0,
        operating_point: None,
    }
}

fn physical_gpu(api: &NvApi, index: usize) -> Result<(*mut c_void, String), String> {
    let enumerate: EnumPhysicalGpus = api.function(ID_ENUM_PHYSICAL_GPUS)?;
    let mut handles = [std::ptr::null_mut(); 64];
    let mut count = 0;
    let status = unsafe { enumerate(handles.as_mut_ptr(), &mut count) };
    check_status(status, "NvAPI_EnumPhysicalGPUs")?;
    let gpu = handles
        .get(index)
        .copied()
        .filter(|handle| !handle.is_null())
        .ok_or_else(|| format!("NVAPI 未找到 GPU {index}（共检测到 {count} 张）"))?;

    let get_name: GetGpuFullName = api.function(ID_GET_GPU_FULL_NAME)?;
    let mut name = [0i8; 64];
    let status = unsafe { get_name(gpu, name.as_mut_ptr()) };
    let gpu_name = if status == 0 {
        let bytes = name
            .iter()
            .take_while(|value| **value != 0)
            .map(|value| *value as u8)
            .collect::<Vec<_>>();
        String::from_utf8_lossy(&bytes).trim().to_owned()
    } else {
        "NVIDIA GPU".into()
    };
    Ok((gpu, gpu_name))
}

fn check_status(status: i32, action: &str) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{action} 失败，NVAPI 状态码 {status}"))
    }
}

fn call_raw(
    api: &NvApi,
    gpu: *mut c_void,
    function_id: u32,
    version: u32,
    claimed_size: usize,
    alloc_size: usize,
    request_mask: &[u8],
) -> Result<Vec<u8>, String> {
    if claimed_size < 4
        || claimed_size > alloc_size
        || claimed_size > 0xFFFF
        || 4usize.saturating_add(request_mask.len()) > alloc_size
    {
        return Err(format!("NVAPI 原始缓冲尺寸无效：函数 0x{function_id:08X}"));
    }

    let mut aligned = vec![0u64; alloc_size.div_ceil(8)];
    let bytes =
        unsafe { std::slice::from_raw_parts_mut(aligned.as_mut_ptr().cast::<u8>(), alloc_size) };
    bytes[..4].copy_from_slice(&((claimed_size as u32) | (version << 16)).to_le_bytes());
    bytes[4..4 + request_mask.len()].copy_from_slice(request_mask);
    let call: GpuStruct = api.function(function_id)?;
    let status = unsafe { call(gpu, bytes.as_mut_ptr().cast()) };
    check_status(status, &format!("NVAPI 函数 0x{function_id:08X}"))?;
    Ok(bytes.to_vec())
}

fn read_vf_mask(api: &NvApi, gpu: *mut c_void) -> Result<[u8; VF_MASK_BYTES], String> {
    let bytes = call_raw(
        api,
        gpu,
        ID_GET_VF_POINTS_MASK,
        1,
        VF_MASK_SIZE,
        VF_MASK_SIZE,
        &[],
    )?;
    let mut mask = [0u8; VF_MASK_BYTES];
    mask.copy_from_slice(&bytes[4..4 + VF_MASK_BYTES]);
    Ok(mask)
}

fn read_vf_curve(api: &NvApi, gpu: *mut c_void) -> Result<Vec<VfPoint>, String> {
    let mask = read_vf_mask(api, gpu)?;
    let bytes = call_raw(
        api,
        gpu,
        ID_GET_VF_STATUS,
        1,
        STATUS_CURVE_SIZE,
        STATUS_CURVE_SIZE,
        &mask,
    )?;
    let mut points = Vec::new();
    let mut last_voltage_uv = 0;
    for entry in (STATUS_ENTRY_BASE..bytes.len()).step_by(STATUS_ENTRY_STRIDE) {
        if entry + STATUS_ENTRY_STRIDE > bytes.len() {
            break;
        }
        if read_i32(&bytes, entry + 0x04)? != 0 {
            break;
        }
        let frequency_khz = read_i32(&bytes, entry + 0x08)?;
        let voltage_uv = read_i32(&bytes, entry + 0x0C)?;
        if !(MIN_CORE_VOLT_UV..=MAX_CORE_VOLT_UV).contains(&voltage_uv)
            || (points.len() > 0 && voltage_uv <= last_voltage_uv)
        {
            break;
        }
        last_voltage_uv = voltage_uv;
        points.push(VfPoint {
            millivolts: voltage_uv / 1_000,
            megahertz: frequency_khz.max(0) / 1_000,
        });
    }
    Ok(points)
}

fn curve_unavailable_reason(api: &NvApi, gpu: *mut c_void) -> Option<String> {
    let bytes = call_raw(api, gpu, ID_GET_ARCH_INFO, 2, 16, 16, &[]).ok()?;
    let architecture = read_u32(&bytes, 4).ok()?;
    if architecture < 0x130 {
        Some(format!(
            "此 NVIDIA GPU 架构为 0x{architecture:X}；逐点 V/F 曲线调校从 Pascal 代际开始提供"
        ))
    } else {
        Some("显卡驱动没有开放 V/F 曲线接口，部分笔记本 GPU 不支持此功能".into())
    }
}

fn curve_volts_plausible(curve: &[VfPoint]) -> bool {
    if curve.len() < 16 {
        return false;
    }
    for pair in curve.windows(2) {
        if pair[1].millivolts < pair[0].millivolts {
            return false;
        }
    }
    curve
        .last()
        .is_some_and(|last| last.millivolts - curve[0].millivolts >= 200 && last.millivolts >= 850)
}

fn curve_freqs_readable(curve: &[VfPoint]) -> bool {
    if curve.len() < 16 {
        return false;
    }
    let mut max_mhz = 0;
    for (index, point) in curve.iter().enumerate() {
        if !(100..=4_000).contains(&point.megahertz) {
            return false;
        }
        if index > 0 && point.megahertz < curve[index - 1].megahertz - 25 {
            return false;
        }
        max_mhz = max_mhz.max(point.megahertz);
    }
    max_mhz >= MIN_BOOST_CLOCK_KHZ / 1_000
}

fn effective_operating_point(curve: &[VfPoint]) -> Option<VfPoint> {
    if !curve_freqs_readable(curve) {
        return None;
    }
    let peak = curve.last()?.megahertz;
    let mut flat_start = curve.len() - 1;
    while flat_start > 0 && curve[flat_start - 1].megahertz == peak {
        flat_start -= 1;
    }
    if flat_start == curve.len() - 1 {
        return None;
    }
    if flat_start == 0 {
        return curve.first().cloned();
    }
    let below = &curve[flat_start - 1];
    let flat = &curve[flat_start];
    let voltage = below.millivolts.max(flat.millivolts - 5);
    let frequency = if voltage <= below.millivolts {
        below.megahertz
    } else if voltage >= flat.millivolts {
        flat.megahertz
    } else if flat.millivolts == below.millivolts {
        flat.megahertz
    } else {
        let proportion =
            (voltage - below.millivolts) as f64 / (flat.millivolts - below.millivolts) as f64;
        below.megahertz + ((flat.megahertz - below.megahertz) as f64 * proportion).round() as i32
    };
    Some(VfPoint {
        millivolts: voltage,
        megahertz: frequency,
    })
}

fn core_offset_range(api: &NvApi, gpu: *mut c_void) -> (i32, i32) {
    let Ok(bytes) = call_raw(
        api,
        gpu,
        ID_GET_CLOCK_DOMAINS_INFO,
        1,
        DOMAIN_INFO_SIZE,
        DOMAIN_INFO_SIZE,
        &[],
    ) else {
        return (-DEFAULT_OFFSET_RANGE_KHZ, DEFAULT_OFFSET_RANGE_KHZ);
    };
    let range = (DOMAIN_ENTRY_BASE..bytes.len())
        .step_by(DOMAIN_ENTRY_STRIDE)
        .take_while(|entry| entry + DOMAIN_ENTRY_STRIDE <= bytes.len())
        .find_map(|entry| {
            let domain = read_i32(&bytes, entry + 0x04).ok()?;
            let max = read_i32(&bytes, entry + 0x28).ok()?;
            let min = read_i32(&bytes, entry + 0x2C).ok()?;
            (domain == CLOCK_DOMAIN_GRAPHICS as i32 && max != 0).then_some((min, max))
        });
    let Some((raw_min, raw_max)) = range else {
        return (-DEFAULT_OFFSET_RANGE_KHZ, DEFAULT_OFFSET_RANGE_KHZ);
    };
    let scale = if raw_max == 2_000_000
        && raw_min == -2_000_000
        && gpu_architecture(api, gpu)
            .is_some_and(|architecture| (0x130..0x140).contains(&architecture))
    {
        2
    } else {
        1
    };
    (raw_min / scale, raw_max / scale)
}

fn gpu_architecture(api: &NvApi, gpu: *mut c_void) -> Option<u32> {
    let bytes = call_raw(api, gpu, ID_GET_ARCH_INFO, 2, 16, 16, &[]).ok()?;
    read_u32(&bytes, 4).ok()
}

fn get_curve_deltas(api: &NvApi, gpu: *mut c_void, count: usize) -> Result<Vec<i32>, String> {
    let count = count.min(MAX_CURVE_ANCHORS);
    let scale = curve_delta_scale(api, gpu);
    let mask = read_vf_mask(api, gpu)?;
    let bytes = call_raw(
        api,
        gpu,
        ID_GET_VF_CONTROL_TABLE,
        1,
        CONTROL_TABLE_SIZE,
        CONTROL_TABLE_SIZE,
        &mask,
    )?;
    let mut deltas = vec![0; count];
    for (anchor, delta) in deltas.iter_mut().enumerate().skip(1) {
        let position = curve_delta_position(anchor);
        *delta = read_i32(&bytes, position)? / scale;
    }
    Ok(deltas)
}

fn set_curve_deltas(api: &NvApi, gpu: *mut c_void, deltas: &[i32]) -> Result<(), String> {
    if deltas.len() > 1 && curve_delta_position(deltas.len() - 1) + 4 > CONTROL_TABLE_SIZE {
        return Err(format!("{} 个曲线点超出 NVAPI 控制表容量", deltas.len()));
    }
    let scale = curve_delta_scale(api, gpu);
    let mask = read_vf_mask(api, gpu)?;
    let mut bytes = call_raw(
        api,
        gpu,
        ID_GET_VF_CONTROL_TABLE,
        1,
        CONTROL_TABLE_SIZE,
        CONTROL_TABLE_SIZE,
        &mask,
    )?;
    for (anchor, delta) in deltas.iter().enumerate().skip(1) {
        let position = curve_delta_position(anchor);
        let raw = delta.saturating_mul(scale);
        bytes[position..position + 4].copy_from_slice(&raw.to_le_bytes());
    }
    bytes[..4].copy_from_slice(&((CONTROL_TABLE_SIZE as u32) | (1 << 16)).to_le_bytes());
    bytes[4..4 + mask.len()].copy_from_slice(&mask);
    let call: GpuStruct = api.function(ID_SET_VF_CONTROL_TABLE)?;
    let status = unsafe { call(gpu, bytes.as_mut_ptr().cast()) };
    check_status(status, "NvAPI_GPU_SetClockBoostTable")
}

fn curve_delta_position(anchor: usize) -> usize {
    CONTROL_ENTRY_BASE + (anchor - 1) * CONTROL_ENTRY_STRIDE + CONTROL_DELTA_OFFSET
}

fn curve_delta_scale(api: &NvApi, gpu: *mut c_void) -> i32 {
    let Ok(bytes) = call_raw(
        api,
        gpu,
        ID_GET_CLOCK_DOMAINS_INFO,
        1,
        DOMAIN_INFO_SIZE,
        DOMAIN_INFO_SIZE,
        &[],
    ) else {
        return 1;
    };
    let raw_range = (DOMAIN_ENTRY_BASE..bytes.len())
        .step_by(DOMAIN_ENTRY_STRIDE)
        .take_while(|entry| entry + DOMAIN_ENTRY_STRIDE <= bytes.len())
        .find_map(|entry| {
            let domain = read_i32(&bytes, entry + 0x04).ok()?;
            let max = read_i32(&bytes, entry + 0x28).ok()?;
            let min = read_i32(&bytes, entry + 0x2C).ok()?;
            (domain == CLOCK_DOMAIN_GRAPHICS as i32 && max != 0).then_some((max, min))
        });
    if raw_range == Some((2_000_000, -2_000_000))
        && gpu_architecture(api, gpu)
            .is_some_and(|architecture| (0x130..0x140).contains(&architecture))
    {
        2
    } else {
        1
    }
}

fn uniform_core_offset(deltas: &[i32]) -> i32 {
    if deltas.len() <= 1 {
        return 0;
    }
    let first = deltas[1];
    if deltas.iter().skip(2).all(|delta| *delta == first) {
        first
    } else {
        0
    }
}

fn pstate_memory_offset(api: &NvApi, gpu: *mut c_void) -> Result<(i32, i32, i32), String> {
    let bytes = call_raw(
        api,
        gpu,
        ID_GET_PSTATES20,
        1,
        PSTATES20_SIZE,
        PSTATES20_SIZE,
        &[],
    )?;
    let num_pstates = (read_u32(&bytes, 8)? as usize).min(PSTATES20_MAX);
    let num_clocks = (read_u32(&bytes, 12)? as usize).min(PSTATE20_CLOCKS_MAX);
    for pstate in 0..num_pstates {
        let pstate_offset = 20 + pstate * pstate20_size();
        if read_u32(&bytes, pstate_offset)? != 0 {
            continue;
        }
        let clocks_offset = pstate_offset + 8;
        for clock in 0..num_clocks {
            let entry = clocks_offset + clock * PSTATE20_CLOCK_ENTRY_SIZE;
            if read_u32(&bytes, entry)? == CLOCK_DOMAIN_MEMORY {
                let value = read_i32(&bytes, entry + 12)?;
                let minimum = read_i32(&bytes, entry + 16)?;
                let maximum = read_i32(&bytes, entry + 20)?;
                if maximum > minimum {
                    return Ok((value, minimum, maximum));
                }
                return Ok((value, -DEFAULT_OFFSET_RANGE_KHZ, DEFAULT_OFFSET_RANGE_KHZ));
            }
        }
    }
    Ok((0, -DEFAULT_OFFSET_RANGE_KHZ, DEFAULT_OFFSET_RANGE_KHZ))
}

fn pstate20_size() -> usize {
    8 + PSTATE20_CLOCKS_MAX * PSTATE20_CLOCK_ENTRY_SIZE
        + PSTATE20_BASE_VOLTAGES_MAX * PSTATE20_BASE_VOLTAGE_ENTRY_SIZE
}

fn set_pstate0_offsets(
    api: &NvApi,
    gpu: *mut c_void,
    graphics_delta_khz: i32,
    memory_delta_khz: i32,
    core_voltage_delta_uv: i32,
) -> Result<(), String> {
    let mut bytes = vec![0u8; PSTATES20_SIZE];
    bytes[..4].copy_from_slice(&((PSTATES20_SIZE as u32) | (1 << 16)).to_le_bytes());
    write_u32(&mut bytes, 8, 1)?;
    write_u32(&mut bytes, 12, 2)?;
    write_u32(&mut bytes, 16, 1)?;
    let p0 = 20usize;
    let clocks = p0 + 8;
    write_u32(&mut bytes, clocks, CLOCK_DOMAIN_GRAPHICS)?;
    write_i32(&mut bytes, clocks + 12, graphics_delta_khz)?;
    let memory = clocks + PSTATE20_CLOCK_ENTRY_SIZE;
    write_u32(&mut bytes, memory, CLOCK_DOMAIN_MEMORY)?;
    write_i32(&mut bytes, memory + 12, memory_delta_khz)?;
    let voltage = clocks + PSTATE20_CLOCKS_MAX * PSTATE20_CLOCK_ENTRY_SIZE;
    write_u32(&mut bytes, voltage, 0)?;
    write_i32(&mut bytes, voltage + 12, core_voltage_delta_uv)?;
    let call: GpuStruct = api.function(ID_SET_PSTATES20)?;
    let status = unsafe { call(gpu, bytes.as_mut_ptr().cast()) };
    check_status(status, "NvAPI_GPU_SetPstates20")
}

fn base_memory_clock_mhz(api: &NvApi, gpu: *mut c_void) -> Result<i32, String> {
    let mut bytes = vec![0u8; CLOCK_FREQUENCIES_SIZE];
    bytes[..4].copy_from_slice(&((CLOCK_FREQUENCIES_SIZE as u32) | (2 << 16)).to_le_bytes());
    write_u32(&mut bytes, 4, 1)?;
    let call: GpuStruct = api.function(ID_GET_ALL_CLOCK_FREQUENCIES)?;
    let status = unsafe { call(gpu, bytes.as_mut_ptr().cast()) };
    check_status(status, "NvAPI_GPU_GetAllClockFrequencies")?;
    let entry = 8 + CLOCK_DOMAIN_MEMORY as usize * 8;
    let present = read_u32(&bytes, entry)?;
    if present & 1 == 0 {
        return Ok(0);
    }
    Ok((read_u32(&bytes, entry + 4)? / 1_000) as i32)
}

fn set_voltage_boost_percent_for_gpu(
    api: &NvApi,
    gpu: *mut c_void,
    percent: u32,
) -> Result<(), String> {
    let mut bytes = call_raw(api, gpu, ID_GET_VOLTAGE_BOOST, 1, 40, 40, &[])?;
    write_u32(&mut bytes, 4, percent)?;
    bytes[..4].copy_from_slice(&(40u32 | (1 << 16)).to_le_bytes());
    let call: GpuStruct = api.function(ID_SET_VOLTAGE_BOOST)?;
    let status = unsafe { call(gpu, bytes.as_mut_ptr().cast()) };
    check_status(status, "NvAPI_GPU_SetCoreVoltageBoostPercent")
}

fn clear_gpu_curve(api: &NvApi, gpu: *mut c_void) -> Result<(), String> {
    let curve = read_vf_curve(api, gpu)?;
    if !curve_volts_plausible(&curve) {
        return Err("V/F 曲线数据无法识别；拒绝向 GPU 调校缓冲写入重置值".into());
    }
    let previous = get_curve_deltas(api, gpu, MAX_CURVE_ANCHORS)?;
    set_curve_deltas(api, gpu, &vec![0; MAX_CURVE_ANCHORS])?;
    set_pstate0_offsets(api, gpu, 0, 0, 0)?;
    set_voltage_boost_percent_for_gpu(api, gpu, 0)?;
    let _cleared_points = previous.iter().filter(|value| **value != 0).count();
    Ok(())
}

fn read_i32(bytes: &[u8], offset: usize) -> Result<i32, String> {
    let value = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| "NVAPI 返回缓冲区长度不足".to_owned())?;
    Ok(i32::from_le_bytes(
        value.try_into().expect("slice length checked"),
    ))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let value = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| "NVAPI 返回缓冲区长度不足".to_owned())?;
    Ok(u32::from_le_bytes(
        value.try_into().expect("slice length checked"),
    ))
}

fn write_i32(bytes: &mut [u8], offset: usize, value: i32) -> Result<(), String> {
    let target = bytes
        .get_mut(offset..offset + 4)
        .ok_or_else(|| "NVAPI 结构缓冲区长度不足".to_owned())?;
    target.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn write_u32(bytes: &mut [u8], offset: usize, value: u32) -> Result<(), String> {
    let target = bytes
        .get_mut(offset..offset + 4)
        .ok_or_else(|| "NVAPI 结构缓冲区长度不足".to_owned())?;
    target.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvapi_pstate_layout_matches_original_structure_size() {
        assert_eq!(pstate20_size(), 456);
        assert_eq!(20 + PSTATES20_MAX * pstate20_size(), PSTATES20_SIZE);
    }

    #[test]
    fn curve_delta_positions_fit_the_control_table() {
        assert_eq!(curve_delta_position(1), 0x7C);
        assert!(curve_delta_position(MAX_CURVE_ANCHORS - 1) + 4 <= CONTROL_TABLE_SIZE);
    }

    #[test]
    fn core_offset_is_reported_only_for_a_uniform_curve() {
        assert_eq!(uniform_core_offset(&[0, 25, 25, 25]), 25);
        assert_eq!(uniform_core_offset(&[0, 25, 20, 25]), 0);
        assert_eq!(uniform_core_offset(&[0]), 0);
    }

    #[test]
    fn nvapi_thermal_settings_version_matches_v2_size() {
        assert_eq!(THERMAL_SETTINGS_SIZE, 68);
        assert_eq!((THERMAL_SETTINGS_SIZE as u32) | (2 << 16), 0x0002_0044);
    }

    #[test]
    fn nvapi_reads_live_gpu_temperature_when_available() {
        if let Some(temp) = read_gpu_temperature_c(0) {
            eprintln!("NVAPI GPU temp: {temp} °C");
            assert!((10.0..=120.0).contains(&temp));
        }
    }
}
