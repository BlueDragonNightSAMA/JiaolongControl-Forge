//! BM5235 / MRID6 电池充电阈值（ITE IT5570 EC 标准 ACPI EC 端口 0x62/0x66）。
//!
//! 协议与安全流程移植自 MIT 许可项目
//! <https://github.com/Zcodeoooo/JiaoLong16Pro-Battery-threshold>
//! (Copyright (c) 2026 xiaozhu)，仅保留 BM5235 已核对的 EC 版本
//! （00.28 / 00.24 / 00.23 / 00.21 / 00.1F）与原生阈值邮箱命令。
//! 00.21 的加入依据：实机只读快照显示 0x83C0=0x48（原生模式）、
//! 0x8370=0x32（已稳定）、0x83A1=0x50 / 0x83A2=0x3C（60/80 阈值），
//! 且参考项目当前实现已取消硬编码版本门禁，以邮箱状态与回读校验为准。
//!
//! 安全约束：
//! - 读取状态只发送 `0x92` 读事务，不写 EC RAM。
//! - `0x93` 邮箱写入只在用户明确点击启用/恢复时执行，且先做读取校验、
//!   机型模式校验、电量/电源交叉校验。
//! - 任一事务失败即锁定本模块（poison），不自动重试、不自动清理写入。
//! - 原生阈值启用后由 EC 固件维持，程序退出后仍生效；恢复默认通过
//!   `0x8151=0x0F` + `0x8150=0x10` 完成。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CMD_PORT: u16 = 0x66;
const DATA_PORT: u16 = 0x62;

const NATIVE_MODE: u8 = 0x48;
const NATIVE_STATE: u8 = 0x32;
const NORMAL_STATES: [u8; 8] = [0x01, 0x02, 0x04, 0x05, 0x10, 0x11, 0x12, 0x20];

/// EC XRAM addresses used by the analyzed BM5235 profile.
const READ_ADDRESSES: [u16; 21] = [
    0x8150, 0x8151, 0x8152, 0x8153, 0x8154, 0x8370, 0x837C, 0x837D, 0x8394, 0x8395, 0x83A0, 0x83A1,
    0x83A2, 0x83C0, 0x83C1, 0x8410, 0x8411, 0x8412, 0x8413, 0x8460, 0x847C,
];

static PORTS: Mutex<Option<crate::modules::fan_control::RawPortSession>> = Mutex::new(None);
static POISONED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, Default)]
pub struct BatteryStatus {
    pub version: [u8; 4],
    pub supported: bool,
    pub soc: u8,
    pub ac: bool,
    pub battery_present: bool,
    pub charging: bool,
    pub discharging: bool,
    pub mode: u8,
    pub state: u8,
    pub native_substate: u8,
    pub native_high: u8,
    pub native_low: u8,
    pub os_soc: Option<u8>,
    pub os_ac: Option<bool>,
}

impl BatteryStatus {
    pub fn native_enabled(&self) -> bool {
        self.mode == NATIVE_MODE
    }

    pub fn version_text(&self) -> String {
        format!("{:02X}.{:02X}", self.version[0], self.version[1])
    }

    pub fn version_raw(&self) -> String {
        self.version
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn mode_text(&self) -> String {
        if self.mode == NATIVE_MODE {
            let state = if self.state == NATIVE_STATE {
                "已稳定"
            } else {
                "初始化/观察中"
            };
            format!(
                "原生阈值 {}-{}%（EC {}）",
                self.native_low, self.native_high, state
            )
        } else if self.mode == 2 {
            "已暂停充电（固件停止位）".into()
        } else if self.mode == 0 {
            "正常充电策略".into()
        } else {
            format!("未知模式 0x{:02X}", self.mode)
        }
    }
}

/// 网络唤醒开关状态（EC 0x83C1 bit 4）。
#[derive(Clone, Debug, Default)]
pub struct PowerFlagStatus {
    pub version: [u8; 4],
    pub raw: u8,
    pub bit4: bool,
    pub mailbox_command: u8,
    pub writable_version: bool,
}

impl PowerFlagStatus {
    pub fn version_text(&self) -> String {
        format!("{:02X}.{:02X}", self.version[0], self.version[1])
    }

