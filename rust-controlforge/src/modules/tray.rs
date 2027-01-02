use std::{path::PathBuf, sync::Mutex};
#[cfg(target_os = "windows")]
use std::{
    ffi::c_void,
    mem::size_of,
    os::windows::ffi::OsStrExt,
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        OnceLock,
    },
    thread,
};

#[cfg(target_os = "windows")]
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
#[cfg(target_os = "windows")]
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
#[cfg(target_os = "windows")]
static TRAY_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "windows")]
static TRAY_STARTED: OnceLock<()> = OnceLock::new();
#[cfg(target_os = "windows")]
static TASKBAR_CREATED_MSG: AtomicIsize = AtomicIsize::new(0);
#[cfg(target_os = "windows")]
static ICON_PATH: OnceLock<PathBuf> = OnceLock::new();

#[cfg(target_os = "windows")]
const WM_APP: u32 = 0x8000;
#[cfg(target_os = "windows")]
const WM_TRAY_ICON: u32 = WM_APP + 101;
#[cfg(target_os = "windows")]
const WM_NULL: u32 = 0x0000;
#[cfg(target_os = "windows")]
const WM_DESTROY: u32 = 0x0002;
#[cfg(target_os = "windows")]
const WM_COMMAND: u32 = 0x0111;
#[cfg(target_os = "windows")]
const WM_LBUTTONUP: usize = 0x0202;
#[cfg(target_os = "windows")]
const WM_LBUTTONDBLCLK: usize = 0x0203;
#[cfg(target_os = "windows")]
const WM_RBUTTONUP: usize = 0x0205;
#[cfg(target_os = "windows")]
const WM_CONTEXTMENU: usize = 0x007B;

#[cfg(target_os = "windows")]
const IDM_SHOW: usize = 1001;
#[cfg(target_os = "windows")]
const IDM_EXIT: usize = 1002;
#[cfg(target_os = "windows")]
const IDM_PERF_BASE: usize = 1100;
#[cfg(target_os = "windows")]
const IDM_PERF_MODE_COUNT: usize = 3;
#[cfg(target_os = "windows")]
const IDM_MAX_FAN: usize = 1200;
#[cfg(target_os = "windows")]
const IDM_EXTREME: usize = 1201;
#[cfg(target_os = "windows")]
const TRAY_UID: u32 = 1;

#[cfg(target_os = "windows")]
const NIM_ADD: u32 = 0x0000_0000;
#[cfg(target_os = "windows")]
const NIM_MODIFY: u32 = 0x0000_0001;
#[cfg(target_os = "windows")]
const NIM_DELETE: u32 = 0x0000_0002;
#[cfg(target_os = "windows")]
const NIF_MESSAGE: u32 = 0x0000_0001;
#[cfg(target_os = "windows")]
const NIF_ICON: u32 = 0x0000_0002;
#[cfg(target_os = "windows")]
const NIF_TIP: u32 = 0x0000_0004;

#[cfg(target_os = "windows")]
const IMAGE_ICON: u32 = 1;
#[cfg(target_os = "windows")]
const LR_LOADFROMFILE: u32 = 0x0000_0010;
#[cfg(target_os = "windows")]
const IDI_APPLICATION: *const u16 = 32512 as *const u16;
#[cfg(target_os = "windows")]
const HWND_MESSAGE: isize = -3;
#[cfg(target_os = "windows")]
const SW_HIDE: i32 = 0;
#[cfg(target_os = "windows")]
const SW_SHOW: i32 = 5;
#[cfg(target_os = "windows")]
const SW_RESTORE: i32 = 9;
#[cfg(target_os = "windows")]
const MF_STRING: u32 = 0x0000_0000;
#[cfg(target_os = "windows")]
const MF_GRAYED: u32 = 0x0000_0001;
#[cfg(target_os = "windows")]
const MF_DISABLED: u32 = 0x0000_0002;
#[cfg(target_os = "windows")]
const MF_CHECKED: u32 = 0x0000_0008;
#[cfg(target_os = "windows")]
const MF_POPUP: u32 = 0x0000_0010;
#[cfg(target_os = "windows")]
const MF_SEPARATOR: u32 = 0x0000_0800;
#[cfg(target_os = "windows")]
const TPM_RIGHTBUTTON: u32 = 0x0002;
#[cfg(target_os = "windows")]
const TPM_NONOTIFY: u32 = 0x0080;
#[cfg(target_os = "windows")]
const TPM_RETURNCMD: u32 = 0x0100;

