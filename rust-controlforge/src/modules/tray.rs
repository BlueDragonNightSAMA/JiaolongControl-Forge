use std::path::PathBuf;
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
const TRAY_UID: u32 = 1;

#[cfg(target_os = "windows")]
const NIM_ADD: u32 = 0x0000_0000;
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
    fn LoadImageW(
        hinst: isize,
        name: *const u16,
        kind: u32,
        cx: i32,
        cy: i32,
        load: u32,
    ) -> isize;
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
        sz_tip: encode_wide_fixed("JiaoLong Control-Forge"),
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
                let wide: Vec<u16> = path
                    .as_os_str()
                    .encode_wide()
                    .chain(Some(0))
                    .collect();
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
    unsafe {
        let menu = CreatePopupMenu();
        if menu == 0 {
            return;
        }
        let show_label = wide_null("显示主界面");
        let exit_label = wide_null("退出程序");
        AppendMenuW(menu, MF_STRING, IDM_SHOW, show_label.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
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

        match cmd {
            IDM_SHOW => restore_main_window(),
            IDM_EXIT => exit_application(),
            _ => {}
        }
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
        TASKBAR_CREATED_MSG.store(RegisterWindowMessageW(taskbar_msg.as_ptr()) as isize, Ordering::Relaxed);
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
}
