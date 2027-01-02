//! Native Rust port of Zcodeoooo/JiaoLong16Pro-Battery-threshold (BM5235 / MRID6).
//! Uses the existing JiaoLongDriver64 port I/O driver via `fan_control::with_ec_driver`
//! (ports 0x62/0x66, EC firmware commands 0x92 read / 0x93 write, high byte first).
//! Never runs automatically on startup and never retries failed EC writes.

use std::time::{Duration, Instant};

const EC_DATA_PORT: u16 = 0x62;
const EC_CMD_PORT: u16 = 0x66;
const NATIVE_MODE: u8 = 0x48;
const NATIVE_STATE: u8 = 0x32;
const NORMAL_STATES: &[u8] = &[0x01, 0x02, 0x04, 0x05, 0x10, 0x11, 0x12, 0x20];
const FLAG_ADDRESS: u16 = 0x83C1;
const FLAG_MASK: u8 = 0x10;
const VERIFIED_FLAG_VERSIONS: &[[u8; 4]] = &[
    [0x00, 0x1F, 0x00, 0x00],
    [0x00, 0x23, 0x00, 0x00],
    [0x00, 0x28, 0x00, 0x00],
];

const READ_ADDRESSES: &[u16] = &[
    0x8150, 0x8151, 0x8152, 0x8153, 0x8154, 0x8370, 0x837C, 0x837D, 0x8394, 0x8395, 0x83A0,
    0x83A1, 0x83A2, 0x83C0, 0x8410, 0x8411, 0x8412, 0x8413, 0x8460, 0x847C,
];

#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsBatteryStatus {
    pub ac_online: Option<bool>,
    pub soc_percent: Option<u8>,
    pub battery_present: Option<bool>,
    pub charging: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct BatteryEcSnapshot {
    pub version: [u8; 4],
    pub soc_percent: u8,
    pub ac_online: bool,
    pub battery_present: bool,
    pub charging: bool,
    pub discharging: bool,
    pub mode: u8,
    pub state: u8,
    pub mailbox_command: u8,
    pub mailbox_result: u8,
    pub requested_current_zero: bool,
    pub raw_8394: u8,
    pub raw_8395: u8,
    pub native_substate: u8,
    pub native_high: u8,
    pub native_low: u8,
    #[allow(dead_code)]
    pub mailbox_high: u8,
    #[allow(dead_code)]
    pub mailbox_low: u8,
    pub configuration_reused: bool,
}

impl BatteryEcSnapshot {
    pub fn version_text(&self) -> String {
        format!(
            "{:02X}.{:02X}.{:02X}.{:02X}",
            self.version[0], self.version[1], self.version[2], self.version[3]
        )
    }

    #[allow(dead_code)]
    pub fn native_enabled(&self) -> bool {
        self.mode == NATIVE_MODE
    }

    pub fn native_settled(&self) -> bool {
        self.mode == NATIVE_MODE
            && self.state == NATIVE_STATE
            && matches!(self.native_substate, 2 | 3)
    }

    pub fn native_state_clean(&self) -> bool {
        self.native_substate == 0 && (self.raw_8395 & 0x07) == 0
    }

    pub fn normal_policy_active(&self) -> bool {
        self.mode == 0 && NORMAL_STATES.contains(&self.state) && self.raw_8394 == 0
    }

    pub fn mode_label(&self) -> &'static str {
        match self.mode {
            0x00 => "默认充电",
            0x02 => "停止充电",
            0x48 if self.native_settled() => "原生阈值已生效",
            0x48 if self.native_substate == 1 => "原生阈值初始化中",
            0x48 => "原生阈值已提交",
            _ => "未知模式",
        }
    }

    fn state_detail(&self) -> String {
        format!(
            "mode={:02X}, state={:02X}, 83A0={:02X}, 8394={:02X}, 8395={:02X}",
            self.mode, self.state, self.native_substate, self.raw_8394, self.raw_8395
        )
    }
}

#[derive(Debug, Clone)]
pub struct PowerFlagSnapshot {
    pub version: [u8; 4],
    pub raw_byte: u8,
    pub bit4: bool,
    pub mailbox_command: u8,
}

