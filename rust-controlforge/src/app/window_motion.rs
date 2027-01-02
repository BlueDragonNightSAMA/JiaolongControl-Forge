//! 窗口过渡动画：显示 / 隐藏 / 托盘恢复时的淡入淡出。
//!
//! 思路与 Argus 一致（仅在过渡期间临时给主窗口加 WS_EX_LAYERED 与
//! DWMWA_TRANSITIONS_FORCEDISABLED，静止时完全交还给 GPUI 与 DWM 材质），
//! 但为本项目独立实现，未复制 AGPL 代码；任何 Win32 调用失败都直接回退为
//! 无动画显示，不影响窗口功能。

use super::motion;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
mod win32 {
    pub(super) const GWL_EXSTYLE: i32 = -20;
    pub(super) const WS_EX_LAYERED: isize = 0x0008_0000;
    pub(super) const LWA_ALPHA: u32 = 0x0000_0002;
    pub(super) const SWP_FRAME_FLAGS: u32 = 0x0037; // NOSIZE|NOMOVE|NOZORDER|NOACTIVATE|FRAMECHANGED
    pub(super) const SW_HIDE: i32 = 0;
    pub(super) const WM_SHOWWINDOW: u32 = 0x0018;
    pub(super) const WM_SETTINGCHANGE: u32 = 0x001A;
    pub(super) const WM_TIMER: u32 = 0x0113;
    pub(super) const WM_NCDESTROY: u32 = 0x0082;
    pub(super) const WM_APP: u32 = 0x8000;
    pub(super) const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 36;
    pub(super) const SUBCLASS_ID: usize = 0x4D4F;
    pub(super) const TIMER_ID: usize = 0x4D4F;
    pub(super) const MSG_FADE_IN: u32 = WM_APP + 0x20;
    pub(super) const MSG_FADE_OUT_HIDE: u32 = WM_APP + 0x21;

    #[link(name = "comctl32")]
    extern "system" {
        pub(super) fn SetWindowSubclass(
            hwnd: isize,
            callback: usize,
            id: usize,
            ref_data: usize,
        ) -> i32;
        pub(super) fn RemoveWindowSubclass(hwnd: isize, callback: usize, id: usize) -> i32;
        pub(super) fn DefSubclassProc(
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> isize;
    }

    #[link(name = "user32")]
    extern "system" {
        pub(super) fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        pub(super) fn SetWindowLongPtrW(hwnd: isize, index: i32, new: isize) -> isize;
        pub(super) fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        pub(super) fn SetLayeredWindowAttributes(
            hwnd: isize,
            key: u32,
            alpha: u8,
            flags: u32,
        ) -> i32;
        pub(super) fn SetTimer(hwnd: isize, id: usize, elapsed: u32, callback: usize) -> usize;
        pub(super) fn KillTimer(hwnd: isize, id: usize) -> i32;
        pub(super) fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        pub(super) fn IsWindowVisible(hwnd: isize) -> i32;
        pub(super) fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        pub(super) fn DwmSetWindowAttribute(
            hwnd: isize,
            attribute: u32,
            value: *const core::ffi::c_void,
            size: u32,
        ) -> i32;
    }
}

/// 窗口过渡动画总开关（已与 Windows 动画效果设置合并后的有效值）。
static ENABLED: AtomicBool = AtomicBool::new(true);
/// 入口淡入开关（托盘 / 快捷键 / 启动恢复）。
static ENTRY_FADE: AtomicBool = AtomicBool::new(true);
/// 主窗口子类是否已安装。
static INSTALLED: AtomicBool = AtomicBool::new(false);
/// 收到系统深浅色切换广播（WM_SETTINGCHANGE "ImmersiveColorSet"）。
/// 由 app.rs 的轻量监听循环取走，用于材质与配色即时跟随系统主题。
static THEME_CHANGED: AtomicBool = AtomicBool::new(false);

pub(super) fn configure(transition: bool, entry_fade: bool) {
    ENABLED.store(transition, Ordering::Relaxed);
    ENTRY_FADE.store(entry_fade, Ordering::Relaxed);
}

pub(super) fn transitions_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed) && motion::windows_animations_enabled()
}

pub(super) fn entry_fade_enabled() -> bool {
    transitions_enabled() && ENTRY_FADE.load(Ordering::Relaxed)
}

/// 只读查看「系统深浅色已切换」标志，用于后台循环避免无意义的 UI 线程派发。
pub(super) fn theme_changed() -> bool {
    THEME_CHANGED.load(Ordering::Relaxed)
}