    pub fn raw_hex(&self) -> String {
        format!("{:02X}", self.raw)
    }

    pub fn bit4_value(&self) -> u8 {
        u8::from(self.bit4)
    }
}

#[derive(Clone, Debug)]
struct EcSnapshot {
    version: [u8; 4],
    soc: u8,
    ac: bool,
    battery_present: bool,
    charging: bool,
    discharging: bool,
    mode: u8,
    state: u8,
    mailbox_command: u8,
    mailbox_result: u8,
    requested_current_zero: bool,
    native_substate: u8,
    native_high: u8,
    native_low: u8,
    raw_8394: u8,
    raw_8395: u8,
}

impl EcSnapshot {
    fn normal_policy_active(&self) -> bool {
        self.mode == 0
            && NORMAL_STATES.contains(&self.state)
            && self.raw_8394 == 0
    }

    fn native_state_clean(&self) -> bool {
        self.native_substate == 0 && self.raw_8395 & 7 == 0
    }

    fn detail(&self) -> String {
        format!(
            "mode={:02X}, state={:02X}, 83A0={:02X}, 8394={:02X}, 8395={:02X}",
            self.mode,
            self.state,
            self.native_substate,
            self.raw_8394,
            self.raw_8395
        )
    }
}

#[derive(Clone, Copy, Debug)]
struct OsPower {
    ac: bool,
    soc: Option<u8>,
    battery_present: bool,
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
}

#[cfg(target_os = "windows")]
fn windows_power() -> Result<OsPower, String> {
    let mut status = SystemPowerStatus {
        ac_line_status: 255,
        battery_flag: 255,
        battery_life_percent: 255,
        system_status_flag: 0,
        battery_life_time: u32::MAX,
        battery_full_life_time: u32::MAX,
    };
    let ok = unsafe { GetSystemPowerStatus(&mut status) };
    if ok == 0 {
        return Err("读取系统电源状态失败".into());
    }
    if status.ac_line_status > 1 || status.battery_flag == 255 {
        return Err("系统电源状态未知".into());
    }
    let soc = (status.battery_life_percent <= 100).then_some(status.battery_life_percent);
    Ok(OsPower {
        ac: status.ac_line_status == 1,
        soc,
        battery_present: status.battery_flag & 0x80 == 0,
    })
}

#[cfg(not(target_os = "windows"))]
fn windows_power() -> Result<OsPower, String> {
    Err("电池阈值仅支持 Windows".into())
}

struct Ec<'a> {
    bus: crate::modules::fan_control::RawPortBus<'a>,
    timeout: Duration,
    poisoned: bool,
}

impl<'a> Ec<'a> {
    fn wait(&self, mask: u8, expected: u8) -> Result<(), String> {
        let deadline = Instant::now() + self.timeout;
        loop {
            let status = self.bus.read_port(CMD_PORT)?;
            if status == 0xFF {
                return Err("EC 状态为 0xFF：控制器/传输不可用".into());
            }
            if status & mask == expected {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("EC 端口等待超时，事务状态不确定".into());
            }
            std::thread::sleep(Duration::from_micros(500));
        }
    }

    fn transact(&mut self, command: u8, data: &[u8], output: bool) -> Result<Option<u8>, String> {
        if self.poisoned {
            return Err("前一次 EC 事务失败，本模块已停止后续 EC 访问；请重启程序".into());
        }
        let result = self.transact_inner(command, data, output);
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }

    fn transact_inner(&self, command: u8, data: &[u8], output: bool) -> Result<Option<u8>, String> {
        // Do not consume another client's output or a pending SCI notification.
        let status = self.bus.read_port(CMD_PORT)?;
        if status == 0xFF || status & 0x23 != 0 {
            return Err(format!(
                "EC 忙或存在待处理 SCI（0x{status:02X}）；未发送命令"
            ));
        }
        self.bus.write_port(CMD_PORT, command)?;
        for value in data {
            self.wait(0x02, 0x00)?;
            self.bus.write_port(DATA_PORT, *value)?;
        }
        self.wait(0x02, 0x00)?;
        if output {
            self.wait(0x01, 0x01)?;
            let value = self.bus.read_port(DATA_PORT)?;
            Ok(Some(value))
        } else {
            Ok(None)
        }
    }