#[cfg(target_os = "windows")]
#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    hwnd: isize,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: isize,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_timeout_or_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: [u8; 16],
    h_balloon_icon: isize,
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: isize,
    h_icon: isize,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: isize,
}

#[cfg(target_os = "windows")]
use super::keyboard_hook::win_ffi::{
    DispatchMessageW, GetMessageW, GetModuleHandleW, Message, Point, TranslateMessage,
};

#[cfg(target_os = "windows")]
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *mut c_void,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn PostQuitMessage(code: i32);
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn LoadImageW(hinst: isize, name: *const u16, kind: u32, cx: i32, cy: i32, load: u32) -> isize;
    fn LoadIconW(hinst: isize, name: *const u16) -> isize;
    fn DestroyIcon(hicon: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn CreatePopupMenu() -> isize;
    fn AppendMenuW(menu: isize, flags: u32, id: usize, item: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: isize,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: isize,
        rect: *const c_void,
    ) -> i32;
    fn DestroyMenu(menu: isize) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *mut NotifyIconDataW) -> i32;
}

/// 托盘显示的只读遥测快照，由主程序在遥测更新时写入。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TraySnapshot {
    pub online: bool,
    pub extreme: bool,
    pub performance_mode: Option<u8>,
    pub cpu_temp_c: Option<f64>,
    pub cpu_power_w: Option<f64>,
    pub gpu_temp_c: Option<f64>,
    pub gpu_power_w: Option<f64>,
    pub fan_rpm: Option<f64>,
    pub max_fan_enabled: Option<bool>,
}

