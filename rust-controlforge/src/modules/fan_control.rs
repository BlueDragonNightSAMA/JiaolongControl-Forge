use crate::config::{FanConfig, FanPoint};
#[cfg(target_os = "windows")]
use std::os::windows::ffi::OsStrExt;
use std::{
    ffi::{c_char, c_void, CString},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, OnceLock, RwLock,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const DRIVER_SERVICE: &str = "JiaoLongDriver64";
const EC_ADDR_PORT: u16 = 0x4E;
const EC_DATA_PORT: u16 = 0x4F;
const EC_I2EC_ADDR_SELECT: u8 = 0x2E;
const EC_I2EC_DATA_SELECT: u8 = 0x2F;
const CPU_FAN_REGISTER: u16 = 0xC83C;
const GPU_FAN_REGISTER: u16 = 0xC83D;
const FAN_CONTROL_REGISTER: u16 = 0x0B20;
const CPU_FAN_ENABLE_BIT: u8 = 0x02;
const GPU_FAN_ENABLE_BIT: u8 = 0x08;
const MAX_FAN_BYTE: u8 = 68;
const RPM_UNIT: u16 = 100;
const OEM_MAX_FAN_METHOD_ID: u8 = 20;

/// 全局 EC 总线互斥：串行化所有经 Blding 驱动的 I2EC (0x4E/0x4F) 与
/// ACPI EC (0x62/0x66) 事务，避免风扇工作线程、电池阈值模块和诊断快照
/// 各自持锁导致端口选择/邮箱状态交错。
pub(crate) static EC_BUS: Mutex<()> = Mutex::new(());

trait PortIo {
    fn read_port(&self, address: u16) -> Result<u8, String>;
    fn write_port(&self, address: u16, value: u8) -> Result<(), String>;
}

// Matches Blding64.cs IT5570/SuperIO I2EC indirect addressing handshake via 0x4E/0x4F.
fn ec_select_register(io: &impl PortIo, address: u16) -> Result<(), String> {
    io.write_port(EC_ADDR_PORT, EC_I2EC_ADDR_SELECT)?;
    io.write_port(EC_DATA_PORT, 0x11)?;
    io.write_port(EC_ADDR_PORT, EC_I2EC_DATA_SELECT)?;
    io.write_port(EC_DATA_PORT, (address >> 8) as u8)?;

    io.write_port(EC_ADDR_PORT, EC_I2EC_ADDR_SELECT)?;
    io.write_port(EC_DATA_PORT, 0x10)?;
    io.write_port(EC_ADDR_PORT, EC_I2EC_DATA_SELECT)?;
    io.write_port(EC_DATA_PORT, address as u8)
}

fn ec_ram_read(io: &impl PortIo, address: u16) -> Result<u8, String> {
    ec_select_register(io, address)?;
    io.write_port(EC_ADDR_PORT, EC_I2EC_ADDR_SELECT)?;
    io.write_port(EC_DATA_PORT, 0x12)?;
    io.write_port(EC_ADDR_PORT, EC_I2EC_DATA_SELECT)?;
    io.read_port(EC_DATA_PORT)
}

fn ec_ram_write(io: &impl PortIo, address: u16, value: u8) -> Result<(), String> {
    ec_select_register(io, address)?;
    io.write_port(EC_ADDR_PORT, EC_I2EC_ADDR_SELECT)?;
    io.write_port(EC_DATA_PORT, 0x12)?;
    io.write_port(EC_ADDR_PORT, EC_I2EC_DATA_SELECT)?;
    io.write_port(EC_DATA_PORT, value)
}

fn apply_cpu_fan_speed(io: &impl PortIo, speed: u8) -> Result<(), String> {
    ec_ram_write(io, CPU_FAN_REGISTER, speed)?;
    let mask = ec_ram_read(io, FAN_CONTROL_REGISTER)? | CPU_FAN_ENABLE_BIT;
    ec_ram_write(io, FAN_CONTROL_REGISTER, mask)
}

fn apply_gpu_fan_speed(io: &impl PortIo, speed: u8) -> Result<(), String> {
    ec_ram_write(io, GPU_FAN_REGISTER, speed)?;
    let mask = ec_ram_read(io, FAN_CONTROL_REGISTER)? | GPU_FAN_ENABLE_BIT;
    ec_ram_write(io, FAN_CONTROL_REGISTER, mask)
}

fn release_fan_control(io: &impl PortIo) -> Result<(), String> {
    apply_gpu_fan_speed(io, 0)?;
    apply_cpu_fan_speed(io, 0)?;
    ec_ram_write(io, FAN_CONTROL_REGISTER, 0x00)
}

static DRIVER_DLL: &[u8] =
    include_bytes!("../../../JiaoLongControl/Drivers/Blding/JiaoLongDriver64.dll");
static DRIVER_SYS: &[u8] =
    include_bytes!("../../../JiaoLongControl/Drivers/Blding/JiaoLongDriver64.sys");

type InitializeFn = unsafe extern "system" fn() -> bool;
type ShutdownFn = unsafe extern "system" fn();
type ReadPortFn = unsafe extern "system" fn(u16, *mut u8, u8) -> bool;
type WritePortFn = unsafe extern "system" fn(u16, u8, u8) -> bool;

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

struct EcDriver {
    module: *mut c_void,
    read_port: ReadPortFn,
    write_port: WritePortFn,
    shutdown: ShutdownFn,
    service_started_here: bool,
    service_created_here: bool,
}

// The EC driver API is serialized through the global EC_BUS mutex.
unsafe impl Send for EcDriver {}

impl EcDriver {
    fn load() -> Result<Self, String> {
        Self::load_with_init(true)
    }

    /// Load the bundled Blding driver. `init_ec` keeps the legacy IT5570 EC-init
    /// write (0x1060) for fan control; other callers (battery EC protocol, which
    /// only performs standard 0x62/0x66 ACPI EC port reads) can skip it so a
    /// read-only session does not write EC RAM.
    fn load_with_init(init_ec: bool) -> Result<Self, String> {
        if !cfg!(target_os = "windows") {
            return Err("手动风扇控制仅支持 Windows".into());
        }
        let driver_dir = driver_directory()?;
        fs::create_dir_all(&driver_dir).map_err(|error| error.to_string())?;
        let dll_path = driver_dir.join("JiaoLongDriver64.dll");
        let sys_path = driver_dir.join("JiaoLongDriver64.sys");
        write_if_missing(&dll_path, DRIVER_DLL)?;
        write_if_missing(&sys_path, DRIVER_SYS)?;

        let (service_started_here, service_created_here) = match ensure_driver_service(&sys_path) {
            Ok(state) => state,
            Err(error) => {
                crate::modules::diag::log_line("driver", &format!("驱动服务检查失败：{error}"));
                return Err(error);
            }
        };
        let wide_path = dll_path
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>();
        let module = unsafe { LoadLibraryW(wide_path.as_ptr()) };
        if module.is_null() {
            cleanup_driver_service(service_started_here, service_created_here);
            return Err("加载 JiaoLongDriver64.dll 失败".into());
        }

        let exports = unsafe {
            (|| {
                Ok::<_, String>((
                    get_export::<InitializeFn>(module, "InitializeBldring")?,
                    get_export::<ShutdownFn>(module, "ShutdownBldring")?,
                    get_export::<ReadPortFn>(module, "GetBLDPortVal")?,
                    get_export::<WritePortFn>(module, "SetBLDPortVal")?,
                ))
            })()
        };
        let (initialize, shutdown, read_port, write_port) = match exports {
            Ok(exports) => exports,
            Err(error) => {
                unsafe { FreeLibrary(module) };
                cleanup_driver_service(service_started_here, service_created_here);
                return Err(error);
            }
        };
        if !unsafe { initialize() } {
            crate::modules::diag::log_line(
                "driver",
                &format!(
                    "InitializeBldring 返回 false（dll={}，service_started_here={service_started_here}）",
                    dll_path.display()
                ),
            );
            unsafe { FreeLibrary(module) };
            cleanup_driver_service(service_started_here, service_created_here);
            return Err("EC 驱动初始化失败".into());
        }
        crate::modules::diag::log_line(
            "driver",
            &format!(
                "驱动已初始化（init_ec={init_ec}，service_started_here={service_started_here}，service_created_here={service_created_here}）"
            ),
        );

        let driver = Self {
            module,
            read_port,
            write_port,
            shutdown,
            service_started_here,
            service_created_here,
        };
        if init_ec && driver.ec_read(0x2000).ok() == Some(0x55) {
            let value = driver.ec_read(0x1060)? | 0x80;
            driver.ec_write(0x1060, value)?;
        }
        Ok(driver)
    }

    fn ec_read(&self, address: u16) -> Result<u8, String> {
        let _guard = EC_BUS.lock().map_err(|_| "EC 总线锁异常".to_owned())?;
        ec_ram_read(self, address)
    }

    fn ec_write(&self, address: u16, value: u8) -> Result<(), String> {
        let _guard = EC_BUS.lock().map_err(|_| "EC 总线锁异常".to_owned())?;
        ec_ram_write(self, address, value)
    }

    fn set_fans(&self, cpu: u8, gpu: u8) -> Result<(), String> {
        let _guard = EC_BUS.lock().map_err(|_| "EC 总线锁异常".to_owned())?;
        apply_gpu_fan_speed(self, gpu)?;
        apply_cpu_fan_speed(self, cpu)
    }

    fn release_fans(&self) -> Result<(), String> {
        let _guard = EC_BUS.lock().map_err(|_| "EC 总线锁异常".to_owned())?;
        release_fan_control(self)
    }
}

impl PortIo for EcDriver {
    fn read_port(&self, address: u16) -> Result<u8, String> {
        // Blding 驱动的 GetBLDPortVal 无论 bSize 为何，都会让内核驱动把完整
        // DWORD 写入输出缓冲区（内核侧 `mov dword ptr [rbx], eax`）。
        // 这里必须提供 4 字节缓冲，避免覆盖相邻栈数据导致崩溃。
        let mut value: u32 = 0;
        let ok = unsafe {
            (self.read_port)(address, (&mut value as *mut u32).cast::<u8>(), 1)
        };
        if ok {
            Ok((value & 0xFF) as u8)
        } else {
            crate::modules::diag::log_line(
                "driver",
                &format!("GetBLDPortVal(0x{address:04X}) 返回失败"),
            );
            Err(format!("读取 EC 端口 0x{address:04X} 失败"))
        }
    }

    fn write_port(&self, address: u16, value: u8) -> Result<(), String> {
        if unsafe { (self.write_port)(address, value, 1) } {
            Ok(())
        } else {
            Err(format!("写入 EC 端口 0x{address:04X} 失败"))
        }
    }
}

/// Shared raw I/O-port session for modules that need the bundled Blding driver
/// directly (e.g. the standard ACPI EC ports 0x62/0x66 used by the battery
/// threshold module). Acquire [`RawPortSession::lock_bus`] for the whole
/// transaction so no other EC client can interleave port-select/mailbox steps.
pub(crate) struct RawPortSession {
    driver: EcDriver,
}

/// An exclusive EC bus lease. The bus lock stays held for the lifetime of this
/// value, so multi-step 0x92 / 0x93 mailbox transactions are atomic with
/// respect to the fan worker's 0x4E/0x4F I2EC transactions.
pub(crate) struct RawPortBus<'a> {
    session: &'a RawPortSession,
    _guard: MutexGuard<'a, ()>,
}

