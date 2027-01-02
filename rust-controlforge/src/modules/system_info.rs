//! Pure native Rust hardware telemetry sampler:
//! - CPU usage: Win32 `GetSystemTimes` delta
//! - CPU frequency: Win32 `CallNtPowerInformation(ProcessorInformation)` (WMI fallback)
//! - CPU temperature / Fan RPM / Performance Mode / Max Fan: native Rust COM WMI (`modules::wmi`)
//! - GPU metrics: in-process `nvml.dll` (+ `nvapi` temperature fallback)
//! Zero `powershell.exe`, zero `nvidia-smi.exe`, zero C# `JiaoLongSensorBridge.exe`.

use serde::Deserialize;
use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Deserialize, Default)]
pub struct TelemetrySnapshot {
    pub cpu_usage_percent: Option<f64>,
    pub cpu_frequency_mhz: Option<f64>,
    pub cpu_temperature_c: Option<f64>,
    pub cpu_voltage_v: Option<f64>,
    #[serde(default)]
    pub cpu_package_power_watts: Option<f64>,
    pub cpu_fan_rpm: Option<f64>,
    pub gpu_fan_rpm: Option<f64>,
    pub performance_mode: Option<u8>,
    pub max_fan_enabled: Option<bool>,
    #[serde(default)]
    pub gpu_status: String,
    pub gpu_usage_percent: Option<f64>,
    pub gpu_memory_usage_percent: Option<f64>,
    pub gpu_temperature_c: Option<f64>,
    pub gpu_core_clock_mhz: Option<f64>,
    pub gpu_memory_clock_mhz: Option<f64>,
    pub gpu_power_watts: Option<f64>,
    pub gpu_fan_percent: Option<f64>,
    pub system_theme_light: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuClockRanges {
    pub core_min_mhz: u32,
    pub core_max_mhz: u32,
    pub memory_min_mhz: u32,
    pub memory_max_mhz: u32,
    pub detected: bool,
}

impl Default for GpuClockRanges {
    fn default() -> Self {
        Self {
            core_min_mhz: 0,
            core_max_mhz: 3500,
            memory_min_mhz: 0,
            memory_max_mhz: 10000,
            detected: false,
        }
    }
}

impl GpuClockRanges {
    fn from_max_clocks(core_max: Option<u32>, mem_max: Option<u32>) -> Self {
        let core_max_mhz = core_max.filter(|v| *v > 0).unwrap_or(3500);
        let memory_max_mhz = mem_max.filter(|v| *v > 0).unwrap_or(10000);
        let memory_min_mhz = if mem_max.is_some_and(|v| v > 0) {
            memory_max_mhz.saturating_sub(2000)
        } else {
            0
        };
        Self {
            core_min_mhz: 0,
            core_max_mhz,
            memory_min_mhz,
            memory_max_mhz,
            detected: core_max.is_some_and(|v| v > 0) || mem_max.is_some_and(|v| v > 0),
        }
    }
}

pub fn query_gpu_clock_ranges(gpu_index: u32) -> GpuClockRanges {
    #[cfg(target_os = "windows")]
    {
        if let Some(nvml) = native_nvml::NvmlClient::load() {
            let (sm_max, mem_max) = nvml.max_clocks(gpu_index);
            return GpuClockRanges::from_max_clocks(sm_max, mem_max);
        }
    }
    let _ = gpu_index;
    GpuClockRanges::default()
}

enum SamplerCommand {
    Start(u32),
    Stop,
}

pub struct TelemetrySampler {
    commands: Sender<SamplerCommand>,
    readings: Receiver<Result<TelemetrySnapshot, String>>,
    reading_sender: Sender<Result<TelemetrySnapshot, String>>,
    gpu_index: Arc<AtomicU32>,
    worker_receiver: Mutex<Option<Receiver<SamplerCommand>>>,
}

impl TelemetrySampler {
    pub fn new(gpu_index: u32) -> Self {
        let (command_tx, command_rx) = mpsc::channel();
        let (reading_tx, reading_rx) = mpsc::channel();
        Self {
            commands: command_tx,
            readings: reading_rx,
            reading_sender: reading_tx,
            gpu_index: Arc::new(AtomicU32::new(gpu_index)),
            worker_receiver: Mutex::new(Some(command_rx)),
        }
    }