static SNAPSHOT: Mutex<Option<TraySnapshot>> = Mutex::new(None);
static LAST_TIP: Mutex<String> = Mutex::new(String::new());
/// 最近一次由固件确认的 OEM 性能模式（0 平衡 / 1 高性能 / 2 静音，255 表示尚无）。
/// 仅作单次采样失败时的提示兜底，不记录"已请求但未确认"的模式，避免误报。
static LAST_CONFIRMED_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);
static OPT_PERFORMANCE_MODE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);
static OPT_MAX_FAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static OPT_EXTREME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static SHOW_ICON_DATA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// 托盘请求切换极致性能模式的通道：-1 无请求，0 关闭，1 开启。
/// 实际切换由主程序低频轮询（700ms）后在界面线程执行，避免跨线程操作 GPUI 状态。
static PENDING_EXTREME: std::sync::atomic::AtomicI8 = std::sync::atomic::AtomicI8::new(-1);
/// 托盘恢复主窗口（左键/双击/显示主窗口）的通知，主程序轮询后按需关闭极致性能模式。
static PENDING_WINDOW_RESTORE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn request_window_restore() {
    PENDING_WINDOW_RESTORE.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn take_window_restore_request() -> bool {
    PENDING_WINDOW_RESTORE.swap(false, std::sync::atomic::Ordering::SeqCst)
}

pub fn request_extreme_toggle(target: bool) {
    PENDING_EXTREME.store(i8::from(target), std::sync::atomic::Ordering::SeqCst);
}

pub fn take_extreme_toggle_request() -> Option<bool> {
    match PENDING_EXTREME.swap(-1, std::sync::atomic::Ordering::SeqCst) {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// 配置托盘右键菜单中启用的可选条目（performance_mode / max_fan / extreme_mode）。
/// 旧配置里的 `autostart` 视作 `extreme_mode` 的兼容别名。
pub fn set_menu_options(items: &[String]) {
    let has = |key: &str| items.iter().any(|item| item.eq_ignore_ascii_case(key));
    OPT_PERFORMANCE_MODE.store(has("performance_mode"), std::sync::atomic::Ordering::Relaxed);
    OPT_MAX_FAN.store(has("max_fan"), std::sync::atomic::Ordering::Relaxed);
    OPT_EXTREME.store(
        has("extreme_mode") || has("autostart"),
        std::sync::atomic::Ordering::Relaxed,
    );
}

pub fn icon_data_enabled() -> bool {
    SHOW_ICON_DATA.load(std::sync::atomic::Ordering::Relaxed)
}

/// 开关托盘图标悬浮提示与右键菜单的数据显示。
/// 关闭时仅保留菜单勾选所需状态位，并立即把托盘提示恢复为静态文本；
/// 重新开启时清空提示缓存，下次快照即可刷新动态数据。
pub fn set_icon_data_enabled(enabled: bool) {
    SHOW_ICON_DATA.store(enabled, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut last) = LAST_TIP.lock() {
        last.clear();
    }
    refresh_tooltip();
}

/// 关闭数据显示时，只保留右键菜单勾选状态，不缓存任何遥测数值。
fn effective_snapshot(snapshot: TraySnapshot, show_data: bool) -> TraySnapshot {
    if show_data {
        snapshot
    } else {
        TraySnapshot {
            extreme: snapshot.extreme,
            performance_mode: snapshot.performance_mode,
            max_fan_enabled: snapshot.max_fan_enabled,
            ..Default::default()
        }
    }
}

/// 主程序写入最新遥测快照；只有内容变化时才刷新托盘提示。
pub fn update_snapshot(snapshot: TraySnapshot) {
    if let Some(mode @ 0..=2) = snapshot.performance_mode {
        LAST_CONFIRMED_MODE.store(mode, Ordering::Relaxed);
    }
    let snapshot = effective_snapshot(snapshot, icon_data_enabled());
    let changed = {
        let Ok(mut current) = SNAPSHOT.lock() else {
            return;
        };
        if *current == Some(snapshot) {
            false
        } else {
            *current = Some(snapshot);
            true
        }
    };
    if changed {
        refresh_tooltip();
    }
}

fn format_temp(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.0}°C"))
        .unwrap_or_else(|| "--".into())
}

fn format_power_short(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.0}W"))
        .unwrap_or_else(|| "--".into())
}

fn format_power(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.1} W"))
        .unwrap_or_else(|| "—".into())
}

fn format_fan(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.0} RPM"))
        .unwrap_or_else(|| "—".into())
}

fn last_confirmed_mode() -> Option<u8> {
    match LAST_CONFIRMED_MODE.load(Ordering::Relaxed) {
        mode @ 0..=2 => Some(mode),
        _ => None,
    }
}

/// 托盘提示中的模式名始终与界面三档（平衡 / 高性能 / 静音）一致：
/// 极致性能模式只作为后缀补充，不掩盖当前真实档位。
fn mode_label(snapshot: &TraySnapshot, fallback: Option<u8>) -> String {
    let base = match snapshot.performance_mode.filter(|mode| *mode <= 2).or(fallback) {
        Some(0) => "平衡模式",
        Some(1) => "高性能模式",
        Some(2) => "静音模式",
        _ if snapshot.extreme => return "极速模式".to_owned(),
        _ => "标准模式",
    };
    if snapshot.extreme {
        format!("{base} · 极速")
    } else {
        base.to_owned()
    }
}