impl RawPortBus<'_> {
    pub(crate) fn read_port(&self, port: u16) -> Result<u8, String> {
        PortIo::read_port(&self.session.driver, port)
    }

    pub(crate) fn write_port(&self, port: u16, value: u8) -> Result<(), String> {
        PortIo::write_port(&self.session.driver, port, value)
    }
}

impl RawPortSession {
    pub(crate) fn lock_bus(&self) -> Result<RawPortBus<'_>, String> {
        let guard = EC_BUS.lock().map_err(|_| "EC 总线锁异常".to_owned())?;
        Ok(RawPortBus {
            session: self,
            _guard: guard,
        })
    }
}

pub(crate) fn open_raw_port_session() -> Result<RawPortSession, String> {
    crate::modules::diag::log_line("driver", "打开原始端口会话（init_ec=false）");
    let result = EcDriver::load_with_init(false);
    if let Err(error) = &result {
        crate::modules::diag::log_line("driver", &format!("打开原始端口会话失败：{error}"));
    }
    Ok(RawPortSession { driver: result? })
}

impl Drop for EcDriver {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
            FreeLibrary(self.module);
        }
        cleanup_driver_service(self.service_started_here, self.service_created_here);
    }
}

struct FanService {
    running: Arc<AtomicBool>,
    config: Arc<RwLock<FanConfig>>,
    manual_speed: Arc<RwLock<Option<u8>>>,
    last_error: Arc<RwLock<Option<String>>>,
    worker: Option<JoinHandle<()>>,
}

