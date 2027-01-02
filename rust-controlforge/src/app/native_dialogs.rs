//! 原生 Win32 对话框：取色走 ComDlg32 `ChooseColorW`，选图走 Shell
//! `IFileOpenDialog`（Common Item Dialog）。
//!
//! 仅在用户主动点击取色或选择背景图时按需弹出；运行时不产生任何额外进程。
//! 均在工作线程的 STA 公寓中调用，主线程保持 GPUI 事件循环不被阻塞。
//! 返回 `Ok(None)` 表示用户取消，`Err` 表示对话框无法打开，由调用方展示提示。

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use windows::core::w;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, IShellItem, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
        FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GetAncestor, GetClassNameW, IsWindowVisible, SetForegroundWindow,
        SetWindowPos, ShowWindow, GA_ROOT, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_SHOW,
    };

    /// HRESULT_FROM_WIN32(ERROR_CANCELLED)：用户在系统对话框里点了取消。
    const HRESULT_CANCELLED: i32 = 0x8007_04C7u32 as i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    // 严格的 Win32 x64 结构体布局；单测断言 size_of 与关键字段偏移，
    // 避免类似 GetBLDPortVal 缓冲越界的问题。
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct ChooseColorW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        rgb_result: u32,
        lp_cust_colors: *mut u32,
        flags: u32,
        l_cust_data: isize,
        lpfn_hook: isize,
        lp_template_name: *const u16,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn ChooseColorW(lpcc: *mut ChooseColorW) -> i32;
        fn CommDlgExtendedError() -> u32;
    }

    const CC_RGBINIT: u32 = 0x0000_0001;
    const CC_FULLOPEN: u32 = 0x0000_0002;
    const CC_ENABLEHOOK: u32 = 0x0000_0010;
    const WM_INITDIALOG: u32 = 0x0110;

    /// 取色对话框运行在后台线程，而 owner 属于 GPUI 主线程；跨线程模态下
    /// 系统不会自动把对话框带到前台，主窗口又被禁用，用户会看到“卡死”。
    /// 在 WM_INITDIALOG 里把对话框顶层窗口强制带到前台解决该问题。
    unsafe extern "system" fn foreground_hook(
        hdlg: HWND,
        msg: u32,
        _wparam: WPARAM,
        _lparam: LPARAM,
    ) -> BOOL {
        if msg == WM_INITDIALOG {
            let root = GetAncestor(hdlg, GA_ROOT);
            let _ = ShowWindow(root, SW_SHOW);
            let _ = SetWindowPos(
                root,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE,
            );
            let _ = SetWindowPos(
                root,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE,
            );
            let _ = SetForegroundWindow(root);
        }
        BOOL(0)
    }

    struct ComApartment(bool);

    impl ComApartment {
        fn enter() -> Self {
            // 旧版 ComDlg32 与 Shell 公共对话框在后台 STA 线程最稳定；失败时仍尝试调用对话框。
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            Self(hr.is_ok())
        }
    }

    impl Drop for ComApartment {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn dialog_error() -> String {
        let code = unsafe { CommDlgExtendedError() };
        if code == 0 {
            "用户取消了对话框".into()
        } else {
            format!("系统公共对话框错误 0x{code:08X}")
        }
    }

    pub(crate) fn pick_color(
        initial_rgb: Option<[u8; 3]>,
        owner: isize,
    ) -> Result<Option<[u8; 3]>, String> {
        let _apartment = ComApartment::enter();
        let mut custom = [0u32; 16];
        let rgb = initial_rgb
            .map(|[r, g, b]| u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
            .unwrap_or(0x00FF_FFFF);
        let mut dialog = ChooseColorW {
            l_struct_size: std::mem::size_of::<ChooseColorW>() as u32,
            hwnd_owner: owner,
            h_instance: 0,
            rgb_result: rgb,
            lp_cust_colors: custom.as_mut_ptr(),
            flags: CC_RGBINIT | CC_FULLOPEN | CC_ENABLEHOOK,
            l_cust_data: 0,
            lpfn_hook: foreground_hook as usize as isize,
            lp_template_name: std::ptr::null(),
        };
        let ok = unsafe { ChooseColorW(&mut dialog) != 0 };
        if !ok {
            return Err(dialog_error());
        }
        let value = dialog.rgb_result;
        Ok(Some([
            (value & 0xFF) as u8,
            ((value >> 8) & 0xFF) as u8,
            ((value >> 16) & 0xFF) as u8,
        ]))
    }

    unsafe extern "system" fn find_dialog_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = &mut *(lparam.0 as *mut HWND);
        let mut class = [0u16; 16];
        let len = GetClassNameW(hwnd, &mut class);
        if len == 6 && class[..6] == [0x23, 0x33, 0x32, 0x37, 0x37, 0x30] {
            *found = hwnd;
            return BOOL(0);
        }
        BOOL(1)
    }

    /// 实机复现：由 GPUI 主线程之外的工作线程弹出 `IFileOpenDialog` 时，
    /// 系统会创建出完整的 `#32770` 模态对话框（控件齐全、主窗口被禁用），
    /// 但窗口从未带上 `WS_VISIBLE`，用户看到的就是“点了按钮没反应”。
    /// 独立 ctypes 对照实验（同样的 STA + COM 调用序列）无法复现，属于
    /// 进程环境差异（推断与进程内首次 ShowWindow / 启动显示状态有关）。
    ///
    /// 因此 `Show()` 阻塞期间开一个观察线程：轮询对话框线程的顶层窗口，
    /// 一旦发现 `#32770` 对话框当前不可见，就显式 `ShowWindow(SW_SHOW)`
    /// 并置前（实测对外部调用立即生效）。对话框本来就可见时不作任何干预。
    fn reveal_dialog_when_hidden(thread_id: u32, finished: &AtomicBool) {
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut attempts = 0u32;
        while Instant::now() < deadline && !finished.load(Ordering::SeqCst) {
            let mut dialog = HWND(0);
            unsafe {
                let _ = EnumThreadWindows(
                    thread_id,
                    Some(find_dialog_window),
                    LPARAM(&mut dialog as *mut HWND as isize),
                );
            }
            if dialog.0 == 0 {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            if unsafe { IsWindowVisible(dialog).as_bool() } {
                return;
            }
            if attempts == 0 {
                crate::modules::diag::log_line(
                    "dialog",
                    &format!(
                        "文件对话框已创建但不可见（hwnd=0x{:X}，线程 {thread_id}），主动显示",
                        dialog.0 as usize
                    ),
                );
            }
            unsafe {
                let _ = ShowWindow(dialog, SW_SHOW);
                if !IsWindowVisible(dialog).as_bool() {
                    let _ = SetWindowPos(
                        dialog,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                    );
                    let _ = SetWindowPos(
                        dialog,
                        HWND_NOTOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                    );
                    let _ = ShowWindow(dialog, SW_SHOW);
                }
                if IsWindowVisible(dialog).as_bool() {
                    let _ = SetForegroundWindow(dialog);
                    crate::modules::diag::log_line(
                        "dialog",
                        &format!("文件对话框已强制显示（第 {} 次尝试）", attempts + 1),
                    );
                    return;
                }
            }
            attempts += 1;
            if attempts >= 200 {
                crate::modules::diag::log_line(
                    "dialog",
                    "文件对话框在约 3 秒内仍不可见，停止强制显示尝试",
                );
                return;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// 通过 Shell `IFileOpenDialog` 选择背景图。
    ///
    /// 不再使用 ComDlg32 `GetOpenFileNameW` + Explorer 钩子：在 GPUI 主线程之外的
    /// 工作线程里，该组合在本机实测会创建出始终不可见的 `#32770` 模态窗口
    /// （控件齐全但永远没有 WS_VISIBLE），用户表现为点击按钮毫无反应。
    /// Common Item Dialog 是 Vista+ 官方推荐路径，但本机实测在 GPUI 工作线程
    /// 里同样会创建出不可见对话框，因此另开观察线程主动显示（见
    /// [`reveal_dialog_when_hidden`]）。
    /// 已停用：本进程内 Shell 公共对话框的视图区不会初始化（见 `file_picker.rs` 模块说明），
    /// 背景图选择改走应用内浮层；保留该实现仅供取色路径参考与后续排查。
    #[allow(dead_code)]
    pub(crate) fn pick_image_path(owner: isize) -> Result<Option<String>, String> {
        let _apartment = ComApartment::enter();
        let dialog_thread = unsafe { GetCurrentThreadId() };
        let finished = Arc::new(AtomicBool::new(false));
        let watcher = {
            let finished = Arc::clone(&finished);
            std::thread::spawn(move || reveal_dialog_when_hidden(dialog_thread, &finished))
        };
        let result = pick_image_path_inner(owner);
        finished.store(true, Ordering::SeqCst);
        let _ = watcher.join();
        result
    }

    fn pick_image_path_inner(owner: isize) -> Result<Option<String>, String> {
        unsafe {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|error| format!("无法创建文件选择器：{error}"))?;
            let mut options = dialog
                .GetOptions()
                .map_err(|error| format!("无法读取文件选择器选项：{error}"))?;
            options = options
                | FOS_FORCEFILESYSTEM
                | FOS_FILEMUSTEXIST
                | FOS_PATHMUSTEXIST
                | FOS_NOCHANGEDIR;
            dialog
                .SetOptions(options)
                .map_err(|error| format!("无法配置文件选择器：{error}"))?;
            let _ = dialog.SetTitle(w!("选择背景图片或 GIF"));
            let filters = [
                COMDLG_FILTERSPEC {
                    pszName: w!("图片与 GIF (*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp)"),
                    pszSpec: w!("*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp"),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("所有文件 (*.*)"),
                    pszSpec: w!("*.*"),
                },
            ];
            dialog
                .SetFileTypes(&filters)
                .map_err(|error| format!("无法设置文件筛选器：{error}"))?;
            let _ = dialog.SetFileTypeIndex(1);
            if let Err(error) = dialog.Show(HWND(owner)) {
                if error.code().0 == HRESULT_CANCELLED {
                    return Ok(None);
                }
                return Err(format!("无法打开文件选择器：{error}"));
            }
            let item: IShellItem = dialog
                .GetResult()
                .map_err(|error| format!("无法读取所选文件：{error}"))?;
            let display = item
                .GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(|error| format!("无法解析所选文件路径：{error}"))?;
            let raw = display.0;
            if raw.is_null() {
                return Ok(None);
            }
            let mut len = 0usize;
            while *raw.add(len) != 0 {
                len += 1;
            }
            let path = String::from_utf16_lossy(std::slice::from_raw_parts(raw, len));
            CoTaskMemFree(Some(raw as *const c_void));
            if path.is_empty() {
                return Ok(None);
            }
            Ok(Some(path))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::mem::{offset_of, size_of};

        #[test]
        fn win32_dialog_structs_match_x64_layout() {
            assert_eq!(size_of::<ChooseColorW>(), 72);
            assert_eq!(offset_of!(ChooseColorW, hwnd_owner), 8);
            assert_eq!(offset_of!(ChooseColorW, rgb_result), 24);
            assert_eq!(offset_of!(ChooseColorW, lp_cust_colors), 32);
        }
    }
}

#[cfg(target_os = "windows")]
#[allow(unused_imports)]
pub(super) use windows_impl::{pick_color, pick_image_path};

#[cfg(not(target_os = "windows"))]
pub(super) fn pick_color(
    _initial_rgb: Option<[u8; 3]>,
    _owner: isize,
) -> Result<Option<[u8; 3]>, String> {
    Err("原生颜色对话框仅支持 Windows".into())
}

#[cfg(not(target_os = "windows"))]
pub(super) fn pick_image_path(_owner: isize) -> Result<Option<String>, String> {
    Err("原生文件对话框仅支持 Windows".into())
}
