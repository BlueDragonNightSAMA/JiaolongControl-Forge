use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};

/// 全局热键修饰键位掩码（与 Win32 MOD_* 对应）。
pub const MOD_ALT: u8 = 0x01;
pub const MOD_CONTROL: u8 = 0x02;
pub const MOD_SHIFT: u8 = 0x04;
pub const MOD_WIN: u8 = 0x08;

/// 全局热键注册上限（RegisterHotKey 槽位，默认绑定占 4 个）。
pub const MAX_BINDINGS: usize = 16;

/// 可绑定全局热键的功能动作。全部复用现有的一键操作，不新增任何硬件写入路径。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    ToggleExtreme,
    CyclePerformanceMode,
    KeyboardBrightnessUp,
    KeyboardBrightnessDown,
    ToggleMainWindow,
    ToggleMute,
}

impl HotkeyEvent {
    pub fn id(self) -> &'static str {
        match self {
            Self::ToggleExtreme => "toggle_extreme",
            Self::CyclePerformanceMode => "cycle_performance_mode",
            Self::KeyboardBrightnessUp => "keyboard_brightness_up",
            Self::KeyboardBrightnessDown => "keyboard_brightness_down",
            Self::ToggleMainWindow => "toggle_main_window",
            Self::ToggleMute => "toggle_mute",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ToggleExtreme => "极致性能模式开关",
            Self::CyclePerformanceMode => "切换性能模式",
            Self::KeyboardBrightnessUp => "键盘背光增强",
            Self::KeyboardBrightnessDown => "键盘背光减弱",
            Self::ToggleMainWindow => "显示 / 隐藏主窗口",
            Self::ToggleMute => "系统静音切换",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Self::ToggleExtreme => "在后台低占用与完整遥测之间切换",
            Self::CyclePerformanceMode => "平衡 → 高性能 → 静音 循环切换",
            Self::KeyboardBrightnessUp => "背光档位 +1（0-3）",
            Self::KeyboardBrightnessDown => "背光档位 −1（0-3）",
            Self::ToggleMainWindow => "隐藏到托盘或从托盘恢复",
            Self::ToggleMute => "切换系统输出设备静音状态",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        all_events().into_iter().find(|event| event.id() == id)
    }
}

pub fn all_events() -> [HotkeyEvent; 6] {
    [
        HotkeyEvent::CyclePerformanceMode,
        HotkeyEvent::ToggleExtreme,
        HotkeyEvent::KeyboardBrightnessUp,
        HotkeyEvent::KeyboardBrightnessDown,
        HotkeyEvent::ToggleMainWindow,
        HotkeyEvent::ToggleMute,
    ]
}

/// 热键绑定是否包含必需的修饰键（Ctrl/Alt/Win 至少其一，避免劫持普通打字键）。
pub fn modifiers_usable(mods: u8) -> bool {
    mods & (MOD_ALT | MOD_CONTROL | MOD_WIN) != 0
}

/// 把 GPUI 按键名映射为 Win32 虚拟键码。
pub fn vk_from_key_name(name: &str) -> Option<u16> {
    let vk = match name {
        "space" => 0x20,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "end" => 0x23,
        "home" => 0x24,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "f1" => 0x70,
        "f2" => 0x71,
        "f3" => 0x72,
        "f4" => 0x73,
        "f5" => 0x74,
        "f6" => 0x75,
        "f7" => 0x76,
        "f8" => 0x77,
        "f9" => 0x78,
        "f10" => 0x79,
        "f11" => 0x7A,
        "f12" => 0x7B,
        _ => {
            let mut chars = name.chars();
            let (first, rest) = (chars.next()?, chars.next());
            if rest.is_some() {
                return None;
            }
            if first.is_ascii_digit() {
                u32::from(first) as u16
            } else if first.is_ascii_alphabetic() {
                first.to_ascii_uppercase() as u16
            } else {
                return None;
            }
        }
    };
    Some(vk)
}

/// 把虚拟键码映射回展示名。
fn key_name_from_vk(vk: u16) -> String {
    match vk {
        0x20 => "Space".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "←".into(),
        0x26 => "↑".into(),
        0x27 => "→".into(),
        0x28 => "↓".into(),
        0x2D => "Ins".into(),
        0x2E => "Del".into(),
        0x30..=0x39 => char::from_u32(u32::from(vk)).unwrap_or('?').to_string(),
        0x41..=0x5A => char::from_u32(u32::from(vk)).unwrap_or('?').to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x70 + 1),
        _ => format!("0x{vk:02X}"),
    }
}

/// 组合键展示文本，如 "Ctrl + Alt + ↑"；未绑定时返回空串。
pub fn binding_display(mods: u8, key: u16) -> String {
    if key == 0 {
        return String::new();
    }
    let mut parts = Vec::new();
    if mods & MOD_CONTROL != 0 {
        parts.push("Ctrl".to_owned());
    }
    if mods & MOD_ALT != 0 {
        parts.push("Alt".to_owned());
    }
    if mods & MOD_SHIFT != 0 {
        parts.push("Shift".to_owned());
    }
    if mods & MOD_WIN != 0 {
        parts.push("Win".to_owned());
    }
    parts.push(key_name_from_vk(key));
    parts.join(" + ")
}