static SERVICE: OnceLock<Mutex<Option<FanService>>> = OnceLock::new();

pub fn is_running() -> bool {
    SERVICE
        .get()
        .and_then(|service| service.lock().ok())
        .and_then(|service| {
            service
                .as_ref()
                .map(|service| service.running.load(Ordering::Relaxed))
        })
        .unwrap_or(false)
}

pub fn status_message() -> Option<String> {
    SERVICE
        .get()
        .and_then(|service| service.lock().ok())
        .and_then(|service| {
            service
                .as_ref()
                .and_then(|service| service.last_error.read().ok()?.clone())
        })
}

pub fn start(config: FanConfig) -> Result<(), String> {
    start_with_mode(config, None)
}

fn start_with_mode(config: FanConfig, initial_manual_speed: Option<u8>) -> Result<(), String> {
    let service = SERVICE.get_or_init(|| Mutex::new(None));
    let mut service = service.lock().map_err(|_| "风扇服务锁异常".to_owned())?;
    if let Some(current) = service
        .as_ref()
        .filter(|service| service.running.load(Ordering::Relaxed))
    {
        if let Ok(mut current_config) = current.config.write() {
            *current_config = config;
        }
        if let Ok(mut manual_speed) = current.manual_speed.write() {
            *manual_speed = initial_manual_speed;
        }
        return Ok(());
    }
    if let Some(mut old_service) = service.take() {
        if let Some(worker) = old_service.worker.take() {
            let _ = worker.join();
        }
    }

    if initial_manual_speed.is_none() {
        let _cpu_temperature = crate::modules::oem::get_oem_value(22)
            .ok()
            .filter(|temperature| (20..=120).contains(temperature))
            .ok_or_else(|| "读取不到 CPU 温度，自动风扇控制未启动".to_owned())?;
    }
    // Match FanController.cs: turn off MaxFanSpeedSwitch before taking manual/curve EC control.
    disable_max_fan_if_enabled();
    let driver = EcDriver::load()?;
    let running = Arc::new(AtomicBool::new(true));
    let shared_config = Arc::new(RwLock::new(config));
    let manual_speed = Arc::new(RwLock::new(initial_manual_speed));
    let last_error = Arc::new(RwLock::new(None));
    let worker_running = running.clone();
    let worker_config = shared_config.clone();
    let worker_manual_speed = manual_speed.clone();
    let worker_error = last_error.clone();
    let worker = thread::Builder::new()
        .name("jiaolong-fan-control".into())
        .spawn(move || {
            let mut current_cpu: Option<f64> = None;
            let mut current_gpu: Option<f64> = None;
            let mut last_applied: Option<(u8, u8)> = None;
            let mut smoothed_cpu: Option<f64> = None;
            let mut smoothed_gpu: Option<f64> = None;
            let mut cpu_temp_reader = crate::modules::oem::MiValueReader::default();
            let mut last_nvidia_smi_fallback: Option<std::time::Instant> = None;
            while worker_running.load(Ordering::Relaxed) {
                let config = worker_config
                    .read()
                    .map(|config| config.clone())
                    .unwrap_or_default();
                let manual = worker_manual_speed
                    .read()
                    .map(|speed| *speed)
                    .unwrap_or(None);
                let targets = if let Some(speed) = manual {
                    cpu_temp_reader.stop();
                    Some((speed, speed))
                } else {
                    let cpu_temp = cpu_temp_reader
                        .read(22)
                        .filter(|value| (20..=120).contains(value))
                        .map(f64::from);
                    let gpu_temp = crate::modules::nvapi::read_gpu_temperature_c(0).or_else(|| {
                        let due = last_nvidia_smi_fallback
                            .is_none_or(|last| last.elapsed() >= Duration::from_secs(5));
                        if due {
                            last_nvidia_smi_fallback = Some(std::time::Instant::now());
                            read_nvidia_temperature()
                        } else {
                            None
                        }
                    });
                    smoothed_cpu = smooth_temperature(smoothed_cpu, cpu_temp);
                    smoothed_gpu = smooth_temperature(smoothed_gpu, gpu_temp);
                    smoothed_cpu.map(|temp| {
                        let target_cpu = speed_byte(interpolate(&config.cpu_curve, temp));
                        if config.merge_curves {
                            let merged = smoothed_gpu
                                .map(|temp| speed_byte(interpolate(&config.gpu_curve, temp)))
                                .unwrap_or(target_cpu)
                                .max(target_cpu);
                            (merged, merged)
                        } else {
                            let gpu_target = smoothed_gpu
                                .map(|temp| speed_byte(interpolate(&config.gpu_curve, temp)))
                                .unwrap_or(target_cpu);
                            (
                                target_cpu.max(gpu_target.saturating_mul(85) / 100),
                                gpu_target.max(target_cpu.saturating_mul(85) / 100),
                            )
                        }
                    })
                };
                if let Some((target_cpu, target_gpu)) = targets {
                    let ramp_up = if manual.is_some() { 68.0 } else { 8.0 };
                    let cpu = ramp_speed(current_cpu, target_cpu, ramp_up);
                    let gpu = ramp_speed(current_gpu, target_gpu, ramp_up);
                    if last_applied != Some((cpu, gpu)) {
                        if let Err(error) = driver.set_fans(cpu, gpu) {
                            if let Ok(mut current_error) = worker_error.write() {
                                *current_error = Some(error);
                            }
                            worker_running.store(false, Ordering::Relaxed);
                            break;
                        }
                        last_applied = Some((cpu, gpu));
                    }
                    current_cpu = Some(f64::from(cpu));
                    current_gpu = Some(f64::from(gpu));
                }
                thread::sleep(Duration::from_secs(1));
            }
            let _ = driver.release_fans();
            worker_running.store(false, Ordering::Relaxed);
        })
        .map_err(|error| format!("启动自动风扇线程失败: {error}"))?;
    *service = Some(FanService {
        running,
        config: shared_config,
        manual_speed,
        last_error,
        worker: Some(worker),
    });
    Ok(())
}