impl PowerFlagSnapshot {
    pub fn version_text(&self) -> String {
        format!(
            "{:02X}.{:02X}.{:02X}.{:02X}",
            self.version[0], self.version[1], self.version[2], self.version[3]
        )
    }

    pub fn is_verified_version(&self) -> bool {
        is_verified_flag_ec_version(self.version)
    }
}

pub fn is_verified_flag_ec_version(version: [u8; 4]) -> bool {
    VERIFIED_FLAG_VERSIONS.contains(&version)
}

#[cfg(target_os = "windows")]
pub fn windows_status() -> Result<WindowsBatteryStatus, String> {
    #[repr(C)]
    #[derive(Default)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    }

    let mut status = SystemPowerStatus::default();
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return Err("读取 Windows 电源状态失败".into());
    }
    Ok(WindowsBatteryStatus {
        ac_online: match status.ac_line_status {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        soc_percent: (status.battery_life_percent <= 100).then_some(status.battery_life_percent),
        battery_present: (status.battery_flag != 255)
            .then_some((status.battery_flag & 128) == 0),
        charging: (status.battery_flag != 255).then_some((status.battery_flag & 8) != 0),
    })
}

#[cfg(not(target_os = "windows"))]
pub fn windows_status() -> Result<WindowsBatteryStatus, String> {
    Err("电池阈值控制仅支持 Windows".into())
}

#[cfg(target_os = "windows")]
struct SingleInstanceMutex(isize);

#[cfg(target_os = "windows")]
impl SingleInstanceMutex {
    fn acquire() -> Result<Self, String> {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateMutexW(
                attrs: *const std::ffi::c_void,
                initial_owner: i32,
                name: *const u16,
            ) -> isize;
            fn GetLastError() -> u32;
            fn ReleaseMutex(handle: isize) -> i32;
            fn CloseHandle(handle: isize) -> i32;
        }
        const ERROR_ALREADY_EXISTS: u32 = 183;
        let name: Vec<u16> = std::ffi::OsStr::new(r"Global\BM5235BatteryPrototype")
            .encode_wide()
            .chain(Some(0))
            .collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
        if handle == 0 {
            return Err("创建电池控制互斥锁失败".into());
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                ReleaseMutex(handle);
                CloseHandle(handle);
            }
            return Err("检测到其他电池控制程序正在运行，已跳过 EC 通信".into());
        }
        Ok(Self(handle))
    }
}

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceMutex {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn ReleaseMutex(handle: isize) -> i32;
            fn CloseHandle(handle: isize) -> i32;
        }
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

trait EcBus {
    fn transact(&mut self, command: u8, data: &[u8], expect_output: bool) -> Result<u8, String>;
    fn is_poisoned(&self) -> bool;
    fn poison(&mut self);

    fn read_xdata(&mut self, address: u16) -> Result<u8, String> {
        if !READ_ADDRESSES.contains(&address) && address != FLAG_ADDRESS {
            return Err(format!("不允许读取未分析的 EC 地址 0x{address:04X}"));
        }
        self.transact(0x92, &[(address >> 8) as u8, address as u8], true)
    }

    fn write_threshold_mailbox(&mut self, address: u16, value: u8) -> Result<(), String> {
        let fixed = matches!(
            (address, value),
            (0x8151, 0x0D) | (0x8151, 0x0E) | (0x8151, 0x0F) | (0x8150, 0x10)
        );
        let param = matches!(address, 0x8153 | 0x8154) && (1..=100).contains(&value);
        if !fixed && !param {
            return Err("拒绝写入未授权的阈值邮箱参数".into());
        }
        self.transact(0x93, &[(address >> 8) as u8, address as u8, value], false)?;
        Ok(())
    }

    fn write_flag_mailbox(&mut self, address: u16, value: u8) -> Result<(), String> {
        let allowed = matches!(
            (address, value),
            (0x8151, 0x03) | (0x8151, 0x04) | (0x8150, 0xF0)
        );
        if !allowed {
            return Err("拒绝写入未授权的关机标志邮箱参数".into());
        }
        self.transact(0x93, &[(address >> 8) as u8, address as u8, value], false)?;
        Ok(())
    }