    fn read(&mut self, address: u16) -> Result<u8, String> {
        if !READ_ADDRESSES.contains(&address) {
            return Err(format!("EC 地址 0x{address:04X} 不在已验证白名单"));
        }
        let result = self
            .transact(0x92, &[(address >> 8) as u8, address as u8], true)
            .and_then(|value| value.ok_or_else(|| "EC 读事务未返回数据".to_owned()));
        match &result {
            Ok(value) => crate::modules::diag::log_line(
                "ec",
                &format!("read 0x{address:04X} -> 0x{value:02X}"),
            ),
            Err(error) => crate::modules::diag::log_line(
                "ec",
                &format!("read 0x{address:04X} 失败：{error}"),
            ),
        }
        result
    }

    /// Only analyzed mailbox writes are permitted:
    /// native thresholds (0x8153 high / 0x8154 low, 1..=100),
    /// subcommands 0x0D/0x0E/0x0F to 0x8151, and trigger 0x10 to 0x8150.
    fn mailbox_write(&mut self, address: u16, value: u8) -> Result<(), String> {
        let fixed = matches!(
            (address, value),
            (0x8151, 0x0D) | (0x8151, 0x0E) | (0x8151, 0x0F) | (0x8150, 0x10)
        );
        let parameter = matches!(address, 0x8153 | 0x8154) && (1..=100).contains(&value);
        if !fixed && !parameter {
            return Err("邮箱写入不在已分析的白名单内，已拒绝".into());
        }
        crate::modules::diag::log_line(
            "ec",
            &format!("write 0x{address:04X} <- 0x{value:02X}（阈值/恢复邮箱）"),
        );
        self.transact(0x93, &[(address >> 8) as u8, address as u8, value], false)
            .map(|_| ())
    }

    /// 网络唤醒标志专用写入白名单：F0/03 置位、F0/04 清位、0xF0 触发。
    fn mailbox_write_flag(&mut self, address: u16, value: u8) -> Result<(), String> {
        let fixed = matches!(
            (address, value),
            (0x8151, 0x03) | (0x8151, 0x04) | (0x8150, 0xF0)
        );
        if !fixed {
            return Err("网络唤醒标志写入不在已分析的白名单内，已拒绝".into());
        }
        crate::modules::diag::log_line(
            "ec",
            &format!("write 0x{address:04X} <- 0x{value:02X}（网络唤醒邮箱）"),
        );
        self.transact(0x93, &[(address >> 8) as u8, address as u8, value], false)
            .map(|_| ())
    }
}