fn disable_max_fan_if_enabled() {
    if crate::modules::oem::get_oem_value(OEM_MAX_FAN_METHOD_ID).ok() == Some(1) {
        let _ = crate::modules::oem::set_max_fan(false);
    }
}

pub fn set_manual_speed(speed_rpm: u32, config: FanConfig) -> Result<(), String> {
    let target = speed_byte(f64::from(speed_rpm));
    let service = SERVICE.get_or_init(|| Mutex::new(None));
    let service = service.lock().map_err(|_| "风扇服务锁异常".to_owned())?;
    if let Some(current) = service
        .as_ref()
        .filter(|service| service.running.load(Ordering::Relaxed))
    {
        disable_max_fan_if_enabled();
        if let Ok(mut current_config) = current.config.write() {
            *current_config = config;
        }
        if let Ok(mut manual_speed) = current.manual_speed.write() {
            *manual_speed = Some(target);
        }
        return Ok(());
    }
    drop(service);
    start_with_mode(config, Some(target))
}

fn ramp_speed(current: Option<f64>, target: u8, max_up_per_second: f64) -> u8 {
    let Some(current) = current else {
        return target;
    };
    let target = f64::from(target);
    let next = if target > current {
        current + (target - current).min(max_up_per_second)
    } else {
        current - (current - target).min(1.5)
    };
    next.round().clamp(0.0, f64::from(MAX_FAN_BYTE)) as u8
}