    pub fn start(&self) {
        if let Ok(mut receiver) = self.worker_receiver.lock() {
            if let Some(receiver) = receiver.take() {
                let readings = self.reading_sender.clone();
                let _ = thread::Builder::new()
                    .name("jiaolong-telemetry".into())
                    .spawn(move || sampler_worker(receiver, readings));
            }
        }
        let _ = self.commands.send(SamplerCommand::Start(
            self.gpu_index.load(Ordering::Relaxed),
        ));
    }

    pub fn set_gpu_index(&self, gpu_index: u32) {
        if self.gpu_index.swap(gpu_index, Ordering::Relaxed) != gpu_index {
            let _ = self.commands.send(SamplerCommand::Stop);
            let _ = self.commands.send(SamplerCommand::Start(gpu_index));
        }
    }

    pub fn stop(&self) {
        let _ = self.commands.send(SamplerCommand::Stop);
    }

    pub fn try_next(&self) -> Option<Result<TelemetrySnapshot, String>> {
        let mut latest = None;
        loop {
            match self.readings.try_recv() {
                Ok(reading) => latest = Some(reading),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return latest,
            }
        }
    }
}

impl Drop for TelemetrySampler {
    fn drop(&mut self) {
        let _ = self.commands.send(SamplerCommand::Stop);
    }
}

/// 极致性能模式专用的低频托盘采样器：只采集托盘提示/菜单需要的字段
/// （CPU/GPU 温度与功耗、风扇转速、性能模式、最大风扇），不计算 CPU 使用率、
/// 不保留历史曲线，避免重新启动完整的界面遥测。
pub struct TrayTelemetrySampler {
    gpu_index: u32,
    #[cfg(target_os = "windows")]
    msr: crate::modules::ryzen_smu::CpuMsrTelemetry,
    #[cfg(target_os = "windows")]
    nvml: Option<native_nvml::NvmlClient>,
}

impl TrayTelemetrySampler {
    pub fn new(gpu_index: u32) -> Self {
        Self {
            gpu_index,
            #[cfg(target_os = "windows")]
            msr: crate::modules::ryzen_smu::CpuMsrTelemetry::default(),
            #[cfg(target_os = "windows")]
            nvml: native_nvml::NvmlClient::load(),
        }
    }