/// 取走并清零「系统深浅色已切换」标志（仅在确实收到广播时为 true）。
pub(super) fn take_theme_changed() -> bool {
    THEME_CHANGED.swap(false, Ordering::Relaxed)
}

/// 纯逻辑：判断 WM_SETTINGCHANGE 的 lParam 是否指向 "ImmersiveColorSet"。
/// lParam 是以 NUL 结尾的 UTF-16 宽字符串指针，可能为空；最多读取 64 个字符。
fn is_immersive_color_set(lparam: isize) -> bool {
    if lparam == 0 {
        return false;
    }
    let ptr = lparam as *const u16;
    const MAX: usize = 64;
    let mut chars = [0u16; MAX];
    for (index, slot) in chars.iter_mut().enumerate() {
        // SAFETY: Windows 保证 lParam 指向合法的 NUL 结尾宽字符串；
        // 上限 64 字符足够容纳已知的 setting 名称并防止越界。
        let value = unsafe { ptr.add(index).read_volatile() };
        *slot = value;
        if value == 0 {
            break;
        }
    }
    let name: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
    chars.starts_with(&name)
}

#[cfg(target_os = "windows")]
struct Fade {
    from: u8,
    to: u8,
    started: Instant,
    duration: Duration,
    hide_after: bool,
}

#[cfg(target_os = "windows")]
struct State {
    fade: Option<Fade>,
    alpha: u8,
    layered: bool,
}

#[cfg(target_os = "windows")]
impl State {
    fn new() -> Self {
        Self {
            fade: None,
            alpha: 255,
            layered: false,
        }
    }
}