pub fn update_config(config: FanConfig) {
    if let Some(service) = SERVICE.get().and_then(|service| service.lock().ok()) {
        if let Some(service) = service.as_ref() {
            if let Ok(mut current) = service.config.write() {
                *current = config;
            }
        }
    }
}

pub fn stop() -> Result<(), String> {
    let Some(service_lock) = SERVICE.get() else {
        return Ok(());
    };
    let Some(mut service) = service_lock
        .lock()
        .map_err(|_| "风扇服务锁异常".to_owned())?
        .take()
    else {
        return Ok(());
    };
    service.running.store(false, Ordering::Relaxed);
    if let Some(worker) = service.worker.take() {
        worker
            .join()
            .map_err(|_| "自动风扇线程意外退出".to_owned())?;
    }
    Ok(())
}

fn smooth_temperature(previous: Option<f64>, current: Option<f64>) -> Option<f64> {
    let current = current?;
    Some(match previous {
        None => current,
        Some(previous) if current > previous => previous * 0.65 + current * 0.35,
        Some(previous) => previous * 0.95 + current * 0.05,
    })
}

fn interpolate(points: &[FanPoint], temperature: f64) -> f64 {
    if points.is_empty() {
        return 2500.0;
    }
    let mut sorted = points.to_vec();
    sorted.sort_by_key(|point| point.temperature_c);
    if temperature <= f64::from(sorted[0].temperature_c) {
        return f64::from(sorted[0].speed_rpm);
    }
    if let Some(last) = sorted.last() {
        if temperature >= f64::from(last.temperature_c) {
            return f64::from(last.speed_rpm);
        }
    }
    for pair in sorted.windows(2) {
        let left = &pair[0];
        let right = &pair[1];
        let left_temp = f64::from(left.temperature_c);
        let right_temp = f64::from(right.temperature_c);
        if temperature <= right_temp && right_temp > left_temp {
            let ratio = (temperature - left_temp) / (right_temp - left_temp);
            return f64::from(left.speed_rpm)
                + (f64::from(right.speed_rpm) - f64::from(left.speed_rpm)) * ratio;
        }
    }
    2500.0
}

fn speed_byte(speed_rpm: f64) -> u8 {
    (speed_rpm / f64::from(RPM_UNIT))
        .round()
        .clamp(0.0, f64::from(MAX_FAN_BYTE)) as u8
}