fn tooltip_text_with(snapshot: &TraySnapshot, fallback: Option<u8>) -> String {
    let label = mode_label(snapshot, fallback);
    if !snapshot.online && snapshot.extreme {
        return format!("JiaoLong Control-Forge - {label}");
    }
    format!(
        "JiaoLong Control-Forge - {} CPU {} {} GPU {} {} 风扇 {}",
        label,
        format_temp(snapshot.cpu_temp_c),
        format_power_short(snapshot.cpu_power_w),
        format_temp(snapshot.gpu_temp_c),
        format_power_short(snapshot.gpu_power_w),
        format_fan(snapshot.fan_rpm),
    )
}

fn tooltip_text(snapshot: &TraySnapshot) -> String {
    tooltip_text_with(snapshot, None)
}

fn current_tooltip_with(snapshot: Option<TraySnapshot>, show_data: bool) -> String {
    if !show_data {
        return "JiaoLong Control-Forge".into();
    }
    match snapshot {
        Some(snapshot) if snapshot.online || snapshot.extreme => {
            tooltip_text_with(&snapshot, last_confirmed_mode())
        }
        _ => "JiaoLong Control-Forge".into(),
    }
}

fn current_tooltip() -> String {
    let snapshot = SNAPSHOT.lock().ok().and_then(|snapshot| *snapshot);
    current_tooltip_with(snapshot, icon_data_enabled())
}

fn menu_info_lines_with(snapshot: &TraySnapshot, show_data: bool) -> Vec<String> {
    if !show_data {
        return Vec::new();
    }
    vec![
        format!("CPU温度: {}", format_temp(snapshot.cpu_temp_c)),
        format!("GPU温度: {}", format_temp(snapshot.gpu_temp_c)),
        format!("CPU功耗: {}", format_power(snapshot.cpu_power_w)),
        format!("GPU功耗: {}", format_power(snapshot.gpu_power_w)),
        format!("风扇转速: {}", format_fan(snapshot.fan_rpm)),
    ]
}

fn menu_info_lines(snapshot: &TraySnapshot) -> Vec<String> {
    menu_info_lines_with(snapshot, icon_data_enabled())
}

#[cfg(target_os = "windows")]
fn refresh_tooltip() {
    let hwnd = TRAY_HWND.load(Ordering::SeqCst);
    if hwnd == 0 {
        return;
    }
    let tip = current_tooltip();
    let Ok(mut last) = LAST_TIP.lock() else {
        return;
    };
    if *last == tip {
        return;
    }
    *last = tip.clone();
    drop(last);
    let mut nid = make_notify_data(hwnd, 0);
    nid.u_flags = NIF_TIP;
    nid.sz_tip = encode_wide_fixed(&tip);
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &mut nid);
    }
}

#[cfg(not(target_os = "windows"))]
fn refresh_tooltip() {}

fn encode_wide_fixed<const N: usize>(text: &str) -> [u16; N] {
    let mut out = [0u16; N];
    if N == 0 {
        return out;
    }
    for (slot, unit) in out[..N - 1].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
    out
}