    fn snapshot(&mut self) -> Result<BatteryEcSnapshot, String> {
        let mut get = |addr: u16| self.read_xdata(addr);
        let v0 = get(0x8410)?;
        let v1 = get(0x8411)?;
        let v2 = get(0x8412)?;
        let v3 = get(0x8413)?;
        let soc_percent = get(0x847C)?;
        let flags = get(0x8460)?;
        let mode = get(0x83C0)?;
        let state = get(0x8370)?;
        let mailbox_command = get(0x8150)?;
        let mailbox_result = get(0x8152)?;
        let cur_lo = get(0x837C)?;
        let cur_hi = get(0x837D)?;
        let raw_8394 = get(0x8394)?;
        let raw_8395 = get(0x8395)?;
        let native_substate = get(0x83A0)?;
        let native_high = get(0x83A1)?;
        let native_low = get(0x83A2)?;
        let mailbox_high = get(0x8153)?;
        let mailbox_low = get(0x8154)?;
        Ok(BatteryEcSnapshot {
            version: [v0, v1, v2, v3],
            soc_percent,
            ac_online: (flags & 1) != 0,
            battery_present: (flags & 2) != 0,
            charging: (flags & 4) != 0,
            discharging: (flags & 8) != 0,
            mode,
            state,
            mailbox_command,
            mailbox_result,
            requested_current_zero: cur_lo == 0 && cur_hi == 0,
            raw_8394,
            raw_8395,
            native_substate,
            native_high,
            native_low,
            mailbox_high,
            mailbox_low,
            configuration_reused: false,
        })
    }

    fn flag_snapshot(&mut self) -> Result<PowerFlagSnapshot, String> {
        let version = [
            self.read_xdata(0x8410)?,
            self.read_xdata(0x8411)?,
            self.read_xdata(0x8412)?,
            self.read_xdata(0x8413)?,
        ];
        let raw_byte = self.read_xdata(FLAG_ADDRESS)?;
        let mailbox_command = self.read_xdata(0x8150)?;
        Ok(PowerFlagSnapshot {
            version,
            raw_byte,
            bit4: (raw_byte & FLAG_MASK) != 0,
            mailbox_command,
        })
    }
}

struct DriverEcBus<'a> {
    session: &'a crate::modules::fan_control::EcDriverSession,
    poisoned: bool,
}

impl<'a> DriverEcBus<'a> {
    fn new(session: &'a crate::modules::fan_control::EcDriverSession) -> Self {
        Self {
            session,
            poisoned: false,
        }
    }
}

fn wait_ec_status(
    read_port: &mut dyn FnMut(u16) -> Result<u8, String>,
    mask: u8,
    expected: u8,
    timeout: Duration,
) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        let status = read_port(EC_CMD_PORT)?;
        if status == 0xFF {
            return Err("EC 状态为 0xFF：控制器或驱动不可用".into());
        }
        if (status & mask) == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("EC 端口等待超时，事务状态未知".into());
        }
        std::thread::sleep(Duration::from_micros(500));
    }
}

impl EcBus for DriverEcBus<'_> {
    fn transact(&mut self, command: u8, data: &[u8], expect_output: bool) -> Result<u8, String> {
        if self.poisoned {
            return Err("上一笔 EC 事务异常，已禁用后续 I/O".into());
        }
        let result = self.session.with_io_lock(|read_port, write_port| {
            let status = read_port(EC_CMD_PORT)?;
            if status == 0xFF || (status & 0x23) != 0 {
                return Err(format!(
                    "EC 繁忙或存在未处理的 SCI 中断 (0x{status:02X})，未发送命令"
                ));
            }
            write_port(EC_CMD_PORT, command)?;
            for &value in data {
                wait_ec_status(read_port, 2, 0, Duration::from_millis(250))?;
                write_port(EC_DATA_PORT, value)?;
            }
            wait_ec_status(read_port, 2, 0, Duration::from_millis(250))?;
            if expect_output {
                wait_ec_status(read_port, 1, 1, Duration::from_millis(250))?;
                read_port(EC_DATA_PORT)
            } else {
                Ok(0)
            }
        });
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }

    fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    fn poison(&mut self) {
        self.poisoned = true;
    }
}