fn with_ec<T>(
    name: &str,
    operation: impl FnOnce(&mut Ec<'_>) -> Result<T, String>,
) -> Result<T, String> {
    crate::modules::diag::log_line("battery", &format!("{name} 开始"));
    if POISONED.load(Ordering::SeqCst) {
        let message = "EC 电池事务曾失败，模块已锁定；请重启程序后再操作".to_owned();
        crate::modules::diag::log_line("battery", &format!("{name} 拒绝：{message}"));
        return Err(message);
    }
    let mut guard = PORTS
        .lock()
        .map_err(|_| "电池端口锁异常".to_owned())?;
    if guard.is_none() {
        match crate::modules::fan_control::open_raw_port_session() {
            Ok(session) => *guard = Some(session),
            Err(error) => {
                crate::modules::diag::log_line(
                    "battery",
                    &format!("{name} 打开端口会话失败：{error}"),
                );
                return Err(error);
            }
        }
    }
    let ports = guard
        .as_ref()
        .ok_or_else(|| "电池端口会话未初始化".to_owned())?;
    let bus = match ports.lock_bus() {
        Ok(bus) => bus,
        Err(error) => {
            crate::modules::diag::log_line("battery", &format!("{name} 获取 EC 总线失败：{error}"));
            return Err(error);
        }
    };
    let mut ec = Ec {
        bus,
        timeout: Duration::from_millis(250),
        poisoned: false,
    };
    let result = operation(&mut ec);
    if ec.poisoned {
        POISONED.store(true, Ordering::SeqCst);
        crate::modules::diag::log_line("battery", &format!("{name} 事务失败，模块已锁定（poison）"));
    }
    match &result {
        Ok(_) => crate::modules::diag::log_line("battery", &format!("{name} 完成")),
        Err(error) => {
            crate::modules::diag::log_line("battery", &format!("{name} 失败：{error}"));
        }
    }
    result
}

fn snapshot(ec: &mut Ec<'_>) -> Result<EcSnapshot, String> {
    let version = [
        ec.read(0x8410)?,
        ec.read(0x8411)?,
        ec.read(0x8412)?,
        ec.read(0x8413)?,
    ];
    let flags = ec.read(0x8460)?;
    let soc = ec.read(0x847C)?;
    let mode = ec.read(0x83C0)?;
    let state = ec.read(0x8370)?;
    let mailbox_command = ec.read(0x8150)?;
    let mailbox_result = ec.read(0x8152)?;
    let current_a = ec.read(0x837C)?;
    let current_b = ec.read(0x837D)?;
    let native_substate = ec.read(0x83A0)?;
    let native_high = ec.read(0x83A1)?;
    let native_low = ec.read(0x83A2)?;
    let raw_8394 = ec.read(0x8394)?;
    let raw_8395 = ec.read(0x8395)?;
    Ok(EcSnapshot {
        version,
        soc,
        ac: flags & 1 != 0,
        battery_present: flags & 2 != 0,
        charging: flags & 4 != 0,
        discharging: flags & 8 != 0,
        mode,
        state,
        mailbox_command,
        mailbox_result,
        requested_current_zero: current_a == 0 && current_b == 0,
        native_substate,
        native_high,
        native_low,
        raw_8394,
        raw_8395,
    })
}

fn version_supported(version: &[u8; 4]) -> bool {
    matches!(
        (version[0], version[1]),
        (0x00, 0x28) | (0x00, 0x24) | (0x00, 0x23) | (0x00, 0x21) | (0x00, 0x1F)
    )
}

fn thresholds_valid(low: u8, high: u8) -> bool {
    low >= 1 && high <= 100 && low < high
}

fn validate(
    snapshot: &EcSnapshot,
    os: &OsPower,
    require_ac: bool,
    allowed_modes: &[u8],
) -> Result<(), String> {
    if !allowed_modes.contains(&snapshot.mode) {
        return Err(format!(
            "检测到其他/未知电池模式 0x{:02X}，拒绝写入",
            snapshot.mode
        ));
    }
    if snapshot.mailbox_command != 0 {
        return Err("固件邮箱正忙，拒绝写入".into());
    }
    if !snapshot.battery_present || !os.battery_present {
        return Err("电池存在状态未知或不一致，拒绝写入".into());
    }
    let os_soc = os
        .soc
        .ok_or_else(|| "系统电量读数未知，拒绝写入".to_owned())?;
    if snapshot.soc > 100 {
        return Err(format!("EC 电量读数异常（{}%），拒绝写入", snapshot.soc));
    }
    if snapshot.ac != os.ac || (i16::from(snapshot.soc) - i16::from(os_soc)).abs() > 5 {
        return Err(format!(
            "EC 与系统读数不一致（EC {}% / AC {}，系统 {}% / AC {}），拒绝写入",
            snapshot.soc,
            snapshot.ac,
            os_soc,
            os.ac
        ));
    }
    if require_ac && !snapshot.ac {
        return Err("该操作需要接通电源适配器".into());
    }
    Ok(())
}

fn guard_start(
    snapshot: &EcSnapshot,
    os: &OsPower,
    high: u8,
    allow_initial_discharge: bool,
) -> Result<(), String> {
    validate(snapshot, os, true, &[0, 2, NATIVE_MODE])?;
    let os_soc = os
        .soc
        .ok_or_else(|| "系统电量读数未知".to_owned())?;
    if !allow_initial_discharge && (snapshot.soc >= high || os_soc >= high) {
        return Err(format!(
            "默认要求电量低于上限 {high}%（当前 EC {}% / 系统 {os_soc}%），以避免固件执行初始放电；如确需高电量初始化，请勾选「允许高电量初始化放电」后重试。未发送启用命令",
            snapshot.soc
        ));
    }
    Ok(())
}

fn check_mailbox(ec: &mut Ec<'_>, expected_mode: u8) -> Result<(), String> {
    if ec.read(0x8150)? != 0 || ec.read(0x83C0)? != expected_mode {
        return Err("模式/邮箱状态在提交前发生变化，未发送触发命令".into());
    }
    Ok(())
}

fn finish_command(ec: &mut Ec<'_>, expected_mode: u8) -> Result<EcSnapshot, String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    while ec.read(0x8150)? != 0 {
        if Instant::now() >= deadline {
            ec.poisoned = true;
            return Err("原生邮箱命令超时；不会自动重试或清理写入".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if ec.read(0x8152)? != 0x55 || ec.read(0x83C0)? != expected_mode {
        ec.poisoned = true;
        return Err("原生邮箱结果/模式不匹配；请在进一步写入前检查".into());
    }
    snapshot(ec)
}

fn wait_normal(ec: &mut Ec<'_>, require_clean: bool) -> Result<EcSnapshot, String> {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let current = snapshot(ec)?;
        let os = windows_power()?;
        validate(&current, &os, false, &[0, 2, NATIVE_MODE])?;
        if current.normal_policy_active() && (!require_clean || current.native_state_clean()) {
            return Ok(current);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "未能确认{}（{}）；未发送原生阈值启用命令",
                if require_clean {
                    "干净的原生初始化状态"
                } else {
                    "正常充电策略状态"
                },
                current.detail()
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn prepare_native_state(ec: &mut Ec<'_>, current: EcSnapshot) -> Result<EcSnapshot, String> {
    if current.native_state_clean() {
        return Ok(current);
    }
    if !current.normal_policy_active() || !matches!(current.native_substate, 0 | 1 | 2 | 3) {
        return Err(format!(
            "无法识别的残留原生状态（{}）；未发送准备命令",
            current.detail()
        ));
    }
    let os = windows_power()?;
    validate(&current, &os, true, &[0, 2, NATIVE_MODE])?;
    check_mailbox(ec, 0)?;
    ec.mailbox_write(0x8151, 0x0E)?;
    check_mailbox(ec, 0)?;
    ec.mailbox_write(0x8150, 0x10)?;
    finish_command(ec, 2)?;
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let stopped = snapshot(ec)?;
        validate(&stopped, &os, true, &[0, 2, NATIVE_MODE])?;
        if stopped.mode == 2
            && stopped.state == 0x31
            && stopped.raw_8394 == 0x22
            && stopped.requested_current_zero
        {
            break;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "准备停止状态未确认（{}）；未发送恢复或原生启用命令",
                stopped.detail()
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    check_mailbox(ec, 2)?;
    ec.mailbox_write(0x8151, 0x0F)?;
    check_mailbox(ec, 2)?;
    ec.mailbox_write(0x8150, 0x10)?;
    finish_command(ec, 0)?;
    wait_normal(ec, true)
}

fn status_from(snapshot: &EcSnapshot, os: Option<OsPower>) -> BatteryStatus {
    BatteryStatus {
        version: snapshot.version,
        supported: version_supported(&snapshot.version),
        soc: snapshot.soc,
        ac: snapshot.ac,
        battery_present: snapshot.battery_present,
        charging: snapshot.charging,
        discharging: snapshot.discharging,
        mode: snapshot.mode,
        state: snapshot.state,
        native_substate: snapshot.native_substate,
        native_high: snapshot.native_high,
        native_low: snapshot.native_low,
        os_soc: os.and_then(|power| power.soc),
        os_ac: os.map(|power| power.ac),
    }
}

/// Read-only EC status snapshot (0x92 read transactions only, no EC RAM writes).
pub fn read_status() -> Result<BatteryStatus, String> {
    with_ec("read_status", |ec| {
        let snapshot = snapshot(ec)?;
        let os = windows_power().ok();
        Ok(status_from(&snapshot, os))
    })
}

/// 导出已验证白名单地址的只读证据快照（仅 0x92 读事务，无任何写入），
/// 用于核对新 EC 版本行为；失败时同样触发 poison 锁定，不自动重试。
pub fn readonly_snapshot_text() -> Result<String, String> {
    with_ec("readonly_snapshot", |ec| {
        let mut lines = vec![format!(
            "EC 只读证据快照（0x92 事务，白名单 {} 项，无任何写入）",
            READ_ADDRESSES.len()
        )];
        for &address in &READ_ADDRESSES {
            lines.push(format!("0x{address:04X} = 0x{:02X}", ec.read(address)?));
        }
        Ok(lines.join("\n"))
    })
}

fn disable_native_inner(ec: &mut Ec<'_>) -> Result<EcSnapshot, String> {
    let before = snapshot(ec)?;
    let os = windows_power()?;
    validate(&before, &os, false, &[0, 2, NATIVE_MODE])?;
    if before.mode != 0 {
        check_mailbox(ec, before.mode)?;
        ec.mailbox_write(0x8151, 0x0F)?;
        ec.mailbox_write(0x8150, 0x10)?;
        finish_command(ec, 0)?;
    }
    wait_normal(ec, false)
}

/// Restore the default firmware charging policy (explicit user action only).
pub fn disable_native() -> Result<BatteryStatus, String> {
    with_ec("disable_native", |ec| {
        let after = disable_native_inner(ec)?;
        Ok(status_from(&after, windows_power().ok()))
    })
}

/// Enable the firmware-native charge thresholds (explicit user action only).
/// Requires supported EC version and AC power. When `allow_initial_discharge`
/// is false (default), SOC must be strictly below `high` to avoid the firmware's
/// initial discharge phase; enabling it is an explicit opt-in from the UI.
pub fn enable_native(
    low: u8,
    high: u8,
    allow_initial_discharge: bool,
) -> Result<BatteryStatus, String> {
    if !thresholds_valid(low, high) {
        return Err("阈值需满足 0 < 低阈值 < 高阈值 <= 100".into());
    }
    with_ec("enable_native", |ec| {
        let mut snap = snapshot(ec)?;
        if !version_supported(&snap.version) {
            return Err(format!(
                "EC 版本 {:02X}.{:02X}（原始字节 {}）不在已验证列表（00.28/00.24/00.23/00.21/00.1F）；未发送写入",
                snap.version[0],
                snap.version[1],
                snap.version
                    .iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        let os = windows_power()?;
        validate(&snap, &os, true, &[0, 2, NATIVE_MODE])?;
        // Reusing a settled identical native policy keeps its hysteresis state.
        if snap.mode == NATIVE_MODE
            && snap.state == NATIVE_STATE
            && matches!(snap.native_substate, 2 | 3)
            && snap.native_low == low
            && snap.native_high == high
        {
            return Ok(status_from(&snap, Some(os)));
        }
        guard_start(&snap, &os, high, allow_initial_discharge)?;
        if snap.mode != 0 {
            snap = disable_native_inner(ec)?;
            validate(&snap, &os, true, &[0, 2, NATIVE_MODE])?;
        } else {
            snap = wait_normal(ec, false)?;
        }
        guard_start(&snap, &os, high, allow_initial_discharge)?;
        snap = prepare_native_state(ec, snap)?;
        guard_start(&snap, &os, high, allow_initial_discharge)?;

        // Data first, subcommand second, main trigger command last.
        check_mailbox(ec, 0)?;
        ec.mailbox_write(0x8153, high)?;
        check_mailbox(ec, 0)?;
        ec.mailbox_write(0x8154, low)?;
        check_mailbox(ec, 0)?;
        if ec.read(0x8153)? != high || ec.read(0x8154)? != low {
            ec.poisoned = true;
            return Err("原生阈值参数回读不一致；未发送启用触发".into());
        }
        ec.mailbox_write(0x8151, 0x0D)?;
        // Recheck SOC after parameter preparation before allowing initialization.
        let latest = snapshot(ec)?;
        guard_start(&latest, &os, high, allow_initial_discharge)?;
        check_mailbox(ec, 0)?;
        ec.mailbox_write(0x8150, 0x10)?;
        let after = finish_command(ec, NATIVE_MODE)?;
        if after.native_high != high || after.native_low != low {
            ec.poisoned = true;
            return Err("原生阈值未读回预期值；请在进一步操作前重新读取状态".into());
        }
        Ok(status_from(&after, Some(os)))
    })
}

fn flag_version_writable(version: &[u8; 4]) -> bool {
    matches!(
        (version[0], version[1], version[2], version[3]),
        (0x00, 0x1F, 0, 0)
            | (0x00, 0x21, 0, 0)
            | (0x00, 0x23, 0, 0)
            | (0x00, 0x28, 0, 0)
    )
}

fn flag_snapshot(ec: &mut Ec<'_>) -> Result<PowerFlagStatus, String> {
    let version = [
        ec.read(0x8410)?,
        ec.read(0x8411)?,
        ec.read(0x8412)?,
        ec.read(0x8413)?,
    ];
    let raw = ec.read(0x83C1)?;
    let mailbox_command = ec.read(0x8150)?;
    Ok(PowerFlagStatus {
        version,
        raw,
        bit4: raw & 0x10 != 0,
        mailbox_command,
        writable_version: flag_version_writable(&version),
    })
}

/// Read the EC wake-on-LAN flag (0x83C1 bit 4) using only 0x92 read transactions.
pub fn read_power_flag() -> Result<PowerFlagStatus, String> {
    with_ec("read_power_flag", |ec| flag_snapshot(ec))
}

/// Set or clear the EC wake-on-LAN flag through the firmware F0/03 (set) and
/// F0/04 (clear) mailbox commands; F0/03 and F0/04 are verified on EC
/// 00.1F / 00.21 / 00.23 / 00.28. No whole-byte XDATA write is used.
pub fn set_power_flag(enable: bool) -> Result<PowerFlagStatus, String> {
    with_ec("set_power_flag", |ec| {
        let before = flag_snapshot(ec)?;
        if !before.writable_version {
            return Err(format!(
                "EC 版本 {}（原始字节 {}）尚未核对该标志命令，仅允许读取",
                before.version_text(),
                before
                    .version
                    .iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        if before.mailbox_command != 0 {
            return Err("固件邮箱正忙；未提交网络唤醒标志命令".into());
        }
        if before.bit4 == enable {
            // 与参考实现一致：用一次新鲜读取确认，而不是仅信任界面上的旧值。
            let after = flag_snapshot(ec)?;
            if after.bit4 == enable {
                return Ok(after);
            }
        }
        let subcommand = if enable { 0x03 } else { 0x04 };
        ec.mailbox_write_flag(0x8151, subcommand)?;
        if ec.read(0x8150)? != 0 || ec.read(0x8151)? != subcommand {
            return Err("标志邮箱在提交前发生变化；未发送触发命令".into());
        }
        ec.mailbox_write_flag(0x8150, 0xF0)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        while ec.read(0x8150)? != 0 {
            if Instant::now() >= deadline {
                ec.poisoned = true;
                return Err("网络唤醒标志邮箱超时；不会自动重试，请重启程序".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if ec.read(0x8152)? != 0x55 {
            ec.poisoned = true;
            return Err("网络唤醒标志邮箱结果不匹配；再次写入前请先读取状态".into());
        }
        let after = flag_snapshot(ec)?;
        if after.bit4 != enable {
            ec.poisoned = true;
            return Err("网络唤醒标志回读不一致；不会自动重试".into());
        }
        Ok(after)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_whitelist_matches_tested_firmware_only() {
        assert!(version_supported(&[0x00, 0x28, 0, 0]));
        assert!(version_supported(&[0x00, 0x24, 0, 0]));
        assert!(version_supported(&[0x00, 0x23, 0, 0]));
        assert!(version_supported(&[0x00, 0x21, 0, 0]));
        assert!(version_supported(&[0x00, 0x1F, 0, 0]));
        assert!(!version_supported(&[0x00, 0x29, 0, 0]));
        assert!(!version_supported(&[0x01, 0x28, 0, 0]));
    }

    #[test]
    fn threshold_bounds_require_low_strictly_below_high() {
        assert!(thresholds_valid(60, 80));
        assert!(thresholds_valid(1, 100));
        assert!(!thresholds_valid(0, 80));
        assert!(!thresholds_valid(80, 80));
        assert!(!thresholds_valid(85, 80));
        assert!(!thresholds_valid(60, 101));
    }

    #[test]
    fn status_mode_text_reports_native_and_normal_states() {
        let native = BatteryStatus {
            version: [0x00, 0x28, 0, 0],
            supported: true,
            mode: NATIVE_MODE,
            state: NATIVE_STATE,
            native_low: 60,
            native_high: 80,
            ..Default::default()
        };
        assert_eq!(native.mode_text(), "原生阈值 60-80%（EC 已稳定）");
        assert_eq!(native.version_text(), "00.28");
        assert!(native.native_enabled());
        assert_eq!(
            BatteryStatus {
                mode: 0,
                ..Default::default()
            }
            .mode_text(),
            "正常充电策略"
        );
    }

    #[test]
    fn snapshot_policy_helpers_match_ported_rules() {
        let clean = EcSnapshot {
            version: [0, 0x28, 0, 0],
            soc: 70,
            ac: true,
            battery_present: true,
            charging: true,
            discharging: false,
            mode: 0,
            state: 0x02,
            mailbox_command: 0,
            mailbox_result: 0,
            requested_current_zero: false,
            native_substate: 0,
            native_high: 0,
            native_low: 0,
            raw_8394: 0,
            raw_8395: 0,
        };
        assert!(clean.normal_policy_active());
        assert!(clean.native_state_clean());
        let residual = EcSnapshot {
            native_substate: 1,
            ..clean.clone()
        };
        assert!(!residual.native_state_clean());
        assert!(residual.normal_policy_active());
    }

    #[test]
    fn flag_write_whitelist_matches_verified_firmware() {
        assert!(flag_version_writable(&[0x00, 0x1F, 0, 0]));
        assert!(flag_version_writable(&[0x00, 0x21, 0, 0]));
        assert!(flag_version_writable(&[0x00, 0x23, 0, 0]));
        assert!(flag_version_writable(&[0x00, 0x28, 0, 0]));
        assert!(!flag_version_writable(&[0x00, 0x24, 0, 0]));
        assert!(!flag_version_writable(&[0x00, 0x28, 1, 0]));
    }

    #[test]
    fn high_soc_requires_explicit_initial_discharge_opt_in() {
        let snapshot = EcSnapshot {
            version: [0, 0x28, 0, 0],
            soc: 90,
            ac: true,
            battery_present: true,
            charging: true,
            discharging: false,
            mode: 0,
            state: 0x02,
            mailbox_command: 0,
            mailbox_result: 0,
            requested_current_zero: false,
            native_substate: 0,
            native_high: 0,
            native_low: 0,
            raw_8394: 0,
            raw_8395: 0,
        };
        let os = OsPower {
            ac: true,
            soc: Some(90),
            battery_present: true,
        };
        assert!(guard_start(&snapshot, &os, 80, true).is_ok());
        let error = guard_start(&snapshot, &os, 80, false).unwrap_err();
        assert!(error.contains("允许高电量初始化放电"));
        // 低电量时默认分支仍允许。
        let low = EcSnapshot {
            soc: 60,
            ..snapshot.clone()
        };
        let low_os = OsPower {
            soc: Some(60),
            ..os
        };
        assert!(guard_start(&low, &low_os, 80, false).is_ok());
    }
}