fn read_nvidia_temperature() -> Option<f64> {
    let output = crate::modules::background_command("nvidia-smi.exe")
        .args([
            "--query-gpu=temperature.gpu",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

fn driver_directory() -> Result<PathBuf, String> {
    let base = std::env::current_exe()
        .map_err(|error| error.to_string())?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "无法定位程序目录".to_owned())?;
    Ok(base.join("Drivers").join("Blding"))
}

fn write_if_missing(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if path.is_file() {
        return Ok(());
    }
    fs::write(path, bytes).map_err(|error| format!("写入驱动文件失败：{error}"))
}

// 直接通过 Win32 服务控制管理器（SCM）管理内核驱动服务，不再派生 sc.exe 子进程。
// 子进程启动在受限/沙箱环境下会直接返回「拒绝访问 (os error 5)」，即使服务本身
// 已经存在且可查询；SCM API 既避免误报，也能给出准确的 Win32 错误原因。
#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Default)]
struct ServiceStatus {
    service_type: u32,
    current_state: u32,
    controls_accepted: u32,
    win32_exit_code: u32,
    service_exit_code: u32,
    check_point: u32,
    wait_hint: u32,
}

#[cfg(target_os = "windows")]
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenSCManagerW(machine: *const u16, database: *const u16, access: u32) -> isize;
    fn OpenServiceW(manager: isize, name: *const u16, access: u32) -> isize;
    fn CreateServiceW(
        manager: isize,
        name: *const u16,
        display: *const u16,
        access: u32,
        service_type: u32,
        start_type: u32,
        error_control: u32,
        binary_path: *const u16,
        load_order_group: *const u16,
        tag_id: *mut u32,
        dependencies: *const u16,
        service_start_name: *const u16,
        password: *const u16,
    ) -> isize;
    fn QueryServiceStatus(service: isize, status: *mut ServiceStatus) -> i32;
    fn StartServiceW(service: isize, argc: u32, argv: *const *const u16) -> i32;
    fn ControlService(service: isize, control: u32, status: *mut ServiceStatus) -> i32;
    fn DeleteService(service: isize) -> i32;
    fn CloseServiceHandle(handle: isize) -> i32;
}

#[cfg(target_os = "windows")]
const SC_MANAGER_CONNECT: u32 = 0x0001;
#[cfg(target_os = "windows")]
const SC_MANAGER_CREATE_SERVICE: u32 = 0x0002;
#[cfg(target_os = "windows")]
const SERVICE_DELETE: u32 = 0x0001;
#[cfg(target_os = "windows")]
const SERVICE_QUERY_STATUS: u32 = 0x0004;
#[cfg(target_os = "windows")]
const SERVICE_START: u32 = 0x0010;
#[cfg(target_os = "windows")]
const SERVICE_STOP: u32 = 0x0020;
#[cfg(target_os = "windows")]
const SERVICE_KERNEL_DRIVER: u32 = 0x0000_0001;
#[cfg(target_os = "windows")]
const SERVICE_DEMAND_START: u32 = 0x0000_0003;
#[cfg(target_os = "windows")]
const SERVICE_ERROR_NORMAL: u32 = 0x0000_0001;
#[cfg(target_os = "windows")]
const SERVICE_RUNNING: u32 = 0x0000_0004;
#[cfg(target_os = "windows")]
const SERVICE_CONTROL_STOP: u32 = 0x0000_0001;
#[cfg(target_os = "windows")]
const ERROR_ACCESS_DENIED: i32 = 5;
#[cfg(target_os = "windows")]
const ERROR_SERVICE_ALREADY_RUNNING: i32 = 1056;
#[cfg(target_os = "windows")]
const ERROR_SERVICE_DOES_NOT_EXIST: i32 = 1060;

#[cfg(target_os = "windows")]
fn wide_service_name() -> Vec<u16> {
    std::ffi::OsStr::new(DRIVER_SERVICE)
        .encode_wide()
        .chain(Some(0))
        .collect()
}

#[cfg(target_os = "windows")]
fn last_win32_error() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

#[cfg(target_os = "windows")]
fn sc_error(action: &str, code: i32) -> String {
    match code {
        ERROR_ACCESS_DENIED => format!(
            "{action} JiaoLong 内核驱动服务失败：拒绝访问，请以管理员身份运行应用，或检查安全软件是否拦截服务控制。"
        ),
        ERROR_SERVICE_ALREADY_RUNNING => String::new(),
        1275 | 577 => format!(
            "{action} JiaoLong 内核驱动失败：Windows 驱动签名或内存完整性（HVCI）设置阻止了驱动加载。"
        ),
        ERROR_SERVICE_DOES_NOT_EXIST => {
            format!("{action} JiaoLong 内核驱动服务失败：服务不存在。")
        }
        _ => format!(
            "{action} JiaoLong 内核驱动服务失败（Win32 错误 {code}）：{}",
            std::io::Error::from_raw_os_error(code)
        ),
    }
}

#[cfg(target_os = "windows")]
fn ensure_driver_service(sys_path: &Path) -> Result<(bool, bool), String> {
    let name = wide_service_name();
    let manager = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
    if manager == 0 {
        return Err(sc_error("连接", last_win32_error()));
    }

    let service = unsafe {
        OpenServiceW(
            manager,
            name.as_ptr(),
            SERVICE_QUERY_STATUS | SERVICE_START,
        )
    };
    if service != 0 {
        let mut status = ServiceStatus::default();
        let query_result = unsafe { QueryServiceStatus(service, &mut status) };
        if query_result == 0 {
            let code = last_win32_error();
            unsafe {
                CloseServiceHandle(service);
                CloseServiceHandle(manager);
            }
            return Err(sc_error("查询", code));
        }
        let mut started = false;
        if status.current_state != SERVICE_RUNNING {
            let start_result = unsafe { StartServiceW(service, 0, std::ptr::null()) };
            let code = last_win32_error();
            if start_result == 0 && code != ERROR_SERVICE_ALREADY_RUNNING {
                unsafe {
                    CloseServiceHandle(service);
                    CloseServiceHandle(manager);
                }
                return Err(sc_error("启动", code));
            }
            started = true;
        }
        unsafe {
            CloseServiceHandle(service);
            CloseServiceHandle(manager);
        }
        return Ok((started, false));
    }
    let open_code = last_win32_error();
    unsafe { CloseServiceHandle(manager) };
    if open_code != ERROR_SERVICE_DOES_NOT_EXIST {
        return Err(sc_error("查询", open_code));
    }

    let manager = unsafe {
        OpenSCManagerW(
            std::ptr::null(),
            std::ptr::null(),
            SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE,
        )
    };
    if manager == 0 {
        return Err(sc_error("创建（需管理员权限）", last_win32_error()));
    }
    let binary: Vec<u16> = sys_path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let service = unsafe {
        CreateServiceW(
            manager,
            name.as_ptr(),
            name.as_ptr(),
            SERVICE_START | SERVICE_DELETE,
            SERVICE_KERNEL_DRIVER,
            SERVICE_DEMAND_START,
            SERVICE_ERROR_NORMAL,
            binary.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if service == 0 {
        let code = last_win32_error();
        unsafe { CloseServiceHandle(manager) };
        return Err(sc_error("创建", code));
    }
    let start_result = unsafe { StartServiceW(service, 0, std::ptr::null()) };
    let code = last_win32_error();
    if start_result == 0 && code != ERROR_SERVICE_ALREADY_RUNNING {
        unsafe {
            DeleteService(service);
            CloseServiceHandle(service);
            CloseServiceHandle(manager);
        }
        return Err(sc_error("启动", code));
    }
    unsafe {
        CloseServiceHandle(service);
        CloseServiceHandle(manager);
    }
    Ok((true, true))
}

#[cfg(target_os = "windows")]
fn cleanup_driver_service(started_here: bool, created_here: bool) {
    if !started_here && !created_here {
        return;
    }
    let name = wide_service_name();
    unsafe {
        let manager =
            OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if manager == 0 {
            return;
        }
        let service = OpenServiceW(
            manager,
            name.as_ptr(),
            SERVICE_QUERY_STATUS | SERVICE_STOP | SERVICE_DELETE,
        );
        if service != 0 {
            if started_here {
                let mut status = ServiceStatus::default();
                let _ = ControlService(service, SERVICE_CONTROL_STOP, &mut status);
            }
            if created_here {
                let _ = DeleteService(service);
            }
            CloseServiceHandle(service);
        }
        CloseServiceHandle(manager);
    }
}

#[cfg(not(target_os = "windows"))]
fn ensure_driver_service(_sys_path: &Path) -> Result<(bool, bool), String> {
    Err("内核驱动服务管理仅支持 Windows".into())
}

#[cfg(not(target_os = "windows"))]
fn cleanup_driver_service(_started_here: bool, _created_here: bool) {}

unsafe fn get_export<T: Copy>(module: *mut c_void, name: &str) -> Result<T, String> {
    let name = CString::new(name).map_err(|error| error.to_string())?;
    let address = GetProcAddress(module, name.as_ptr());
    if address.is_null() {
        return Err(format!("驱动 DLL 缺少接口 {}", name.to_string_lossy()));
    }
    Ok(std::mem::transmute_copy(&address))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Debug, PartialEq, Eq)]
    enum Op {
        Read(u16),
        Write(u16, u8),
    }

    struct MockPortIo {
        ops: RefCell<Vec<Op>>,
        read_value: u8,
    }

    impl PortIo for MockPortIo {
        fn read_port(&self, address: u16) -> Result<u8, String> {
            self.ops.borrow_mut().push(Op::Read(address));
            Ok(self.read_value)
        }

        fn write_port(&self, address: u16, value: u8) -> Result<(), String> {
            self.ops.borrow_mut().push(Op::Write(address, value));
            Ok(())
        }
    }

    fn i2ec_select_ops(address: u16) -> Vec<Op> {
        vec![
            Op::Write(0x4E, 0x2E),
            Op::Write(0x4F, 0x11),
            Op::Write(0x4E, 0x2F),
            Op::Write(0x4F, (address >> 8) as u8),
            Op::Write(0x4E, 0x2E),
            Op::Write(0x4F, 0x10),
            Op::Write(0x4E, 0x2F),
            Op::Write(0x4F, address as u8),
        ]
    }

    #[test]
    fn ec_read_uses_blding64_i2ec_handshake_without_clobbering_data_port() {
        let io = MockPortIo {
            ops: RefCell::new(Vec::new()),
            read_value: 0x55,
        };
        let value = ec_ram_read(&io, 0x2000).unwrap();
        assert_eq!(value, 0x55);

        let mut expected = i2ec_select_ops(0x2000);
        expected.extend([
            Op::Write(0x4E, 0x2E),
            Op::Write(0x4F, 0x12),
            Op::Write(0x4E, 0x2F),
            Op::Read(0x4F),
        ]);
        assert_eq!(*io.ops.borrow(), expected);
    }

    #[test]
    fn ec_write_and_fan_control_match_blding64_sequence() {
        let io = MockPortIo {
            ops: RefCell::new(Vec::new()),
            read_value: 0x04,
        };
        apply_gpu_fan_speed(&io, 32).unwrap();
        apply_cpu_fan_speed(&io, 28).unwrap();

        let mut expected = Vec::new();
        // GPU: write 0xC83D = 32, read 0x0B20 (0x04), write 0x0B20 = 0x0C
        expected.extend(i2ec_select_ops(GPU_FAN_REGISTER));
        expected.extend([
            Op::Write(0x4E, 0x2E),
            Op::Write(0x4F, 0x12),
            Op::Write(0x4E, 0x2F),
            Op::Write(0x4F, 32),
        ]);
        expected.extend(i2ec_select_ops(FAN_CONTROL_REGISTER));
        expected.extend([
            Op::Write(0x4E, 0x2E),
            Op::Write(0x4F, 0x12),
            Op::Write(0x4E, 0x2F),
            Op::Read(0x4F),
        ]);
        expected.extend(i2ec_select_ops(FAN_CONTROL_REGISTER));
        expected.extend([
            Op::Write(0x4E, 0x2E),
            Op::Write(0x4F, 0x12),
            Op::Write(0x4E, 0x2F),
            Op::Write(0x4F, 0x04 | 0x08),
        ]);
        // CPU: write 0xC83C = 28, read 0x0B20 (0x04), write 0x0B20 = 0x06
        expected.extend(i2ec_select_ops(CPU_FAN_REGISTER));
        expected.extend([
            Op::Write(0x4E, 0x2E),
            Op::Write(0x4F, 0x12),
            Op::Write(0x4E, 0x2F),
            Op::Write(0x4F, 28),
        ]);
        expected.extend(i2ec_select_ops(FAN_CONTROL_REGISTER));
        expected.extend([
            Op::Write(0x4E, 0x2E),
            Op::Write(0x4F, 0x12),
            Op::Write(0x4E, 0x2F),
            Op::Read(0x4F),
        ]);
        expected.extend(i2ec_select_ops(FAN_CONTROL_REGISTER));
        expected.extend([
            Op::Write(0x4E, 0x2E),
            Op::Write(0x4F, 0x12),
            Op::Write(0x4E, 0x2F),
            Op::Write(0x4F, 0x04 | 0x02),
        ]);
        assert_eq!(*io.ops.borrow(), expected);
    }

    #[test]
    fn speed_byte_clamps_to_max_fan_byte() {
        assert_eq!(speed_byte(0.0), 0);
        assert_eq!(speed_byte(1600.0), 16);
        assert_eq!(speed_byte(6800.0), 68);
        assert_eq!(speed_byte(8000.0), 68);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn service_error_messages_are_actionable() {
        assert!(sc_error("查询", 5).contains("管理员"));
        assert!(sc_error("启动", 1275).contains("驱动签名"));
        assert!(sc_error("查询", 1056).is_empty());
        assert!(sc_error("查询", 1060).contains("服务不存在"));
        let name = wide_service_name();
        assert_eq!(name.last(), Some(&0));
        assert_eq!(
            String::from_utf16_lossy(&name[..name.len() - 1]),
            DRIVER_SERVICE
        );
    }
}