fn validate_status(
    ec: &BatteryEcSnapshot,
    os: WindowsBatteryStatus,
    require_ac: bool,
) -> Result<(), String> {
    if !matches!(ec.mode, 0x00 | 0x02 | NATIVE_MODE) {
        return Err(format!(
            "检测到未知电池控制模式 (0x{:02X})，已拒绝写入",
            ec.mode
        ));
    }
    if ec.mailbox_command != 0 {
        return Err("EC 固件邮箱正忙，已拒绝写入".into());
    }
    if !ec.battery_present || os.battery_present != Some(true) {
        return Err("电池在位状态未知或不一致，已拒绝写入".into());
    }
    let (Some(os_ac), Some(os_soc)) = (os.ac_online, os.soc_percent) else {
        return Err("Windows 电源/电量读取未知，已拒绝写入".into());
    };
    if ec.soc_percent > 100 {
        return Err("EC 电量读数异常，已拒绝写入".into());
    }
    if ec.ac_online != os_ac || ec.soc_percent.abs_diff(os_soc) > 5 {
        return Err("EC 与 Windows 电源/电量读数不一致，已拒绝写入".into());
    }
    if require_ac && !ec.ac_online {
        return Err("请连接电源适配器后再执行此操作".into());
    }
    Ok(())
}

fn check_mailbox(bus: &mut impl EcBus, expected_mode: u8) -> Result<(), String> {
    if bus.read_xdata(0x8150)? != 0 || bus.read_xdata(0x83C0)? != expected_mode {
        return Err("提交前 EC 模式或邮箱发生变化，已取消写入".into());
    }
    Ok(())
}

