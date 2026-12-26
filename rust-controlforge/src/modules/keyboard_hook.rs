use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardEvent {
    VolumeUp,
    VolumeDown,
    VolumeMute,
    CapsLock,
    NumLock,
    ScrollLock,
}

static EVENTS: OnceLock<Mutex<Option<UnboundedSender<KeyboardEvent>>>> = OnceLock::new();
static MONITORING: AtomicBool = AtomicBool::new(false);
static SUPPRESS_VOLUME: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "windows")]
pub(super) mod win_ffi {
    pub(crate) use super::windows_impl::{
        DispatchMessageW, GetMessageW, GetModuleHandleW, Message, Point, TranslateMessage,
    };
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::{KeyboardEvent, EVENTS, MONITORING, SUPPRESS_VOLUME};
    use std::{
        ffi::c_void,
        ptr,
        sync::{
            atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering},
            Mutex, OnceLock,
        },
        thread,
    };

    const WH_KEYBOARD_LL: i32 = 13;
    const WM_KEYDOWN: usize = 0x0100;
    const WM_SYSKEYDOWN: usize = 0x0104;
    const WM_QUIT: u32 = 0x0012;
    const PM_NOREMOVE: u32 = 0x0000;
    const VK_CAPITAL: u32 = 0x14;
    const VK_NUMLOCK: u32 = 0x90;
    const VK_SCROLL: u32 = 0x91;
    const VK_VOLUME_MUTE: u32 = 0xAD;
    const VK_VOLUME_DOWN: u32 = 0xAE;
    const VK_VOLUME_UP: u32 = 0xAF;

    #[repr(C)]
    struct KeyboardData {
        vk_code: u32,
        scan_code: u32,
        flags: u32,
        time: u32,
        extra_info: usize,
    }

    #[repr(C)]
    pub(crate) struct Point {
        pub(crate) x: i32,
        pub(crate) y: i32,
    }

    #[repr(C)]
    pub(crate) struct Message {
        pub(crate) window: *mut c_void,
        pub(crate) message: u32,
        pub(crate) w_param: usize,
        pub(crate) l_param: isize,
        pub(crate) time: u32,
        pub(crate) point: Point,
        pub(crate) private: u32,
    }

    type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowsHookExW(
            id_hook: i32,
            callback: Option<HookProc>,
            module: *mut c_void,
            thread_id: u32,
        ) -> *mut c_void;
        fn UnhookWindowsHookEx(hook: *mut c_void) -> i32;
        fn CallNextHookEx(hook: *mut c_void, code: i32, w_param: usize, l_param: isize) -> isize;
        pub(crate) fn GetMessageW(
            message: *mut Message,
            window: *mut c_void,
            minimum: u32,
            maximum: u32,
        ) -> i32;
        fn PeekMessageW(
            message: *mut Message,
            window: *mut c_void,
            minimum: u32,
            maximum: u32,
            remove: u32,
        ) -> i32;
        pub(crate) fn TranslateMessage(message: *const Message) -> i32;
        pub(crate) fn DispatchMessageW(message: *const Message) -> isize;
        fn PostThreadMessageW(thread_id: u32, message: u32, w_param: usize, l_param: isize) -> i32;
        fn GetKeyState(key: i32) -> i16;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub(crate) fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
        fn GetCurrentThreadId() -> u32;
    }

    static HOOK: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static THREAD_ID: AtomicU32 = AtomicU32::new(0);
    static RUNNING: AtomicBool = AtomicBool::new(false);
    static THREAD: OnceLock<Mutex<Option<thread::JoinHandle<()>>>> = OnceLock::new();

    pub(super) fn start() {
        if RUNNING.swap(true, Ordering::SeqCst) {
            return;
        }
        let handle = thread::spawn(|| {
            let thread_id = unsafe { GetCurrentThreadId() };
            THREAD_ID.store(thread_id, Ordering::SeqCst);
            let mut message: Message = unsafe { std::mem::zeroed() };
            unsafe {
                PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_NOREMOVE);
            }
            let hook = unsafe {
                SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(keyboard_hook_proc),
                    GetModuleHandleW(ptr::null()),
                    0,
                )
            };
            if hook.is_null() {
                THREAD_ID.store(0, Ordering::SeqCst);
                RUNNING.store(false, Ordering::SeqCst);
                return;
            }
            HOOK.store(hook, Ordering::SeqCst);
            loop {
                let result = unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) };
                if result <= 0 {
                    break;
                }
                unsafe {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            HOOK.store(ptr::null_mut(), Ordering::SeqCst);
            unsafe {
                UnhookWindowsHookEx(hook);
            }
            THREAD_ID.store(0, Ordering::SeqCst);
            RUNNING.store(false, Ordering::SeqCst);
        });
        let lock = THREAD.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = lock.lock() {
            *guard = Some(handle);
        }
    }

    pub(super) fn stop() {
        MONITORING.store(false, Ordering::SeqCst);
        SUPPRESS_VOLUME.store(false, Ordering::SeqCst);
        if let Some(lock) = THREAD.get() {
            if let Ok(mut guard) = lock.lock() {
                if let Some(handle) = guard.take() {
                    let thread_id = THREAD_ID.load(Ordering::SeqCst);
                    if thread_id != 0 {
                        unsafe {
                            PostThreadMessageW(thread_id, WM_QUIT, 0, 0);
                        }
                    }
                    let _ = handle.join();
                }
            }
        }
    }

    unsafe extern "system" fn keyboard_hook_proc(
        code: i32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        if code >= 0 && MONITORING.load(Ordering::Relaxed) {
            let data = unsafe { &*(l_param as *const KeyboardData) };
            let event = match data.vk_code {
                VK_VOLUME_UP => Some(KeyboardEvent::VolumeUp),
                VK_VOLUME_DOWN => Some(KeyboardEvent::VolumeDown),
                VK_VOLUME_MUTE => Some(KeyboardEvent::VolumeMute),
                VK_CAPITAL => Some(KeyboardEvent::CapsLock),
                VK_NUMLOCK => Some(KeyboardEvent::NumLock),
                VK_SCROLL => Some(KeyboardEvent::ScrollLock),
                _ => None,
            };
            let key_down = w_param == WM_KEYDOWN || w_param == WM_SYSKEYDOWN;
            if key_down {
                if let Some(event) = event {
                    if let Some(lock) = EVENTS.get() {
                        if let Ok(guard) = lock.try_lock() {
                            if let Some(sender) = guard.as_ref() {
                                let _ = sender.unbounded_send(event);
                            }
                        }
                    }
                }
            }
            if matches!(data.vk_code, VK_VOLUME_UP | VK_VOLUME_DOWN | VK_VOLUME_MUTE)
                && SUPPRESS_VOLUME.load(Ordering::Relaxed)
            {
                return 1;
            }
        }
        unsafe { CallNextHookEx(HOOK.load(Ordering::Relaxed), code, w_param, l_param) }
    }

    pub(super) fn current_lock_states() -> (bool, bool) {
        unsafe {
            (
                (GetKeyState(VK_CAPITAL as i32) & 1) != 0,
                (GetKeyState(VK_NUMLOCK as i32) & 1) != 0,
            )
        }
    }

    pub(super) fn current_lock_state(event: KeyboardEvent) -> Option<bool> {
        let key = match event {
            KeyboardEvent::CapsLock => VK_CAPITAL,
            KeyboardEvent::NumLock => VK_NUMLOCK,
            KeyboardEvent::ScrollLock => VK_SCROLL,
            _ => return None,
        };
        Some(unsafe { (GetKeyState(key as i32) & 1) != 0 })
    }
}

pub fn start() -> UnboundedReceiver<KeyboardEvent> {
    let (sender, receiver) = mpsc::unbounded();
    let lock = EVENTS.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(sender);
    }
    #[cfg(target_os = "windows")]
    windows_impl::start();
    receiver
}

pub fn set_monitoring(enabled: bool) {
    MONITORING.store(enabled, Ordering::SeqCst);
}

pub fn set_volume_suppression(enabled: bool) {
    SUPPRESS_VOLUME.store(enabled, Ordering::SeqCst);
}

pub fn stop() {
    if let Some(lock) = EVENTS.get() {
        if let Ok(mut guard) = lock.lock() {
            *guard = None;
        }
    }
    #[cfg(target_os = "windows")]
    windows_impl::stop();
}

pub fn current_lock_states() -> Option<(bool, bool)> {
    #[cfg(target_os = "windows")]
    {
        Some(windows_impl::current_lock_states())
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

pub fn current_lock_state(event: KeyboardEvent) -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::current_lock_state(event)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = event;
        None
    }
}
