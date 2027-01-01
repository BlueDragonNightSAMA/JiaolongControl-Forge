//! 原生 Win32 公共对话框（ComDlg32），替代 WinForms/powershell.exe 子进程。
//!
//! 仅在用户主动点击取色或选择背景图时按需弹出；运行时不产生任何额外进程。
//! 返回 `Ok(None)` 表示用户取消，`Err` 表示对话框无法打开，由调用方展示提示。

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetAncestor, SetForegroundWindow, SetWindowPos, ShowWindow, GA_ROOT, HWND_NOTOPMOST,
        HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SW_SHOW,
    };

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

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: isize,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn ChooseColorW(lpcc: *mut ChooseColorW) -> i32;
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
        fn CommDlgExtendedError() -> u32;
    }

    const CC_RGBINIT: u32 = 0x0000_0001;
    const CC_FULLOPEN: u32 = 0x0000_0002;
    const CC_ENABLEHOOK: u32 = 0x0000_0010;
    const OFN_HIDEREADONLY: u32 = 0x0000_0004;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_EXPLORER: u32 = 0x0008_0000;
    const OFN_ENABLEHOOK: u32 = 0x0000_0020;
    const OFN_ENABLESIZING: u32 = 0x0080_0000;
    const WM_INITDIALOG: u32 = 0x0110;

    /// 对话框运行在后台线程，而 owner 属于 GPUI 主线程；跨线程模态下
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
            // 旧版 ComDlg32 在后台 STA 线程弹窗最稳定；失败时仍尝试调用对话框。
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

    fn wide(text: &str) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        std::ffi::OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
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

    pub(crate) fn pick_image_path(owner: isize) -> Result<Option<String>, String> {
        let _apartment = ComApartment::enter();
        let filter = wide(
            "Images and GIF (*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp)\0\
             *.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp\0\
             All files (*.*)\0*.*\0\0",
        );
        let title = wide("选择背景图片或 GIF");
        let mut file = vec![0u16; 32_768];
        let mut dialog = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: owner,
            h_instance: 0,
            lpstr_filter: filter.as_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: file.as_mut_ptr(),
            n_max_file: file.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title.as_ptr(),
            flags: OFN_EXPLORER
                | OFN_ENABLESIZING
                | OFN_ENABLEHOOK
                | OFN_HIDEREADONLY
                | OFN_PATHMUSTEXIST
                | OFN_FILEMUSTEXIST,
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: std::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: foreground_hook as usize as isize,
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };
        let ok = unsafe { GetOpenFileNameW(&mut dialog) != 0 };
        if !ok {
            return Err(dialog_error());
        }
        let len = file.iter().position(|&unit| unit == 0).unwrap_or(0);
        if len == 0 {
            return Ok(None);
        }
        Ok(Some(String::from_utf16_lossy(&file[..len])))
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
            assert_eq!(offset_of!(OpenFileNameW, lpstr_filter), 24);
            assert_eq!(offset_of!(OpenFileNameW, lpstr_file), 48);
            assert_eq!(offset_of!(OpenFileNameW, n_max_file), 56);
            assert_eq!(offset_of!(OpenFileNameW, flags_ex), 148);
            assert_eq!(size_of::<OpenFileNameW>(), 152);
        }
    }
}

#[cfg(target_os = "windows")]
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