/// 在主窗口上安装子类；重复调用安全。
#[cfg(target_os = "windows")]
pub(super) fn install(hwnd: isize) {
    use win32::*;
    if hwnd == 0 || INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let state = Box::into_raw(Box::new(State::new())) as usize;
    let ok = unsafe {
        SetWindowSubclass(hwnd, subclass_proc as usize, SUBCLASS_ID, state) != 0
    };
    if !ok {
        unsafe {
            drop(Box::from_raw(state as *mut State));
        }
        INSTALLED.store(false, Ordering::SeqCst);
        return;
    }
    if entry_fade_enabled() && unsafe { IsWindowVisible(hwnd) } != 0 {
        unsafe {
            PostMessageW(hwnd, MSG_FADE_IN, 0, 0);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub(super) fn install(_hwnd: isize) {}

/// 入口（托盘 / 快捷键 / 启动恢复）请求淡入；关闭时无操作，窗口由调用方直接显示。
pub(crate) fn request_fade_in(hwnd: isize) {
    #[cfg(target_os = "windows")]
    if entry_fade_enabled() && hwnd != 0 {
        unsafe {
            win32::PostMessageW(hwnd, win32::MSG_FADE_IN, 0, 0);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = hwnd;
}

/// 请求淡出后隐藏主窗口。返回 true 表示已接管隐藏，调用方不要再执行 ShowWindow(SW_HIDE)。
pub(crate) fn request_fade_out_then_hide(hwnd: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        if transitions_enabled() && hwnd != 0 {
            unsafe {
                win32::PostMessageW(hwnd, win32::MSG_FADE_OUT_HIDE, 0, 0);
            }
            return true;
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = hwnd;
    false
}

#[cfg(target_os = "windows")]
fn set_dwm_transitions(hwnd: isize, disabled: i32) {
    unsafe {
        win32::DwmSetWindowAttribute(
            hwnd,
            win32::DWMWA_TRANSITIONS_FORCEDISABLED,
            (&disabled as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

#[cfg(target_os = "windows")]
fn ensure_layered(state: &mut State, hwnd: isize) {
    use win32::*;
    if state.layered {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED);
        SetWindowPos(hwnd, 0, 0, 0, 0, 0, SWP_FRAME_FLAGS);
    }
    state.layered = true;
}

#[cfg(target_os = "windows")]
fn remove_layered(state: &mut State, hwnd: isize) {
    use win32::*;
    if !state.layered {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !WS_EX_LAYERED);
        SetWindowPos(hwnd, 0, 0, 0, 0, 0, SWP_FRAME_FLAGS);
    }
    state.layered = false;
    set_dwm_transitions(hwnd, 0);
}

#[cfg(target_os = "windows")]
fn begin_fade(
    state: &mut State,
    hwnd: isize,
    from: u8,
    to: u8,
    duration_ms: u64,
    hide_after: bool,
) {
    use win32::*;
    if !transitions_enabled() {
        if hide_after {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
        return;
    }
    ensure_layered(state, hwnd);
    set_dwm_transitions(hwnd, 1);
    state.alpha = from;
    unsafe {
        SetLayeredWindowAttributes(hwnd, 0, from, LWA_ALPHA);
    }
    state.fade = Some(Fade {
        from,
        to,
        started: Instant::now(),
        duration: Duration::from_millis(duration_ms),
        hide_after,
    });
    unsafe {
        SetTimer(hwnd, TIMER_ID, 16, 0);
    }
}

#[cfg(target_os = "windows")]
fn advance_fade(state: &mut State, hwnd: isize) {
    use win32::*;
    let Some(fade) = state.fade.as_ref() else {
        unsafe {
            KillTimer(hwnd, TIMER_ID);
        }
        return;
    };
    let elapsed = fade.started.elapsed();
    let mut t = elapsed.as_secs_f32() * 1000.0 / fade.duration.as_secs_f32();
    // 看门狗：系统繁忙导致淡入超过 500ms 时直接到位，避免窗口卡在半透明。
    if fade.to > fade.from && elapsed >= Duration::from_millis(500) {
        t = 1.0;
    }
    let t = t.clamp(0.0, 1.0);
    let alpha = (f32::from(fade.from)
        + f32::from(fade.to - fade.from) * motion::ease_out(t))
    .round()
    .clamp(0.0, 255.0) as u8;
    state.alpha = alpha;
    unsafe {
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
    }
    if t >= 1.0 {
        unsafe {
            KillTimer(hwnd, TIMER_ID);
        }
        let hide_after = fade.hide_after;
        let to = fade.to;
        state.fade = None;
        if hide_after {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            remove_layered(state, hwnd);
            // 隐藏后复位为 255，使下次显示仍从 0 淡入。
            state.alpha = 255;
        } else if to == 255 {
            remove_layered(state, hwnd);
            state.alpha = 255;
        }
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn subclass_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
    id: usize,
    ref_data: usize,
) -> isize {
    use win32::*;
    if id != SUBCLASS_ID || ref_data == 0 {
        return DefSubclassProc(hwnd, msg, wparam, lparam);
    }
    let state = &mut *(ref_data as *mut State);
    match msg {
        WM_NCDESTROY => {
            RemoveWindowSubclass(hwnd, subclass_proc as usize, SUBCLASS_ID);
            drop(Box::from_raw(ref_data as *mut State));
            INSTALLED.store(false, Ordering::SeqCst);
            0
        }
        MSG_FADE_IN => {
            if state.fade.is_none() && state.alpha < 255 {
                let from = state.alpha;
                begin_fade(state, hwnd, from, 255, 180, false);
            }
            0
        }
        MSG_FADE_OUT_HIDE => {
            if state.fade.is_none() {
                let from = if state.alpha == 0 { 1 } else { state.alpha };
                begin_fade(state, hwnd, from, 0, 140, true);
            }
            0
        }
        WM_TIMER if wparam == TIMER_ID => {
            advance_fade(state, hwnd);
            0
        }
        WM_SHOWWINDOW => {
            if wparam == 0 {
                // 非本模块触发的隐藏（如系统直接隐藏）：清理过渡状态。
                if state.fade.is_none() {
                    state.alpha = 255;
                }
            } else if entry_fade_enabled() && state.fade.is_none() && state.alpha == 255 {
                // 任务栏点击还原等外部入口：补一次淡入。
                begin_fade(state, hwnd, 0, 255, 180, false);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_SETTINGCHANGE => {
            if is_immersive_color_set(lparam) {
                THEME_CHANGED.store(true, Ordering::Relaxed);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_motion_defaults_follow_system_setting() {
        // 默认开启，实际是否播放由 Windows「动画效果」设置与用户配置共同决定。
        assert!(ENTRY_FADE.load(Ordering::Relaxed));
        assert_eq!(motion::ease_out(1.0), 1.0);
    }

    #[test]
    fn immersive_color_set_lparam_is_recognized() {
        let wide: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
        let ptr = wide.as_ptr() as isize;
        assert!(is_immersive_color_set(ptr));
        let other: Vec<u16> = "SomethingElse\0".encode_utf16().collect();
        assert!(!is_immersive_color_set(other.as_ptr() as isize));
        assert!(!is_immersive_color_set(0));
    }

    #[test]
    fn take_theme_changed_clears_flag() {
        THEME_CHANGED.store(true, Ordering::Relaxed);
        // 后台线程只读查看不应消费标志，确保 UI 线程仍能看到主题切换。
        assert!(theme_changed());
        assert!(theme_changed());
        assert!(take_theme_changed());
        assert!(!theme_changed());
        assert!(!take_theme_changed());
    }
}