#[cfg(target_os = "windows")]
fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Start the Windows system tray icon bound to the main window handle.
pub fn start(main_hwnd: isize, icon_path: PathBuf) {
    #[cfg(target_os = "windows")]
    {
        MAIN_HWND.store(main_hwnd, Ordering::SeqCst);
        let _ = ICON_PATH.set(icon_path);
        TRAY_STARTED.get_or_init(|| {
            let _ = thread::Builder::new()
                .name("jiaolong-tray".into())
                .spawn(run_tray_loop);
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (main_hwnd, icon_path);
    }
}

/// Hide the main window to the system tray. Returns false if tray is unavailable.
pub fn hide_main_window() -> bool {
    #[cfg(target_os = "windows")]
    {
        let hwnd = MAIN_HWND.load(Ordering::SeqCst);
        if hwnd != 0 && TRAY_ACTIVE.load(Ordering::SeqCst) {
            if crate::app::window_motion::request_fade_out_then_hide(hwnd) {
                return true;
            }
            unsafe {
                ShowWindowAsync(hwnd, SW_HIDE);
            }
            return true;
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Restore and focus the main window from the system tray.
pub fn restore_main_window() {
    request_window_restore();
    #[cfg(target_os = "windows")]
    {
        let hwnd = MAIN_HWND.load(Ordering::SeqCst);
        if hwnd == 0 {
            return;
        }
        unsafe {
            ShowWindowAsync(hwnd, SW_SHOW);
            if IsIconic(hwnd) != 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
        crate::app::window_motion::request_fade_in(hwnd);
    }
}

/// Remove the tray icon cleanly (safe to call multiple times on shutdown).
pub fn remove_icon() {
    #[cfg(target_os = "windows")]
    {
        let tray_hwnd = TRAY_HWND.swap(0, Ordering::SeqCst);
        TRAY_ACTIVE.store(false, Ordering::SeqCst);
        if tray_hwnd != 0 {
            unsafe {
                let mut nid = make_notify_data(tray_hwnd, 0);
                Shell_NotifyIconW(NIM_DELETE, &mut nid);
                PostMessageW(tray_hwnd, WM_DESTROY, 0, 0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn make_notify_data(hwnd: isize, h_icon: isize) -> NotifyIconDataW {
    NotifyIconDataW {
        cb_size: size_of::<NotifyIconDataW>() as u32,
        hwnd,
        u_id: TRAY_UID,
        u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        u_callback_message: WM_TRAY_ICON,
        h_icon,
        sz_tip: encode_wide_fixed(&current_tooltip()),
        dw_state: 0,
        dw_state_mask: 0,
        sz_info: [0u16; 256],
        u_timeout_or_version: 0,
        sz_info_title: [0u16; 64],
        dw_info_flags: 0,
        guid_item: [0u8; 16],
        h_balloon_icon: 0,
    }
}

#[cfg(target_os = "windows")]
fn load_tray_icon() -> (isize, bool) {
    unsafe {
        if let Some(path) = ICON_PATH.get() {
            if path.is_file() {
                let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
                let icon = LoadImageW(0, wide.as_ptr(), IMAGE_ICON, 32, 32, LR_LOADFROMFILE);
                if icon != 0 {
                    return (icon, true);
                }
            }
        }
        (LoadIconW(0, IDI_APPLICATION), false)
    }
}

#[cfg(target_os = "windows")]
fn add_tray_icon(tray_hwnd: isize) -> (isize, bool) {
    let (h_icon, owned) = load_tray_icon();
    unsafe {
        let mut nid = make_notify_data(tray_hwnd, h_icon);
        let ok = Shell_NotifyIconW(NIM_ADD, &mut nid) != 0;
        TRAY_ACTIVE.store(ok, Ordering::SeqCst);
        if ok {
            let tip = current_tooltip();
            if let Ok(mut last) = LAST_TIP.lock() {
                *last = tip;
            }
        }
    }
    (h_icon, owned)
}

#[cfg(target_os = "windows")]
fn exit_application() {
    remove_icon();
    let _ = crate::modules::fan_control::stop();
    let _ = crate::modules::keyboard_gradient::stop();
    crate::modules::keyboard_hook::stop();
    std::process::exit(0);
}

#[cfg(target_os = "windows")]
fn show_context_menu(tray_hwnd: isize) {
    let snapshot = SNAPSHOT
        .lock()
        .ok()
        .and_then(|value| *value)
        .unwrap_or_default();
    unsafe {
        let menu = CreatePopupMenu();
        if menu == 0 {
            return;
        }
        let show_label = wide_null("显示主窗口");
        AppendMenuW(menu, MF_STRING, IDM_SHOW, show_label.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());

        let info_lines = menu_info_lines(&snapshot);
        if !info_lines.is_empty() {
            for line in info_lines {
                let label = wide_null(&line);
                AppendMenuW(
                    menu,
                    MF_STRING | MF_DISABLED | MF_GRAYED,
                    0,
                    label.as_ptr(),
                );
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        }

        if OPT_PERFORMANCE_MODE.load(Ordering::Relaxed) {
            let submenu = CreatePopupMenu();
            if submenu != 0 {
                // 按 静音 → 平衡 → 高性能 排列；命令 ID 仍映射到 OEM 模式值（0 平衡 / 1 高性能 / 2 静音）。
                for (label, mode) in [("静音", 2usize), ("平衡", 0usize), ("高性能", 1usize)] {
                    let checked = if snapshot.performance_mode == Some(mode as u8) {
                        MF_CHECKED
                    } else {
                        0
                    };
                    let wide = wide_null(label);
                    AppendMenuW(
                        submenu,
                        MF_STRING | checked,
                        IDM_PERF_BASE + mode,
                        wide.as_ptr(),
                    );
                }
                let perf_label = wide_null("性能模式");
                AppendMenuW(menu, MF_POPUP, submenu as usize, perf_label.as_ptr());
            }
        }
        if OPT_MAX_FAN.load(Ordering::Relaxed) {
            let checked = if snapshot.max_fan_enabled == Some(true) {
                MF_CHECKED
            } else {
                0
            };
            let label = wide_null("最大风扇转速");
            AppendMenuW(menu, MF_STRING | checked, IDM_MAX_FAN, label.as_ptr());
        }
        if OPT_EXTREME.load(Ordering::Relaxed) {
            let checked = if snapshot.extreme { MF_CHECKED } else { 0 };
            let label = wide_null("极致性能模式");
            AppendMenuW(menu, MF_STRING | checked, IDM_EXTREME, label.as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        let exit_label = wide_null("退出");
        AppendMenuW(menu, MF_STRING, IDM_EXIT, exit_label.as_ptr());

        let mut pt = Point { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(tray_hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            tray_hwnd,
            std::ptr::null(),
        ) as usize;
        PostMessageW(tray_hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);

        handle_menu_command(cmd, &snapshot);
    }
}

#[cfg(target_os = "windows")]
fn handle_menu_command(cmd: usize, snapshot: &TraySnapshot) {
    match cmd {
        IDM_SHOW => restore_main_window(),
        IDM_EXIT => exit_application(),
        id if (IDM_PERF_BASE..IDM_PERF_BASE + IDM_PERF_MODE_COUNT).contains(&id) => {
            let mode = (id - IDM_PERF_BASE) as u8;
            let _ = thread::Builder::new()
                .name("jiaolong-tray-mode".into())
                .spawn(move || {
                    let _ = crate::modules::oem::set_performance_mode(mode);
                });
        }
        IDM_MAX_FAN => {
            let next = snapshot.max_fan_enabled != Some(true);
            let _ = thread::Builder::new()
                .name("jiaolong-tray-fan".into())
                .spawn(move || {
                    // Match the in-app max-fan action: release manual fan control first.
                    let _ = crate::modules::fan_control::stop()
                        .and_then(|()| crate::modules::oem::set_max_fan(next));
                });
        }
        IDM_EXTREME => {
            // 交给界面线程切换：需要保存配置并启停遥测、OSD、媒体监听等任务。
            request_extreme_toggle(!snapshot.extreme);
        }
        _ => {}
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn tray_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let taskbar_created = TASKBAR_CREATED_MSG.load(Ordering::Relaxed) as u32;
    if taskbar_created != 0 && msg == taskbar_created {
        let _ = add_tray_icon(hwnd);
        return 0;
    }
    match msg {
        WM_TRAY_ICON => match lparam as usize & 0xFFFF {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                restore_main_window();
                0
            }
            WM_RBUTTONUP | WM_CONTEXTMENU => {
                show_context_menu(hwnd);
                0
            }
            _ => 0,
        },
        WM_COMMAND => match wparam & 0xFFFF {
            IDM_SHOW => {
                restore_main_window();
                0
            }
            IDM_EXIT => {
                exit_application();
                0
            }
            _ => 0,
        },
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(target_os = "windows")]
fn run_tray_loop() {
    unsafe {
        let h_instance = GetModuleHandleW(std::ptr::null()) as isize;
        let class_name = wide_null("JiaoLongControlForgeTrayWindow");
        let wc = WndClassExW {
            cb_size: size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(tray_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance,
            h_icon: 0,
            h_cursor: 0,
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: 0,
        };
        if RegisterClassExW(&wc) == 0 {
            return;
        }
        let window_name = wide_null("JiaoLong Tray");
        let tray_hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            0,
            h_instance,
            std::ptr::null_mut(),
        );
        if tray_hwnd == 0 {
            return;
        }
        let taskbar_msg = wide_null("TaskbarCreated");
        TASKBAR_CREATED_MSG.store(
            RegisterWindowMessageW(taskbar_msg.as_ptr()) as isize,
            Ordering::Relaxed,
        );
        TRAY_HWND.store(tray_hwnd, Ordering::SeqCst);
        let (h_icon, owned_icon) = add_tray_icon(tray_hwnd);

        let mut msg = Message {
            window: std::ptr::null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            point: Point { x: 0, y: 0 },
            private: 0,
        };
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let mut nid = make_notify_data(tray_hwnd, 0);
        Shell_NotifyIconW(NIM_DELETE, &mut nid);
        TRAY_ACTIVE.store(false, Ordering::SeqCst);
        if owned_icon && h_icon != 0 {
            DestroyIcon(h_icon);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_wide_fixed_null_terminates_and_truncates() {
        let ascii = encode_wide_fixed::<8>("Forge");
        let decoded = String::from_utf16_lossy(&ascii[..5]);
        assert_eq!(decoded, "Forge");
        assert_eq!(ascii[5], 0);
        assert_eq!(ascii[7], 0);

        let truncated = encode_wide_fixed::<4>("ABCDEFGH");
        assert_eq!(String::from_utf16_lossy(&truncated[..3]), "ABC");
        assert_eq!(truncated[3], 0);

        let cjk = encode_wide_fixed::<16>("显示主界面");
        assert_eq!(String::from_utf16_lossy(&cjk[..5]), "显示主界面");
        assert_eq!(cjk[5], 0);
    }

    #[cfg(all(target_os = "windows", target_pointer_width = "64"))]
    #[test]
    fn notify_icon_data_matches_win64_abi_size() {
        assert_eq!(size_of::<NotifyIconDataW>(), 976);
    }

    #[test]
    fn tooltip_summarizes_latest_snapshot() {
        let snapshot = TraySnapshot {
            online: true,
            performance_mode: Some(0),
            cpu_temp_c: Some(57.4),
            cpu_power_w: Some(26.2),
            gpu_temp_c: Some(36.0),
            gpu_power_w: Some(19.4),
            fan_rpm: Some(1300.0),
            max_fan_enabled: Some(false),
            ..Default::default()
        };
        assert_eq!(
            tooltip_text(&snapshot),
            "JiaoLong Control-Forge - 平衡模式 CPU 57°C 26W GPU 36°C 19W 风扇 1300 RPM"
        );
        assert_eq!(
            tooltip_text(&TraySnapshot {
                extreme: true,
                ..Default::default()
            }),
            "JiaoLong Control-Forge - 极速模式"
        );
        assert_eq!(
            tooltip_text(&TraySnapshot::default()),
            "JiaoLong Control-Forge - 标准模式 CPU -- -- GPU -- -- 风扇 —"
        );
    }

    #[test]
    fn tooltip_mode_matches_three_modes_even_in_extreme() {
        let extreme = TraySnapshot {
            extreme: true,
            performance_mode: Some(1),
            ..Default::default()
        };
        assert_eq!(
            tooltip_text(&extreme),
            "JiaoLong Control-Forge - 高性能模式 · 极速"
        );
        assert_eq!(
            tooltip_text(&TraySnapshot {
                extreme: true,
                performance_mode: Some(2),
                ..Default::default()
            }),
            "JiaoLong Control-Forge - 静音模式 · 极速"
        );
        assert_eq!(
            tooltip_text_with(
                &TraySnapshot {
                    online: true,
                    performance_mode: None,
                    ..Default::default()
                },
                Some(0),
            ),
            "JiaoLong Control-Forge - 平衡模式 CPU -- -- GPU -- -- 风扇 —"
        );
        assert_eq!(
            tooltip_text(&TraySnapshot {
                extreme: true,
                ..Default::default()
            }),
            "JiaoLong Control-Forge - 极速模式"
        );
    }

    #[test]
    fn menu_info_lines_report_values_without_connection_status() {
        let offline = menu_info_lines(&TraySnapshot::default());
        assert_eq!(offline[0], "CPU温度: --");
        assert_eq!(offline.len(), 5);

        let online = menu_info_lines(&TraySnapshot {
            online: true,
            cpu_temp_c: Some(57.0),
            gpu_temp_c: Some(36.0),
            cpu_power_w: Some(26.1),
            gpu_power_w: Some(19.4),
            fan_rpm: Some(1300.0),
            ..Default::default()
        });
        assert_eq!(
            online,
            vec![
                "CPU温度: 57°C",
                "GPU温度: 36°C",
                "CPU功耗: 26.1 W",
                "GPU功耗: 19.4 W",
                "风扇转速: 1300 RPM",
            ]
        );
    }

    #[test]
    fn disabling_icon_data_keeps_menu_state_and_suppresses_values() {
        let full = TraySnapshot {
            online: true,
            extreme: true,
            performance_mode: Some(1),
            max_fan_enabled: Some(true),
            cpu_temp_c: Some(70.0),
            cpu_power_w: Some(40.0),
            gpu_temp_c: Some(55.0),
            gpu_power_w: Some(25.0),
            fan_rpm: Some(3200.0),
        };
        let minimal = effective_snapshot(full, false);
        assert!(minimal.extreme);
        assert_eq!(minimal.performance_mode, Some(1));
        assert_eq!(minimal.max_fan_enabled, Some(true));
        assert_eq!(minimal.cpu_temp_c, None);
        assert_eq!(minimal.fan_rpm, None);

        assert_eq!(
            current_tooltip_with(Some(full), false),
            "JiaoLong Control-Forge"
        );
        assert!(menu_info_lines_with(&full, false).is_empty());
        assert_eq!(menu_info_lines_with(&full, true).len(), 5);
    }

    #[test]
    fn menu_options_follow_config_list() {
        set_menu_options(&["max_fan".to_owned()]);
        assert!(!OPT_PERFORMANCE_MODE.load(Ordering::Relaxed));
        assert!(OPT_MAX_FAN.load(Ordering::Relaxed));
        assert!(!OPT_EXTREME.load(Ordering::Relaxed));

        set_menu_options(&[
            "performance_mode".to_owned(),
            "max_fan".to_owned(),
            "extreme_mode".to_owned(),
        ]);
        assert!(OPT_PERFORMANCE_MODE.load(Ordering::Relaxed));
        assert!(OPT_MAX_FAN.load(Ordering::Relaxed));
        assert!(OPT_EXTREME.load(Ordering::Relaxed));

        // 旧配置中的 autostart 兼容映射到极致性能模式开关。
        set_menu_options(&["autostart".to_owned()]);
        assert!(OPT_EXTREME.load(Ordering::Relaxed));

        request_extreme_toggle(true);
        assert_eq!(take_extreme_toggle_request(), Some(true));
        assert_eq!(take_extreme_toggle_request(), None);

        assert!(!take_window_restore_request());
        request_window_restore();
        assert!(take_window_restore_request());
        assert!(!take_window_restore_request());
    }
}
