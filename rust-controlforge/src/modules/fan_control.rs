use crate::config::{FanConfig, FanPoint};
#[cfg(target_os = "windows")]
use std::os::windows::ffi::OsStrExt;
use std::{
    ffi::{c_char, c_void, CString},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock, RwLock,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const DRIVER_SERVICE: &str = "JiaoLongDriver64";
const CPU_FAN_REGISTER: u16 = 0xC83C;
const GPU_FAN_REGISTER: u16 = 0xC83D;
const FAN_CONTROL_REGISTER: u16 = 0x0B20;
const MAX_FAN_BYTE: u8 = 68;
const RPM_UNIT: u16 = 100;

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
    io_lock: Mutex<()>,
}

// The EC driver API is serialized through io_lock and used by one service thread.
unsafe impl Send for EcDriver {}

impl EcDriver {
    fn load() -> Result<Self, String> {
        if !cfg!(target_os = "windows") {
            return Err("手动风扇控制仅支持 Windows".into());
        }
        let driver_dir = driver_directory()?;
        fs::create_dir_all(&driver_dir).map_err(|error| error.to_string())?;
        let dll_path = driver_dir.join("JiaoLongDriver64.dll");
        let sys_path = driver_dir.join("JiaoLongDriver64.sys");
        write_if_missing(&dll_path, DRIVER_DLL)?;
        write_if_missing(&sys_path, DRIVER_SYS)?;

        let (service_started_here, service_created_here) = ensure_driver_service(&sys_path)?;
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
            unsafe { FreeLibrary(module) };
            cleanup_driver_service(service_started_here, service_created_here);
            return Err("EC 驱动初始化失败".into());
        }

        let driver = Self {
            module,
            read_port,
            write_port,
            shutdown,
            service_started_here,
            service_created_here,
            io_lock: Mutex::new(()),
        };
        if driver.ec_read(0x2000) == 0x55 {
            let value = driver.ec_read(0x1060) | 0x80;
            driver.ec_write(0x1060, value)?;
        }
        Ok(driver)
    }

    fn read_port(&self, address: u16) -> Result<u8, String> {
        let mut value = 0;
        if unsafe { (self.read_port)(address, &mut value, 1) } {
            Ok(value)
        } else {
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

    fn select_register(&self, address: u16) -> Result<(), String> {
        self.write_port(0x4E, 0x11)?;
        self.write_port(0x4F, (address >> 8) as u8)?;
        self.write_port(0x4E, 0x10)?;
        self.write_port(0x4F, address as u8)
    }

    fn ec_read(&self, address: u16) -> u8 {
        let Ok(_guard) = self.io_lock.lock() else {
            return 0;
        };
        if self.select_register(address).is_err()
            || self.write_port(0x4E, 0x12).is_err()
            || self.write_port(0x4F, 0x00).is_err()
        {
            return 0;
        }
        self.read_port(0x4F).unwrap_or(0)
    }

    fn ec_write(&self, address: u16, value: u8) -> Result<(), String> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| "EC 控制锁异常".to_owned())?;
        self.select_register(address)?;
        self.write_port(0x4E, 0x12)?;
        self.write_port(0x4F, value)
    }

    fn set_fans(&self, cpu: u8, gpu: u8) -> Result<(), String> {
        self.ec_write(CPU_FAN_REGISTER, cpu)?;
        self.ec_write(GPU_FAN_REGISTER, gpu)?;
        let control = self.ec_read(FAN_CONTROL_REGISTER);
        self.ec_write(FAN_CONTROL_REGISTER, control | 0x0A)
    }

    fn release_fans(&self) -> Result<(), String> {
        self.ec_write(CPU_FAN_REGISTER, 0)?;
        self.ec_write(GPU_FAN_REGISTER, 0)?;
        self.ec_write(FAN_CONTROL_REGISTER, 0)
    }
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
                    Some((speed, speed))
                } else {
                    let cpu_temp = crate::modules::oem::get_oem_value(22)
                        .ok()
                        .filter(|value| (20..=120).contains(value))
                        .map(f64::from);
                    let gpu_temp = read_nvidia_temperature();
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

pub fn set_manual_speed(speed_rpm: u32, config: FanConfig) -> Result<(), String> {
    let service = SERVICE.get_or_init(|| Mutex::new(None));
    let service = service.lock().map_err(|_| "风扇服务锁异常".to_owned())?;
    let target = (f64::from(speed_rpm) / f64::from(RPM_UNIT))
        .round()
        .clamp(0.0, 80.0) as u8;
    if let Some(current) = service
        .as_ref()
        .filter(|service| service.running.load(Ordering::Relaxed))
    {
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

fn ensure_driver_service(sys_path: &Path) -> Result<(bool, bool), String> {
    let status = crate::modules::background_command("sc.exe")
        .args(["query", DRIVER_SERVICE])
        .output()
        .map_err(|error| format!("无法查询内核驱动服务：{error}"))?;
    let service_exists = status.status.success();
    let was_running = String::from_utf8_lossy(&status.stdout).contains("RUNNING");
    let mut created = false;
    if !service_exists {
        let create = crate::modules::background_command("sc.exe")
            .args([
                "create",
                DRIVER_SERVICE,
                "type=",
                "kernel",
                "start=",
                "demand",
                "binPath=",
            ])
            .arg(sys_path)
            .output()
            .map_err(|error| format!("无法创建内核驱动服务：{error}"))?;
        if !create.status.success() {
            return Err(sc_error("创建", &create.stdout, &create.stderr));
        }
        created = true;
    }
    if was_running {
        return Ok((false, created));
    }
    let start = crate::modules::background_command("sc.exe")
        .args(["start", DRIVER_SERVICE])
        .output()
        .map_err(|error| format!("无法启动内核驱动服务：{error}"))?;
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&start.stdout),
        String::from_utf8_lossy(&start.stderr)
    );
    if !start.status.success() && !output.contains("1056") {
        if created {
            let _ = crate::modules::background_command("sc.exe")
                .args(["delete", DRIVER_SERVICE])
                .output();
        }
        return Err(sc_error("启动", &start.stdout, &start.stderr));
    }
    Ok((true, created))
}

fn cleanup_driver_service(started_here: bool, created_here: bool) {
    if started_here {
        let _ = crate::modules::background_command("sc.exe")
            .args(["stop", DRIVER_SERVICE])
            .output();
    }
    if created_here {
        let _ = crate::modules::background_command("sc.exe")
            .args(["delete", DRIVER_SERVICE])
            .output();
    }
}

fn sc_error(action: &str, stdout: &[u8], stderr: &[u8]) -> String {
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(stdout).trim(),
        String::from_utf8_lossy(stderr).trim()
    );
    if output.is_empty() {
        format!("{action} JiaoLong 内核驱动失败。请检查管理员权限和 Windows 驱动签名设置。")
    } else if output.contains("拒绝访问") || output.contains("Access is denied") {
        format!("{action} JiaoLong 内核驱动失败：请以管理员身份运行应用。")
    } else if output.contains("1275") {
        format!("{action} JiaoLong 内核驱动失败：Windows 驱动签名或内存完整性设置阻止了驱动。")
    } else {
        format!("{action} JiaoLong 内核驱动失败：{output}")
    }
}

unsafe fn get_export<T: Copy>(module: *mut c_void, name: &str) -> Result<T, String> {
    let name = CString::new(name).map_err(|error| error.to_string())?;
    let address = GetProcAddress(module, name.as_ptr());
    if address.is_null() {
        return Err(format!("驱动 DLL 缺少接口 {}", name.to_string_lossy()));
    }
    Ok(std::mem::transmute_copy(&address))
}