fn finish_command(
    bus: &mut impl EcBus,
    expected_mode: u8,
) -> Result<BatteryEcSnapshot, String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    while bus.read_xdata(0x8150)? != 0 {
        if Instant::now() >= deadline {
            bus.poison();
            return Err("EC 邮箱执行超时，未进行自动重试或回滚".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if bus.read_xdata(0x8152)? != 0x55 || bus.read_xdata(0x83C0)? != expected_mode {
        bus.poison();
        return Err("EC 邮箱返回码或模式不匹配，请先重新读取状态".into());
    }
    bus.snapshot()
}

fn wait_normal(
    bus: &mut impl EcBus,
    os_fn: &dyn Fn() -> Result<WindowsBatteryStatus, String>,
    require_clean: bool,
) -> Result<BatteryEcSnapshot, String> {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let snapshot = bus.snapshot()?;
        validate_status(&snapshot, os_fn()?, false)?;
        if snapshot.normal_policy_active() && (!require_clean || snapshot.native_state_clean()) {
            return Ok(snapshot);
        }
        if Instant::now() >= deadline {
            let cond = if require_clean {
                "纯净初始化状态"
            } else {
                "默认充电状态"
            };
            return Err(format!(
                "等待{cond}超时（{}），未继续提交",
                snapshot.state_detail()
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn disable_native_inner(
    bus: &mut impl EcBus,
    os_fn: &dyn Fn() -> Result<WindowsBatteryStatus, String>,
) -> Result<BatteryEcSnapshot, String> {
    let before = bus.snapshot()?;
    validate_status(&before, os_fn()?, false)?;
    if before.mode != 0 {
        check_mailbox(bus, before.mode)?;
        bus.write_threshold_mailbox(0x8151, 0x0F)?;
        bus.write_threshold_mailbox(0x8150, 0x10)?;
        finish_command(bus, 0)?;
    }
    wait_normal(bus, os_fn, false)
}

fn prepare_native_state(
    bus: &mut impl EcBus,
    os_fn: &dyn Fn() -> Result<WindowsBatteryStatus, String>,
    snapshot: BatteryEcSnapshot,
) -> Result<BatteryEcSnapshot, String> {
    if snapshot.native_state_clean() {
        return Ok(snapshot);
    }
    if !snapshot.normal_policy_active() || snapshot.native_substate > 3 {
        return Err(format!(
            "检测到未识别的残留状态（{}），已中止",
            snapshot.state_detail()
        ));
    }
    validate_status(&snapshot, os_fn()?, true)?;
    check_mailbox(bus, 0)?;
    bus.write_threshold_mailbox(0x8151, 0x0E)?;
    check_mailbox(bus, 0)?;
    bus.write_threshold_mailbox(0x8150, 0x10)?;
    finish_command(bus, 2)?;
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let stopped = bus.snapshot()?;
        validate_status(&stopped, os_fn()?, true)?;
        if stopped.mode == 2
            && stopped.state == 0x31
            && stopped.raw_8394 == 0x22
            && stopped.requested_current_zero
        {
            break;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "预处理停充状态未确认（{}），请先手动恢复默认充电",
                stopped.state_detail()
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    check_mailbox(bus, 2)?;
    bus.write_threshold_mailbox(0x8151, 0x0F)?;
    check_mailbox(bus, 2)?;
    bus.write_threshold_mailbox(0x8150, 0x10)?;
    finish_command(bus, 0)?;
    wait_normal(bus, os_fn, true)
}

fn guard_start(
    snapshot: &BatteryEcSnapshot,
    os: WindowsBatteryStatus,
    high: u8,
    allow_initial_discharge: bool,
) -> Result<(), String> {
    validate_status(snapshot, os, true)?;
    let max_soc = snapshot.soc_percent.max(os.soc_percent.unwrap_or(0));
    if !allow_initial_discharge && max_soc >= high {
        return Err(format!(
            "当前电量 {max_soc}% ≥ 停止阈值 {high}%，默认禁止触发高电量初始化放电；如需强行启用请勾选「允许高电量初始化放电」"
        ));
    }
    Ok(())
}

fn enable_native_inner(
    bus: &mut impl EcBus,
    os_fn: &dyn Fn() -> Result<WindowsBatteryStatus, String>,
    low: u8,
    high: u8,
    allow_initial_discharge: bool,
) -> Result<BatteryEcSnapshot, String> {
    if !(low > 0 && low < high && high <= 100) {
        return Err("阈值需满足整数 0 < 开始 < 停止 ≤ 100".into());
    }
    let before = bus.snapshot()?;
    validate_status(&before, os_fn()?, true)?;
    if before.native_settled() && before.native_low == low && before.native_high == high {
        let mut reused = before;
        reused.configuration_reused = true;
        return Ok(reused);
    }
    guard_start(&before, os_fn()?, high, allow_initial_discharge)?;
    let normal = if before.mode != 0 {
        disable_native_inner(bus, os_fn)?
    } else {
        wait_normal(bus, os_fn, false)?
    };
    guard_start(&normal, os_fn()?, high, allow_initial_discharge)?;
    let clean = prepare_native_state(bus, os_fn, normal)?;
    guard_start(&clean, os_fn()?, high, allow_initial_discharge)?;
    check_mailbox(bus, 0)?;
    bus.write_threshold_mailbox(0x8153, high)?;
    check_mailbox(bus, 0)?;
    bus.write_threshold_mailbox(0x8154, low)?;
    check_mailbox(bus, 0)?;
    if bus.read_xdata(0x8153)? != high || bus.read_xdata(0x8154)? != low {
        bus.poison();
        return Err("阈值参数回读不匹配，未发送启用命令".into());
    }
    bus.write_threshold_mailbox(0x8151, 0x0D)?;
    let recheck = bus.snapshot()?;
    guard_start(&recheck, os_fn()?, high, allow_initial_discharge)?;
    check_mailbox(bus, 0)?;
    bus.write_threshold_mailbox(0x8150, 0x10)?;
    let mut after = finish_command(bus, NATIVE_MODE)?;
    if after.native_high != high || after.native_low != low {
        bus.poison();
        return Err("原生阈值回读不匹配，请重新读取 EC 状态核对".into());
    }
    after.configuration_reused = false;
    Ok(after)
}

fn set_power_flag_inner(bus: &mut impl EcBus, value: bool) -> Result<PowerFlagSnapshot, String> {
    let before = bus.flag_snapshot()?;
    if before.mailbox_command != 0 || bus.read_xdata(0x8150)? != 0 {
        return Err("EC 固件邮箱正忙，未写入关机标志".into());
    }
    if before.bit4 == value {
        let confirmed = bus.flag_snapshot()?;
        if confirmed.bit4 == value {
            return Ok(confirmed);
        }
    }
    let subcmd = if value { 0x03 } else { 0x04 };
    bus.write_flag_mailbox(0x8151, subcmd)?;
    if bus.read_xdata(0x8150)? != 0 || bus.read_xdata(0x8151)? != subcmd {
        return Err("提交前关机标志邮箱发生变化，未发送触发命令".into());
    }
    bus.write_flag_mailbox(0x8150, 0xF0)?;
    let deadline = Instant::now() + Duration::from_secs(3);
    while bus.read_xdata(0x8150)? != 0 {
        if Instant::now() >= deadline {
            bus.poison();
            return Err("EC 关机标志邮箱超时，未自动重试".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if bus.read_xdata(0x8152)? != 0x55 {
        bus.poison();
        return Err("EC 关机标志返回码异常，请重新读取确认".into());
    }
    let after = bus.flag_snapshot()?;
    if after.bit4 != value {
        bus.poison();
        return Err("EC 关机标志回读不匹配，未自动重试".into());
    }
    Ok(after)
}

fn with_ec_bus<T>(f: impl FnOnce(&mut DriverEcBus<'_>) -> Result<T, String>) -> Result<T, String> {
    #[cfg(target_os = "windows")]
    let _mutex = SingleInstanceMutex::acquire()?;
    crate::modules::fan_control::with_ec_driver(|session| {
        let mut bus = DriverEcBus::new(session);
        let result = f(&mut bus);
        if bus.is_poisoned() && result.is_ok() {
            return Err("EC 通信状态异常".into());
        }
        result
    })
}

pub fn inspect_ec() -> Result<BatteryEcSnapshot, String> {
    with_ec_bus(|bus| bus.snapshot())
}

pub fn enable_native(
    low: u8,
    high: u8,
    allow_initial_discharge: bool,
) -> Result<BatteryEcSnapshot, String> {
    with_ec_bus(|bus| enable_native_inner(bus, &windows_status, low, high, allow_initial_discharge))
}

pub fn disable_native() -> Result<BatteryEcSnapshot, String> {
    with_ec_bus(|bus| disable_native_inner(bus, &windows_status))
}

pub fn read_power_flag() -> Result<PowerFlagSnapshot, String> {
    with_ec_bus(|bus| bus.flag_snapshot())
}

pub fn set_power_flag_bit4(value: bool) -> Result<PowerFlagSnapshot, String> {
    with_ec_bus(|bus| set_power_flag_inner(bus, value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MockBus {
        regs: HashMap<u16, u8>,
        writes: Vec<(u16, u8)>,
        poisoned: bool,
    }

    impl MockBus {
        fn clean_normal(soc: u8) -> Self {
            let mut regs = HashMap::new();
            for &a in READ_ADDRESSES {
                regs.insert(a, 0);
            }
            regs.insert(0x8411, 0x28);
            regs.insert(0x847C, soc);
            regs.insert(0x8460, 0x03); // AC + battery present
            regs.insert(0x8370, 0x01); // normal state
            regs.insert(0x83C1, 0x05);
            Self {
                regs,
                writes: Vec::new(),
                poisoned: false,
            }
        }
    }

    impl EcBus for MockBus {
        fn transact(&mut self, command: u8, data: &[u8], expect_output: bool) -> Result<u8, String> {
            match command {
                0x92 if expect_output && data.len() == 2 => {
                    let addr = u16::from_be_bytes([data[0], data[1]]);
                    Ok(*self.regs.get(&addr).unwrap_or(&0))
                }
                0x93 if !expect_output && data.len() == 3 => {
                    let addr = u16::from_be_bytes([data[0], data[1]]);
                    let value = data[2];
                    self.writes.push((addr, value));
                    self.regs.insert(addr, value);
                    if addr == 0x8150 && value == 0x10 {
                        let sub = *self.regs.get(&0x8151).unwrap_or(&0);
                        match sub {
                            0x0D => {
                                let hi = *self.regs.get(&0x8153).unwrap_or(&0);
                                let lo = *self.regs.get(&0x8154).unwrap_or(&0);
                                self.regs.insert(0x83A1, hi);
                                self.regs.insert(0x83A2, lo);
                                self.regs.insert(0x83C0, NATIVE_MODE);
                                self.regs.insert(0x8370, NATIVE_STATE);
                                self.regs.insert(0x83A0, 2);
                                self.regs.insert(0x8152, 0x55);
                                self.regs.insert(0x8150, 0);
                            }
                            0x0F => {
                                self.regs.insert(0x83C0, 0);
                                self.regs.insert(0x8370, 0x01);
                                self.regs.insert(0x8394, 0);
                                self.regs.insert(0x8152, 0x55);
                                self.regs.insert(0x8150, 0);
                            }
                            _ => {}
                        }
                    } else if addr == 0x8150 && value == 0xF0 {
                        let sub = *self.regs.get(&0x8151).unwrap_or(&0);
                        let cur = *self.regs.get(&FLAG_ADDRESS).unwrap_or(&0);
                        let next = if sub == 0x03 {
                            cur | FLAG_MASK
                        } else {
                            cur & !FLAG_MASK
                        };
                        self.regs.insert(FLAG_ADDRESS, next);
                        self.regs.insert(0x8152, 0x55);
                        self.regs.insert(0x8150, 0);
                    }
                    Ok(0)
                }
                _ => Err("unexpected mock command".into()),
            }
        }

        fn is_poisoned(&self) -> bool {
            self.poisoned
        }

        fn poison(&mut self) {
            self.poisoned = true;
        }
    }

    #[test]
    fn rejects_invalid_threshold_bounds() {
        let mut bus = MockBus::clean_normal(50);
        let os = || {
            Ok(WindowsBatteryStatus {
                ac_online: Some(true),
                soc_percent: Some(50),
                battery_present: Some(true),
                charging: Some(true),
            })
        };
        assert!(enable_native_inner(&mut bus, &os, 80, 60, false).is_err());
        assert!(enable_native_inner(&mut bus, &os, 0, 80, false).is_err());
        assert!(enable_native_inner(&mut bus, &os, 60, 101, false).is_err());
        assert!(bus.writes.is_empty());
    }

    #[test]
    fn enable_native_writes_data_before_trigger_and_verifies_readback() {
        let mut bus = MockBus::clean_normal(50);
        let os = || {
            Ok(WindowsBatteryStatus {
                ac_online: Some(true),
                soc_percent: Some(50),
                battery_present: Some(true),
                charging: Some(true),
            })
        };
        let after = enable_native_inner(&mut bus, &os, 60, 80, false).unwrap();
        assert_eq!(after.mode, NATIVE_MODE);
        assert_eq!((after.native_low, after.native_high), (60, 80));
        assert_eq!(
            bus.writes,
            vec![(0x8153, 80), (0x8154, 60), (0x8151, 0x0D), (0x8150, 0x10)]
        );
    }

    #[test]
    fn guard_blocks_high_soc_without_opt_in() {
        let mut bus = MockBus::clean_normal(85);
        let os = || {
            Ok(WindowsBatteryStatus {
                ac_online: Some(true),
                soc_percent: Some(85),
                battery_present: Some(true),
                charging: Some(false),
            })
        };
        assert!(enable_native_inner(&mut bus, &os, 60, 80, false).is_err());
        assert!(bus.writes.is_empty());
    }

    #[test]
    fn power_flag_uses_f0_bit_commands_without_whole_byte_write() {
        let mut bus = MockBus::clean_normal(50);
        let after = set_power_flag_inner(&mut bus, true).unwrap();
        assert!(after.bit4);
        assert_eq!(after.raw_byte, 0x15);
        assert_eq!(bus.writes, vec![(0x8151, 0x03), (0x8150, 0xF0)]);
    }

    #[test]
    fn recognizes_verified_power_flag_ec_versions() {
        assert!(is_verified_flag_ec_version([0x00, 0x1F, 0x00, 0x00]));
        assert!(is_verified_flag_ec_version([0x00, 0x23, 0x00, 0x00]));
        assert!(is_verified_flag_ec_version([0x00, 0x28, 0x00, 0x00]));
        assert!(!is_verified_flag_ec_version([0x00, 0x24, 0x00, 0x00]));
    }
}