    pub fn sample(&mut self) -> TelemetrySnapshot {
        let mut snapshot = TelemetrySnapshot::default();
        #[cfg(target_os = "windows")]
        {
            snapshot.cpu_temperature_c = crate::modules::wmi::mi_read(22)
                .ok()
                .filter(|temperature| (20..=120).contains(temperature))
                .map(f64::from)
                .or_else(crate::modules::wmi::query_acpi_thermal_c);
            snapshot.cpu_package_power_watts = self.msr.sample(None).package_power_watts;
            let (cpu_fan_rpm, gpu_fan_rpm) =
                crate::modules::wmi::mi_read_fans().unwrap_or((None, None));
            snapshot.cpu_fan_rpm = cpu_fan_rpm;
            snapshot.gpu_fan_rpm = gpu_fan_rpm;
            snapshot.performance_mode = crate::modules::wmi::mi_read(8).ok();
            snapshot.max_fan_enabled = crate::modules::wmi::mi_read(20).ok().map(|value| value == 1);
            let gpu = match self.nvml.as_ref() {
                Some(client) => client.sample(self.gpu_index),
                None => native_nvml::GpuSample::default(),
            };
            snapshot.gpu_temperature_c = gpu
                .temperature_c
                .or_else(|| crate::modules::nvapi::read_gpu_temperature_c(self.gpu_index));
            snapshot.gpu_power_watts = gpu.power_watts;
        }
        let _ = self.gpu_index;
        snapshot
    }
}

#[cfg(target_os = "windows")]
pub fn system_prefers_light_theme() -> bool {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: isize,
            sub_key: *const u16,
            value: *const u16,
            flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut std::ffi::c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
    let sub: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let val: Vec<u16> = "AppsUseLightTheme".encode_utf16().chain(Some(0)).collect();
    let mut data: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    status == 0 && data == 1
}

#[cfg(not(target_os = "windows"))]
pub fn system_prefers_light_theme() -> bool {
    false
}

/// Windows 电源状态（标准 Win32 只读查询 `GetSystemPowerStatus`，不触碰 EC）：
/// 返回 `(电池百分比, 是否接入电源)`；无电池或查询失败时返回 `None`。
pub fn windows_power_status() -> Option<(u8, bool)> {
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct SystemPowerStatus {
            ac_line_status: u8,
            battery_flag: u8,
            battery_life_percent: u8,
            reserved0: u8,
            battery_life_time: u32,
            battery_full_life_time: u32,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
        }
        let mut status = SystemPowerStatus {
            ac_line_status: 0,
            battery_flag: 0,
            battery_life_percent: 0,
            reserved0: 0,
            battery_life_time: 0,
            battery_full_life_time: 0,
        };
        if unsafe { GetSystemPowerStatus(&mut status) } != 0 {
            // battery_life_percent 0-100；255 = 未知（通常无电池）。
            (status.battery_life_percent <= 100)
                .then(|| (status.battery_life_percent, status.ac_line_status == 1))
        } else {
            None
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
mod native_cpu {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn to_u64(self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ProcessorPowerInformation {
        number: u32,
        max_mhz: u32,
        current_mhz: u32,
        mhz_limit: u32,
        max_idle_state: u32,
        current_idle_state: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    }

    #[link(name = "powrprof")]
    unsafe extern "system" {
        fn CallNtPowerInformation(
            level: i32,
            input: *const std::ffi::c_void,
            input_len: u32,
            output: *mut std::ffi::c_void,
            output_len: u32,
        ) -> i32;
    }

    #[derive(Default)]
    pub struct CpuSampler {
        prev: Option<(u64, u64, u64)>,
        logical_count: usize,
    }

    impl CpuSampler {
        pub fn new() -> Self {
            let logical_count = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .max(1);
            Self {
                prev: read_system_times(),
                logical_count,
            }
        }

        pub fn usage_percent(&mut self) -> Option<f64> {
            let cur = read_system_times()?;
            let prev = self.prev.replace(cur)?;
            let idle_delta = cur.0.saturating_sub(prev.0);
            let kernel_delta = cur.1.saturating_sub(prev.1);
            let user_delta = cur.2.saturating_sub(prev.2);
            let total = kernel_delta.saturating_add(user_delta);
            if total == 0 {
                return None;
            }
            let busy = total.saturating_sub(idle_delta);
            Some(((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0))
        }

        pub fn frequency_mhz(&self) -> Option<f64> {
            let mut info = vec![ProcessorPowerInformation::default(); self.logical_count];
            let len = (info.len() * std::mem::size_of::<ProcessorPowerInformation>()) as u32;
            const PROCESSOR_INFORMATION: i32 = 11;
            let status = unsafe {
                CallNtPowerInformation(
                    PROCESSOR_INFORMATION,
                    std::ptr::null(),
                    0,
                    info.as_mut_ptr().cast(),
                    len,
                )
            };
            if status != 0 {
                return None;
            }
            let (sum, count) = info
                .iter()
                .filter(|item| item.current_mhz > 0)
                .fold((0u64, 0u64), |(s, c), item| {
                    (s + u64::from(item.current_mhz), c + 1)
                });
            (count > 0).then(|| sum as f64 / count as f64)
        }
    }

    fn read_system_times() -> Option<(u64, u64, u64)> {
        let mut idle = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();
        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        (ok != 0).then(|| (idle.to_u64(), kernel.to_u64(), user.to_u64()))
    }
}

#[cfg(target_os = "windows")]
mod native_nvml {
    use std::ffi::{c_char, c_void, CString};
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct NvmlUtilization {
        gpu: u32,
        memory: u32,
    }

    type InitFn = unsafe extern "C" fn() -> i32;
    type DeviceByIndexFn = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
    type UtilizationFn = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> i32;
    type TemperatureFn = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
    type ClockInfoFn = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
    type PowerUsageFn = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
    type FanSpeedFn = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(path: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    #[derive(Default)]
    pub struct GpuSample {
        pub status: String,
        pub usage_percent: Option<f64>,
        pub memory_usage_percent: Option<f64>,
        pub temperature_c: Option<f64>,
        pub core_clock_mhz: Option<f64>,
        pub memory_clock_mhz: Option<f64>,
        pub power_watts: Option<f64>,
        pub fan_percent: Option<f64>,
    }

    pub struct NvmlClient {
        device_by_index: DeviceByIndexFn,
        utilization: Option<UtilizationFn>,
        temperature: Option<TemperatureFn>,
        clock_info: Option<ClockInfoFn>,
        max_clock_info: Option<ClockInfoFn>,
        power_usage: Option<PowerUsageFn>,
        fan_speed: Option<FanSpeedFn>,
    }

    impl NvmlClient {
        pub fn load() -> Option<Self> {
            let mut candidates = Vec::new();
            if let Ok(root) = std::env::var("SystemRoot") {
                candidates.push(PathBuf::from(root).join("System32").join("nvml.dll"));
            }
            if let Ok(pf) = std::env::var("ProgramFiles") {
                candidates.push(
                    PathBuf::from(pf)
                        .join("NVIDIA Corporation")
                        .join("NVSMI")
                        .join("nvml.dll"),
                );
            }
            candidates.push(PathBuf::from("nvml.dll"));

            for path in candidates {
                if !path.is_file() {
                    continue;
                }
                let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
                let module = unsafe { LoadLibraryW(wide.as_ptr()) };
                if module.is_null() {
                    continue;
                }
                unsafe {
                    let Some(init) = proc_opt::<InitFn>(module, "nvmlInit_v2") else {
                        continue;
                    };
                    if init() != 0 {
                        continue;
                    }
                    let Some(device_by_index) =
                        proc_opt::<DeviceByIndexFn>(module, "nvmlDeviceGetHandleByIndex_v2")
                    else {
                        continue;
                    };
                    return Some(Self {
                        device_by_index,
                        utilization: proc_opt(module, "nvmlDeviceGetUtilizationRates"),
                        temperature: proc_opt(module, "nvmlDeviceGetTemperature"),
                        clock_info: proc_opt(module, "nvmlDeviceGetClockInfo"),
                        max_clock_info: proc_opt(module, "nvmlDeviceGetMaxClockInfo"),
                        power_usage: proc_opt(module, "nvmlDeviceGetPowerUsage"),
                        fan_speed: proc_opt(module, "nvmlDeviceGetFanSpeed"),
                    });
                }
            }
            None
        }

        pub fn sample(&self, gpu_index: u32) -> GpuSample {
            let mut device: *mut c_void = std::ptr::null_mut();
            if unsafe { (self.device_by_index)(gpu_index, &mut device) } != 0 || device.is_null() {
                return GpuSample {
                    status: "NVIDIA 驱动遥测不可用".into(),
                    ..Default::default()
                };
            }
            let mut out = GpuSample {
                status: "NVML 驱动遥测已读取".into(),
                ..Default::default()
            };
            if let Some(f) = self.utilization {
                let mut u = NvmlUtilization::default();
                if unsafe { f(device, &mut u) } == 0 {
                    out.usage_percent = Some(f64::from(u.gpu));
                    out.memory_usage_percent = Some(f64::from(u.memory));
                }
            }
            if let Some(f) = self.temperature {
                let mut temp = 0u32;
                if unsafe { f(device, 0, &mut temp) } == 0 {
                    out.temperature_c = Some(f64::from(temp));
                }
            }
            if let Some(f) = self.clock_info {
                let mut gr = 0u32;
                if unsafe { f(device, 0, &mut gr) } == 0 {
                    out.core_clock_mhz = Some(f64::from(gr));
                }
                let mut mem = 0u32;
                if unsafe { f(device, 2, &mut mem) } == 0 {
                    out.memory_clock_mhz = Some(f64::from(mem));
                }
            }
            if let Some(f) = self.power_usage {
                let mut mw = 0u32;
                if unsafe { f(device, &mut mw) } == 0 {
                    out.power_watts = Some(f64::from(mw) / 1000.0);
                }
            }
            if let Some(f) = self.fan_speed {
                let mut pct = 0u32;
                if unsafe { f(device, &mut pct) } == 0 {
                    out.fan_percent = Some(f64::from(pct));
                }
            }
            out
        }

        /// Query max SM (`NVML_CLOCK_SM = 1`) and memory (`NVML_CLOCK_MEM = 2`) clocks in MHz.
        pub fn max_clocks(&self, gpu_index: u32) -> (Option<u32>, Option<u32>) {
            let Some(f) = self.max_clock_info else {
                return (None, None);
            };
            let mut device: *mut c_void = std::ptr::null_mut();
            if unsafe { (self.device_by_index)(gpu_index, &mut device) } != 0 || device.is_null() {
                return (None, None);
            }
            let mut sm = 0u32;
            let sm_max = (unsafe { f(device, 1, &mut sm) } == 0 && sm > 0).then_some(sm);
            let mut mem = 0u32;
            let mem_max = (unsafe { f(device, 2, &mut mem) } == 0 && mem > 0).then_some(mem);
            (sm_max, mem_max)
        }
    }

    unsafe fn proc_opt<T: Copy>(module: *mut c_void, name: &str) -> Option<T> {
        let c = CString::new(name).ok()?;
        let ptr = GetProcAddress(module, c.as_ptr());
        (!ptr.is_null()).then(|| std::mem::transmute_copy(&ptr))
    }
}

fn sampler_worker(
    commands: Receiver<SamplerCommand>,
    readings: Sender<Result<TelemetrySnapshot, String>>,
) {
    #[cfg(target_os = "windows")]
    let mut cpu = native_cpu::CpuSampler::new();
    #[cfg(target_os = "windows")]
    let mut nvml: Option<native_nvml::NvmlClient> = None;
    #[cfg(target_os = "windows")]
    let mut msr = crate::modules::ryzen_smu::CpuMsrTelemetry::default();

    let mut active_gpu: Option<u32> = None;
    let mut theme_checked_at: Option<Instant> = None;
    let mut cached_theme_light = system_prefers_light_theme();

    loop {
        let timeout = if active_gpu.is_some() {
            Duration::from_millis(500)
        } else {
            Duration::from_secs(60)
        };
        match commands.recv_timeout(timeout) {
            Ok(SamplerCommand::Start(idx)) => active_gpu = Some(idx),
            Ok(SamplerCommand::Stop) => {
                active_gpu = None;
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }

        // Drain queued commands so latest state wins immediately.
        loop {
            match commands.try_recv() {
                Ok(SamplerCommand::Start(idx)) => active_gpu = Some(idx),
                Ok(SamplerCommand::Stop) => active_gpu = None,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        let Some(gpu_index) = active_gpu else {
            continue;
        };

        if theme_checked_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            cached_theme_light = system_prefers_light_theme();
            theme_checked_at = Some(Instant::now());
        }

        #[cfg(target_os = "windows")]
        let base_clock_mhz = cpu
            .frequency_mhz()
            .or_else(crate::modules::wmi::query_cpu_clock_mhz);
        #[cfg(target_os = "windows")]
        let msr_sample = msr.sample(base_clock_mhz);
        #[cfg(target_os = "windows")]
        let (cpu_usage_percent, cpu_frequency_mhz, cpu_voltage_v, cpu_package_power_watts) = (
            cpu.usage_percent(),
            msr_sample.core_clock_mhz.or(base_clock_mhz),
            msr_sample.core_voltage_v,
            msr_sample.package_power_watts,
        );
        #[cfg(not(target_os = "windows"))]
        let (cpu_usage_percent, cpu_frequency_mhz, cpu_voltage_v, cpu_package_power_watts) =
            (None, None, None, None);

        let cpu_temperature_c = crate::modules::wmi::mi_read(22)
            .ok()
            .filter(|t| (20..=120).contains(t))
            .map(f64::from)
            .or_else(crate::modules::wmi::query_acpi_thermal_c);

        let (cpu_fan_rpm, gpu_fan_rpm) =
            crate::modules::wmi::mi_read_fans().unwrap_or((None, None));
        let performance_mode = crate::modules::wmi::mi_read(8).ok();
        let max_fan_enabled = crate::modules::wmi::mi_read(20).ok().map(|v| v == 1);

        #[cfg(target_os = "windows")]
        let gpu = {
            if nvml.is_none() {
                nvml = native_nvml::NvmlClient::load();
            }
            match nvml.as_ref() {
                Some(client) => {
                    let mut sample = client.sample(gpu_index);
                    if sample.temperature_c.is_none() {
                        sample.temperature_c =
                            crate::modules::nvapi::read_gpu_temperature_c(gpu_index);
                    }
                    sample
                }
                None => native_nvml::GpuSample {
                    status: "NVML 不可用".into(),
                    temperature_c: crate::modules::nvapi::read_gpu_temperature_c(gpu_index),
                    ..Default::default()
                },
            }
        };
        #[cfg(not(target_os = "windows"))]
        let gpu_status = "仅支持 Windows".to_owned();

        #[cfg(target_os = "windows")]
        let snapshot = TelemetrySnapshot {
            cpu_usage_percent,
            cpu_frequency_mhz,
            cpu_temperature_c,
            cpu_voltage_v,
            cpu_package_power_watts,
            cpu_fan_rpm,
            gpu_fan_rpm,
            performance_mode,
            max_fan_enabled,
            gpu_status: gpu.status,
            gpu_usage_percent: gpu.usage_percent,
            gpu_memory_usage_percent: gpu.memory_usage_percent,
            gpu_temperature_c: gpu.temperature_c,
            gpu_core_clock_mhz: gpu.core_clock_mhz,
            gpu_memory_clock_mhz: gpu.memory_clock_mhz,
            gpu_power_watts: gpu.power_watts,
            gpu_fan_percent: gpu.fan_percent,
            system_theme_light: Some(cached_theme_light),
        };
        #[cfg(not(target_os = "windows"))]
        let snapshot = TelemetrySnapshot {
            gpu_status,
            system_theme_light: Some(cached_theme_light),
            ..Default::default()
        };

        if readings.send(Ok(snapshot)).is_err() {
            break;
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SystemOverview {
    #[serde(default = "unknown_cpu")]
    pub cpu_name: String,
    #[serde(default)]
    pub cpu_core_count: u32,
    #[serde(default = "unknown_gpu")]
    pub gpu_name: String,
    #[serde(default = "unknown_os")]
    pub os_version: String,
    #[serde(default = "unknown_memory")]
    pub memory_info: String,
}

fn unknown_cpu() -> String {
    "未检测到 CPU".into()
}

fn unknown_gpu() -> String {
    "未检测到 GPU".into()
}

fn unknown_os() -> String {
    "未检测到 Windows 版本".into()
}

fn unknown_memory() -> String {
    "未检测到内存信息".into()
}

pub fn query_overview() -> Result<SystemOverview, String> {
    crate::modules::wmi::query_system_overview()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_ranges_apply_upstream_fallbacks() {
        let fallback = GpuClockRanges::from_max_clocks(None, None);
        assert!(!fallback.detected);
        assert_eq!(fallback.core_min_mhz, 0);
        assert_eq!(fallback.core_max_mhz, 3500);
        assert_eq!(fallback.memory_min_mhz, 0);
        assert_eq!(fallback.memory_max_mhz, 10000);

        let rtx = GpuClockRanges::from_max_clocks(Some(2175), Some(8001));
        assert!(rtx.detected);
        assert_eq!(rtx.core_max_mhz, 2175);
        assert_eq!(rtx.memory_min_mhz, 6001);
        assert_eq!(rtx.memory_max_mhz, 8001);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn nvml_reads_clock_ranges_when_available() {
        let ranges = query_gpu_clock_ranges(0);
        assert!(ranges.core_max_mhz > 0);
        assert!(ranges.memory_max_mhz > 0);
        assert!(ranges.memory_min_mhz <= ranges.memory_max_mhz);
    }
}