static SENDER: OnceLock<Mutex<Option<UnboundedSender<HotkeyEvent>>>> = OnceLock::new();
static RUNNING: AtomicBool = AtomicBool::new(false);

/// 启动热键监听并返回事件流。消息窗口线程空闲时阻塞在 GetMessageW，零 CPU 开销。
pub fn start() -> UnboundedReceiver<HotkeyEvent> {
    let (sender, receiver) = mpsc::unbounded();
    let lock = SENDER.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(sender);
    }
    #[cfg(target_os = "windows")]
    windows_impl::start();
    receiver
}

/// 重新注册全部热键绑定；返回注册失败的组合键展示文本（通常为与其他程序冲突）。
pub fn apply_bindings(bindings: &[(u8, u16, HotkeyEvent)]) -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::apply_bindings(
            bindings
                .iter()
                .map(|(mods, key, event)| (u32::from(*mods), u32::from(*key), *event))
                .collect(),
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = bindings;
        Vec::new()
    }
}

pub fn stop() {
    if let Some(lock) = SENDER.get() {
        if let Ok(mut guard) = lock.lock() {
            *guard = None;
        }
    }
    RUNNING.store(false, Ordering::SeqCst);
    #[cfg(target_os = "windows")]
    windows_impl::stop();
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::{HotkeyEvent, RUNNING, SENDER};
    use std::{
        ffi::c_void,
        ptr,
        sync::{
            atomic::{AtomicU32, Ordering},
            mpsc, Mutex, OnceLock,
        },
        thread,
    };

    const WM_HOTKEY: u32 = 0x0312;
    const WM_QUIT: u32 = 0x0012;
    const WM_APP_RELOAD: u32 = 0x8000; // WM_APP 区间起点 +0，避免与常用值冲突
    const MAX_HOTKEYS: usize = super::MAX_BINDINGS;

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: *mut c_void,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        h_br_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct Message {
        window: *mut c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        point: Point,
        private: u32,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            style: u32,
            class: *const u16,
            name: *const u16,
            style_ex: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DefWindowProcW(window: *mut c_void, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn DestroyWindow(window: *mut c_void) -> i32;
        fn RegisterHotKey(window: *mut c_void, id: i32, mods: u32, vk: u32) -> i32;
        fn UnregisterHotKey(window: *mut c_void, id: i32) -> i32;
        fn GetMessageW(message: *mut Message, window: *mut c_void, min: u32, max: u32) -> i32;
        fn TranslateMessage(message: *const Message) -> i32;
        fn DispatchMessageW(message: *const Message) -> isize;
        fn PostThreadMessageW(thread_id: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
        fn GetCurrentThreadId() -> u32;
    }

    type Binding = (u32, u32, HotkeyEvent);

    static BINDINGS: Mutex<Vec<Binding>> = Mutex::new(Vec::new());
    static THREAD_ID: AtomicU32 = AtomicU32::new(0);
    static RELOAD_RESULT: OnceLock<Mutex<Option<mpsc::Sender<Vec<String>>>>> = OnceLock::new();
    static THREAD: OnceLock<Mutex<Option<thread::JoinHandle<()>>>> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn start() {
        if RUNNING.swap(true, Ordering::SeqCst) {
            return;
        }
        let handle = thread::spawn(|| unsafe {
            let class_name = wide("JiaoLongForgeHotkeyWnd");
            let window_name = wide("JiaoLongForgeHotkey");
            let class = WndClassW {
                style: 0,
                lpfn_wnd_proc: hotkey_wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: GetModuleHandleW(ptr::null()),
                h_icon: ptr::null_mut(),
                h_cursor: ptr::null_mut(),
                h_br_background: ptr::null_mut(),
                lpsz_menu_name: ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
            };
            RegisterClassW(&class);
            // HWND_MESSAGE（-1）父窗口：创建仅供消息使用的隐形窗口。
            let window = CreateWindowExW(
                0,
                class_name.as_ptr(),
                window_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                usize::MAX as *mut c_void, // HWND_MESSAGE
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null_mut(),
            );
            if window.is_null() {
                RUNNING.store(false, Ordering::SeqCst);
                return;
            }
            THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
            let initial_failures = register_all(window);
            for label in initial_failures {
                crate::modules::diag::log_line(
                    "hotkeys",
                    &format!("热键注册失败（可能与其他程序冲突）：{label}"),
                );
            }
            let mut message: Message = std::mem::zeroed();
            loop {
                let result = GetMessageW(&mut message, ptr::null_mut(), 0, 0);
                if result <= 0 {
                    break;
                }
                if message.message == WM_APP_RELOAD {
                    let failures = register_all(window);
                    if let Some(lock) = RELOAD_RESULT.get() {
                        if let Ok(mut guard) = lock.lock() {
                            if let Some(sender) = guard.take() {
                                let _ = sender.send(failures);
                            }
                        }
                    }
                    continue;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            for id in 0..MAX_HOTKEYS as i32 {
                UnregisterHotKey(window, id);
            }
            DestroyWindow(window);
            THREAD_ID.store(0, Ordering::SeqCst);
            RUNNING.store(false, Ordering::SeqCst);
        });
        let lock = THREAD.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = lock.lock() {
            *guard = Some(handle);
        }
    }

    /// 先注销全部槽位再按当前 BINDINGS 重新注册；返回注册失败的组合键展示文本。
    fn register_all(window: *mut c_void) -> Vec<String> {
        for id in 0..MAX_HOTKEYS as i32 {
            unsafe { UnregisterHotKey(window, id) };
        }
        let bindings = BINDINGS.lock().ok().map(|g| g.clone()).unwrap_or_default();
        let mut failures = Vec::new();
        for (index, (mods, key, _event)) in bindings.iter().enumerate().take(MAX_HOTKEYS) {
            let ok = unsafe { RegisterHotKey(window, index as i32, *mods, *key) } != 0;
            if !ok {
                failures.push(super::binding_display(*mods as u8, *key as u16));
            }
        }
        failures
    }

    pub(super) fn apply_bindings(bindings: Vec<Binding>) -> Vec<String> {
        {
            let Ok(mut guard) = BINDINGS.lock() else {
                return Vec::new();
            };
            *guard = bindings
                .into_iter()
                .filter(|(_, key, _)| *key != 0)
                .map(|(mods, key, event)| (u32::from(mods), key, event))
                .collect();
        }
        start();
        let thread_id = THREAD_ID.load(Ordering::SeqCst);
        if thread_id == 0 {
            return Vec::new();
        }
        let (sender, receiver) = mpsc::channel();
        if let Ok(mut guard) = RELOAD_RESULT
            .get_or_init(|| Mutex::new(None))
            .lock()
        {
            *guard = Some(sender);
        }
        unsafe {
            PostThreadMessageW(thread_id, WM_APP_RELOAD, 0, 0);
        }
        receiver
            .recv_timeout(std::time::Duration::from_millis(1200))
            .unwrap_or_default()
    }

    pub(super) fn stop() {
        let thread_id = THREAD_ID.load(Ordering::SeqCst);
        if thread_id != 0 {
            unsafe {
                PostThreadMessageW(thread_id, WM_QUIT, 0, 0);
            }
        }
        if let Some(lock) = THREAD.get() {
            if let Ok(mut guard) = lock.lock() {
                if let Some(handle) = guard.take() {
                    let _ = handle.join();
                }
            }
        }
    }

    unsafe extern "system" fn hotkey_wnd_proc(
        window: *mut c_void,
        msg: u32,
        w_param: usize,
        _l_param: isize,
    ) -> isize {
        if msg == WM_HOTKEY {
            let bindings = BINDINGS.lock().ok().map(|g| g.clone()).unwrap_or_default();
            if let Some((_, _, event)) = bindings.get(w_param).copied() {
                if let Some(lock) = SENDER.get() {
                    if let Ok(guard) = lock.lock() {
                        if let Some(sender) = guard.as_ref() {
                            let _ = sender.unbounded_send(event);
                        }
                    }
                }
            }
            return 0;
        }
        unsafe { DefWindowProcW(window, msg, w_param, _l_param) }
    }
}

#[cfg(not(target_os = "windows"))]
mod windows_impl {
    use super::HotkeyEvent;
    pub(super) fn start() {}
    pub(super) fn apply_bindings(_bindings: Vec<(u32, u32, HotkeyEvent)>) -> Vec<String> {
        Vec::new()
    }
    pub(super) fn stop() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_key_names_to_virtual_keys() {
        assert_eq!(vk_from_key_name("a"), Some(0x41));
        assert_eq!(vk_from_key_name("9"), Some(0x39));
        assert_eq!(vk_from_key_name("f12"), Some(0x7B));
        assert_eq!(vk_from_key_name("up"), Some(0x26));
        assert_eq!(vk_from_key_name("space"), Some(0x20));
        assert_eq!(vk_from_key_name("pagedown"), Some(0x22));
        assert_eq!(vk_from_key_name("shift"), None);
        assert_eq!(vk_from_key_name("enter"), None);
        assert_eq!(vk_from_key_name(""), None);
    }

    #[test]
    fn formats_bindings() {
        assert_eq!(binding_display(MOD_CONTROL | MOD_ALT, 0x50), "Ctrl + Alt + P");
        assert_eq!(binding_display(MOD_WIN, 0x26), "Win + ↑");
        assert_eq!(binding_display(MOD_SHIFT, 0x46), "Shift + F");
        assert_eq!(binding_display(0, 0), "");
    }

    #[test]
    fn action_ids_round_trip() {
        for event in all_events() {
            assert_eq!(HotkeyEvent::parse(event.id()), Some(event));
        }
        assert!(modifiers_usable(MOD_CONTROL));
        assert!(modifiers_usable(MOD_ALT | MOD_WIN));
        assert!(!modifiers_usable(MOD_SHIFT));
    }
}
