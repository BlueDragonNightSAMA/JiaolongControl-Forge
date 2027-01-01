#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../app/logo_vector.rs"]
mod logo_vector;

use gpui::{
    div, img, prelude::*, px, rgb, rgba, App, AppContext, Bounds, Context, Div, FontWeight,
    InteractiveElement, IntoElement, ObjectFit, Render, Size, Window, WindowBounds,
    WindowControlArea, WindowOptions,
};
use gpui_platform::application;
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

const INSTALLER_BG: &[u8] = include_bytes!("../../assets/installer_bg.jpg");
const LOGO_ICO: &[u8] = include_bytes!("../../assets/logo.ico");
const PAYLOAD_ZIP: &[u8] = include_bytes!("../../target/payload.zip");

const TARGET_PROCESSES: &[&str] = &[
    "JiaoLongControl-Forge",
    "JiaoLongControl-Rust-GPUI",
    "jiaolong-control-forge",
    "JiaoLongSensorBridge",
    "JiaoLongControl",
];
const TARGET_SERVICES: &[&str] = &["JiaoLongDriver64"];

fn bg_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn asset_dir() -> PathBuf {
    std::env::temp_dir().join("JiaoLongControl-Forge-Installer")
}

fn ensure_installer_assets() -> (PathBuf, PathBuf) {
    let dir = asset_dir();
    let _ = fs::create_dir_all(&dir);
    let bg = dir.join("installer_bg.jpg");
    let ico = dir.join("logo.ico");
    for (path, bytes) in [(&bg, INSTALLER_BG), (&ico, LOGO_ICO)] {
        let needs_write = fs::metadata(path)
            .map(|m| m.len() != bytes.len() as u64)
            .unwrap_or(true);
        if needs_write {
            let _ = fs::write(path, bytes);
        }
    }
    (bg, ico)
}

const INSTALL_REG_SUBKEY: &str = r"Software\JiaoLongControl-Forge";
const INSTALL_REG_VALUE: &str = "InstallDir";
const AUTOSTART_REG_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_NAMES: &[&str] = &[
    "JiaoLongControl-Forge",
    "JiaoLong Control-Forge",
    "JiaoLongControl-Rust-GPUI",
    "JiaoLongControl",
];

#[cfg(target_os = "windows")]
fn reg_read_hkcu_string(sub_key: &str, value_name: &str) -> Option<String> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: isize,
            sub_key: *const u16,
            value: *const u16,
            flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut std::ffi::c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    let sub: Vec<u16> = sub_key.encode_utf16().chain(Some(0)).collect();
    let val: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 520];
    let mut byte_len = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut byte_len,
        )
    };
    if status != 0 {
        return None;
    }
    let units = (byte_len as usize / 2).min(buf.len());
    let end = buf[..units].iter().position(|&c| c == 0).unwrap_or(units);
    Some(String::from_utf16_lossy(&buf[..end]).trim().to_owned())
}

#[cfg(target_os = "windows")]
fn reg_write_hkcu_string(sub_key: &str, value_name: &str, data: &str) {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegSetKeyValueW(
            hkey: isize,
            sub_key: *const u16,
            value: *const u16,
            dw_type: u32,
            pv_data: *const std::ffi::c_void,
            cb_data: u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as isize;
    const REG_SZ: u32 = 1;
    let sub: Vec<u16> = sub_key.encode_utf16().chain(Some(0)).collect();
    let val: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
    let wide: Vec<u16> = data.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            REG_SZ,
            wide.as_ptr().cast(),
            (wide.len() * 2) as u32,
        );
    }
}

fn extract_exe_parent_from_command(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let exe_str = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split_once('"')?.0
    } else if let Some(idx) = trimmed.to_ascii_lowercase().find(".exe") {
        &trimmed[..idx + 4]
    } else {
        trimmed
    };
    let path = Path::new(exe_str.trim());
    path.parent().map(Path::to_path_buf)
}

#[cfg(target_os = "windows")]
fn detect_running_install_dir() -> Option<PathBuf> {
    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Process32FirstW(snapshot: isize, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: isize, entry: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(
            process: isize,
            flags: u32,
            name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const INVALID_HANDLE_VALUE: isize = -1;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap == 0 {
            return None;
        }
        let mut entry = std::mem::zeroed::<ProcessEntry32W>();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            let end = entry
                .sz_exe_file
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.sz_exe_file.len());
            let name = String::from_utf16_lossy(&entry.sz_exe_file[..end]).to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "jiaolongcontrol-forge.exe"
                    | "jiaolongcontrol-rust-gpui.exe"
                    | "jiaolong-control-forge.exe"
            ) {
                let proc_handle =
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32_process_id);
                if proc_handle != 0 {
                    let mut buf = vec![0u16; 1024];
                    let mut len = buf.len() as u32;
                    let got =
                        QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut len);
                    CloseHandle(proc_handle);
                    if got != 0 && len > 0 {
                        let exe_path = String::from_utf16_lossy(&buf[..len as usize]);
                        if let Some(dir) = Path::new(&exe_path).parent() {
                            if has_existing_install(dir) {
                                CloseHandle(snap);
                                return Some(dir.to_path_buf());
                            }
                        }
                    }
                }
            }
            ok = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
    }
    None
}

fn detect_default_install_dir() -> PathBuf {
    // 1) Remembered installer path from previous installs
    #[cfg(target_os = "windows")]
    if let Some(saved) = reg_read_hkcu_string(INSTALL_REG_SUBKEY, INSTALL_REG_VALUE) {
        let dir = PathBuf::from(saved);
        if has_existing_install(&dir) {
            return dir;
        }
    }

    // 2) Live running instance path (works regardless of where the user installed it)
    #[cfg(target_os = "windows")]
    if let Some(running_dir) = detect_running_install_dir() {
        return running_dir;
    }

    // 3) Autostart registry command path (parses quoted paths with spaces cleanly)
    #[cfg(target_os = "windows")]
    for name in AUTOSTART_NAMES {
        if let Some(cmd) = reg_read_hkcu_string(AUTOSTART_REG_SUBKEY, name) {
            if let Some(dir) = extract_exe_parent_from_command(&cmd) {
                if has_existing_install(&dir) {
                    return dir;
                }
            }
        }
    }

    // 4) Well-known installation locations (both spaced and non-spaced names)
    let pf_root = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    let local_root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| pf_root.clone())
        .join("Programs");
    let candidates = [
        pf_root.join("JiaoLong Control-Forge"),
        pf_root.join("JiaoLongControl-Forge"),
        local_root.join("JiaoLong Control-Forge"),
        local_root.join("JiaoLongControl-Forge"),
        pf_root.join("JiaoLongControl"),
    ];
    for candidate in &candidates {
        if has_existing_install(candidate) {
            return candidate.clone();
        }
    }

    // Default fresh install directory
    pf_root.join("JiaoLong Control-Forge")
}

fn has_existing_install(dir: &Path) -> bool {
    dir.join("JiaoLongControl-Forge.exe").is_file()
        || dir.join("JiaoLongControl-Rust-GPUI.exe").is_file()
        || dir.join("jiaolong-control-forge.exe").is_file()
}

fn detect_running_targets() -> (Vec<String>, Vec<String>) {
    let mut procs = Vec::new();
    let mut services = Vec::new();

    if let Ok(output) = bg_cmd("tasklist").args(["/FO", "CSV", "/NH"]).output() {
        let text = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
        for name in TARGET_PROCESSES {
            let needle = format!("\"{}.exe\"", name.to_ascii_lowercase());
            if text.contains(&needle) {
                procs.push(format!("{name}.exe"));
            }
        }
    }

    for svc in TARGET_SERVICES {
        if let Ok(output) = bg_cmd("sc").args(["query", svc]).output() {
            let text = String::from_utf8_lossy(&output.stdout).to_ascii_uppercase();
            if output.status.success()
                && (text.contains("RUNNING") || text.contains("STOP_PENDING"))
            {
                services.push((*svc).to_owned());
            }
        }
    }
    (procs, services)
}

fn stop_targets(kill_procs: &[String], stop_svcs: &[String]) {
    for name in kill_procs {
        let _ = bg_cmd("taskkill").args(["/F", "/IM", name, "/T"]).output();
    }
    for svc in stop_svcs {
        let _ = bg_cmd("sc").args(["stop", svc]).output();
    }
    // A kernel driver .sys stays locked until SCM reports the service as
    // STOPPED; wait instead of racing tar against the service manager.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    for svc in stop_svcs {
        loop {
            let stopped = bg_cmd("sc")
                .args(["query", svc])
                .output()
                .map(|output| {
                    String::from_utf8_lossy(&output.stdout)
                        .to_ascii_uppercase()
                        .contains("STOPPED")
                })
                .unwrap_or(true);
            if stopped || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
    if !kill_procs.is_empty() || !stop_svcs.is_empty() {
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
}

fn nudge_running_targets() {
    for name in TARGET_PROCESSES {
        let exe_name = format!("{name}.exe");
        let _ = bg_cmd("taskkill").args(["/F", "/IM", &exe_name]).output();
    }
    for svc in TARGET_SERVICES {
        let _ = bg_cmd("sc").args(["stop", svc]).output();
    }
}

/// Stale copies of the kernel driver and the main executable stay locked
/// while the service / app runs, which made tar fail with "Can't unlink
/// already-existing object. Permission denied". Remove them up front,
/// nudging the conflicting targets between retries, so extraction starts
/// from a clean slate and failures carry an actionable message.
fn unlock_stale_files(target_dir: &Path) -> Result<(), String> {
    const CANDIDATES: [&str; 3] = [
        "JiaoLongControl-Forge.exe",
        r"Drivers\Blding\JiaoLongDriver64.sys",
        r"Drivers\Blding\JiaoLongDriver64.dll",
    ];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    for rel in CANDIDATES {
        let path = target_dir.join(rel);
        let mut last_err: Option<std::io::Error> = None;
        while path.is_file() {
            match fs::remove_file(&path) {
                Ok(()) => {
                    last_err = None;
                    break;
                }
                Err(err) => {
                    last_err = Some(err);
                    if std::time::Instant::now() >= deadline {
                        break;
                    }
                    nudge_running_targets();
                    std::thread::sleep(std::time::Duration::from_millis(700));
                }
            }
        }
        if let Some(err) = last_err {
            if path.is_file() {
                return Err(format!(
                    "文件仍被占用，无法覆盖：{}\n{err}\n请先关闭控制中心后重试；若反复出现，请重启电脑后再运行安装器。",
                    path.display()
                ));
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn is_elevated() -> bool {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn IsUserAnAdmin() -> i32;
    }
    unsafe { IsUserAnAdmin() != 0 }
}

#[cfg(not(target_os = "windows"))]
fn is_elevated() -> bool {
    true
}

/// Relaunch self through UAC; returns true when the elevated copy took over.
#[cfg(target_os = "windows")]
fn try_relaunch_elevated() -> bool {
    use std::os::windows::ffi::OsStrExt;
    let Some(exe) = std::env::current_exe().ok() else {
        return false;
    };
    let exe_wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let verb: Vec<u16> = "runas".encode_utf16().chain(Some(0)).collect();
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }
    let result = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            exe_wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    result > 32
}

fn create_shortcut(target_exe: &Path, work_dir: &Path) {
    let exe_str = target_exe.display().to_string().replace('\'', "''");
    let dir_str = work_dir.display().to_string().replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
$desktop = [Environment]::GetFolderPath('Desktop'); \
$programs = [Environment]::GetFolderPath('Programs'); \
foreach ($folder in @($desktop, $programs)) {{ \
  $lnk = $ws.CreateShortcut((Join-Path $folder 'JiaoLong Control-Forge.lnk')); \
  $lnk.TargetPath = '{exe_str}'; \
  $lnk.WorkingDirectory = '{dir_str}'; \
  $lnk.IconLocation = '{exe_str},0'; \
  $lnk.Save() \
}}"
    );
    let _ = bg_cmd("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output();
}

#[cfg(target_os = "windows")]
fn win32_hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

fn apply_window_icon(window: &Window, ico_path: &Path) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        if !ico_path.is_file() {
            return;
        }
        let Some(hwnd) = win32_hwnd(window) else {
            return;
        };
        let wide: Vec<u16> = ico_path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn LoadImageW(
                    hinst: isize,
                    name: *const u16,
                    kind: u32,
                    cx: i32,
                    cy: i32,
                    load: u32,
                ) -> isize;
                fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
            }
            let big = LoadImageW(0, wide.as_ptr(), 1, 256, 256, 0x0010);
            let small = LoadImageW(0, wide.as_ptr(), 1, 32, 32, 0x0010);
            if big != 0 {
                SendMessageW(hwnd, 0x0080, 1, big);
            }
            if small != 0 {
                SendMessageW(hwnd, 0x0080, 0, small);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, ico_path);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InstallState {
    Idle,
    Installing,
    Done,
    Failed,
}

struct InstallerApp {
    bg_path: PathBuf,
    install_dir: PathBuf,
    running_procs: Vec<String>,
    running_services: Vec<String>,
    stop_running: bool,
    not_elevated: bool,
    overwrite_existing: bool,
    create_shortcuts: bool,
    picking_dir: bool,
    state: InstallState,
    progress: f32,
    status_text: String,
    installed_exe: Option<PathBuf>,
}

impl InstallerApp {
    fn new() -> Self {
        let (bg_path, _) = ensure_installer_assets();
        let install_dir = detect_default_install_dir();
        let (running_procs, running_services) = detect_running_targets();
        let has_conflict = !running_procs.is_empty() || !running_services.is_empty();
        let existing = has_existing_install(&install_dir);
        Self {
            bg_path,
            install_dir,
            running_procs,
            running_services,
            stop_running: has_conflict,
            not_elevated: !is_elevated(),
            overwrite_existing: existing,
            create_shortcuts: true,
            picking_dir: false,
            state: InstallState::Idle,
            progress: 0.0,
            status_text: String::new(),
            installed_exe: None,
        }
    }

    fn rescan(&mut self, cx: &mut Context<Self>) {
        if !has_existing_install(&self.install_dir) {
            self.install_dir = detect_default_install_dir();
        }
        let (procs, services) = detect_running_targets();
        let has_conflict = !procs.is_empty() || !services.is_empty();
        self.running_procs = procs;
        self.running_services = services;
        self.stop_running = has_conflict;
        self.overwrite_existing = has_existing_install(&self.install_dir);
        cx.notify();
    }

    fn pick_dir(&mut self, cx: &mut Context<Self>) {
        if self.picking_dir || self.state == InstallState::Installing {
            return;
        }
        self.picking_dir = true;
        let current = self.install_dir.display().to_string().replace('\'', "''");
        let hwnd = unsafe {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn GetForegroundWindow() -> isize;
            }
            GetForegroundWindow()
        };
        let script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
Add-Type -AssemblyName System.Windows.Forms; \
Add-Type -ReferencedAssemblies ([System.Windows.Forms.Form].Assembly.Location) -TypeDefinition 'using System; using System.Windows.Forms; public sealed class InstOwner : IWin32Window {{ private readonly IntPtr h; public IntPtr Handle {{ get {{ return h; }} }} public InstOwner(IntPtr v) {{ h = v; }} }}'; \
$o = [InstOwner]::new([IntPtr]::new({hwnd})); \
$d = New-Object System.Windows.Forms.FolderBrowserDialog; \
$d.SelectedPath = '{current}'; \
if ($d.ShowDialog($o) -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Write($d.SelectedPath) }}"
        );
        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let out = bg_cmd("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", &script])
                .output();
            let _ = tx.send(out);
        });
        cx.spawn(async move |this, cx| {
            let res = rx.await;
            let _ = this.update(cx, |this, cx| {
                this.picking_dir = false;
                if let Ok(Ok(out)) = res {
                    if out.status.success() {
                        let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                        if !path.is_empty() {
                            this.install_dir = PathBuf::from(path);
                            this.overwrite_existing = has_existing_install(&this.install_dir);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_install(&mut self, cx: &mut Context<Self>) {
        if self.state == InstallState::Installing {
            return;
        }
        let target_dir = self.install_dir.clone();
        let existing = has_existing_install(&target_dir);
        if existing && !self.overwrite_existing {
            self.state = InstallState::Failed;
            self.status_text = "目标目录已存在旧版本，请勾选「覆盖安装」或更换目录。".into();
            cx.notify();
            return;
        }
        let stop_running = self.stop_running;
        let procs = self.running_procs.clone();
        let services = self.running_services.clone();
        let make_shortcuts = self.create_shortcuts;

        self.state = InstallState::Installing;
        self.progress = 0.15;
        self.status_text = if stop_running && (!procs.is_empty() || !services.is_empty()) {
            "正在结束运行中的进程与服务…".into()
        } else {
            "正在准备安装目录…".into()
        };
        cx.notify();

        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let result: Result<PathBuf, String> = (|| {
                if stop_running && (!procs.is_empty() || !services.is_empty()) {
                    stop_targets(&procs, &services);
                }
                fs::create_dir_all(&target_dir).map_err(|e| {
                    format!("无法创建安装目录：{e}（如安装在 Program Files 请以管理员运行）")
                })?;
                unlock_stale_files(&target_dir)?;

                let temp_zip = asset_dir().join("payload.zip");
                fs::write(&temp_zip, PAYLOAD_ZIP)
                    .map_err(|e| format!("写入安装包缓存失败：{e}"))?;

                let extract = bg_cmd("tar.exe")
                    .args([
                        "-xf",
                        &temp_zip.display().to_string(),
                        "-C",
                        &target_dir.display().to_string(),
                    ])
                    .output()
                    .map_err(|e| format!("解压失败：{e}"))?;
                let _ = fs::remove_file(&temp_zip);

                if !extract.status.success() {
                    let err = String::from_utf8_lossy(&extract.stderr).trim().to_owned();
                    return Err(if err.is_empty() {
                        "解压失败，请检查文件是否仍被占用。".into()
                    } else {
                        format!("解压失败：{err}")
                    });
                }

                let exe_path = target_dir.join("JiaoLongControl-Forge.exe");
                if !exe_path.is_file() {
                    return Err("安装完成但未找到主程序文件。".into());
                }
                // Remove legacy executable names when upgrading older preview / C#-bridge installs.
                for legacy in ["JiaoLongControl-Rust-GPUI.exe", "JiaoLongSensorBridge.exe"] {
                    let legacy_exe = target_dir.join(legacy);
                    if legacy_exe.is_file() {
                        let _ = fs::remove_file(&legacy_exe);
                    }
                }
                #[cfg(target_os = "windows")]
                reg_write_hkcu_string(
                    INSTALL_REG_SUBKEY,
                    INSTALL_REG_VALUE,
                    &target_dir.display().to_string(),
                );
                if make_shortcuts {
                    create_shortcut(&exe_path, &target_dir);
                }
                Ok(exe_path)
            })();
            let _ = tx.send(result);
        });

        cx.spawn(async move |this, cx| {
            let res = rx.await.unwrap_or_else(|_| Err("安装任务意外中断".into()));
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(exe) => {
                        this.state = InstallState::Done;
                        this.progress = 1.0;
                        this.installed_exe = Some(exe);
                        this.running_procs.clear();
                        this.running_services.clear();
                        this.status_text = if existing {
                            "覆盖安装完成，已保留原有配置。".into()
                        } else {
                            "安装完成。".into()
                        };
                    }
                    Err(err) => {
                        this.state = InstallState::Failed;
                        this.progress = 0.0;
                        this.status_text = err;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn launch_and_close(&self, window: &mut Window) {
        if let Some(exe) = self.installed_exe.as_ref() {
            let work_dir = exe.parent().unwrap_or_else(|| Path::new("."));
            let _ = Command::new(exe).current_dir(work_dir).spawn();
        }
        window.remove_window();
    }

    fn toggle_switch(&self, on: bool) -> Div {
        div()
            .w(px(36.))
            .h(px(20.))
            .rounded_full()
            .p(px(2.))
            .bg(if on { rgb(0x2F86CE) } else { rgb(0x2A303C) })
            .flex()
            .items_center()
            .when(on, |d| d.justify_end())
            .child(div().size(px(16.)).rounded_full().bg(rgb(0xFFFFFF)))
    }
}

impl Render for InstallerApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let accent = rgb(0x2F86CE);
        let text = rgb(0xF5F7FA);
        let muted = rgb(0x9BA5B6);
        let border = rgba(0x3A455888);
        let card_bg = rgba(0x0B0E14CC);
        let has_conflict = !self.running_procs.is_empty() || !self.running_services.is_empty();
        let conflict_summary = if has_conflict {
            let mut items = self.running_procs.clone();
            items.extend(self.running_services.iter().map(|s| format!("服务:{s}")));
            format!("检测到运行中：{}", items.join("、"))
        } else {
            "当前无冲突进程或服务".to_owned()
        };
        let is_installing = self.state == InstallState::Installing;
        let is_done = self.state == InstallState::Done;
        let is_overwrite = has_existing_install(&self.install_dir);

        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(0x050608))
            .text_color(text)
            .text_sm()
            // Pure black katana wallpaper background
            .child(
                div().absolute().inset_0().child(
                    img(self.bg_path.clone())
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(0.68),
                ),
            )
            // Soft dark scrim for crisp button & text visibility
            .child(div().absolute().inset_0().bg(rgba(0x05060A7A)))
            // Main layout
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    // Title bar
                    .child(
                        div()
                            .h(px(46.))
                            .px_4()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .window_control_area(WindowControlArea::Drag)
                                    .flex_1()
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(logo_vector::dragon_logo(28.))
                                    .child(
                                        div().font_weight(FontWeight::SEMIBOLD).child(format!(
                                            "JiaoLong Control-Forge v{APP_VERSION}"
                                        )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .id("inst-min")
                                            .w(px(32.))
                                            .h(px(28.))
                                            .rounded(px(6.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|d| d.bg(rgba(0xFFFFFF18)))
                                            .on_click(|_, window, _| window.minimize_window())
                                            .child("—"),
                                    )
                                    .child(
                                        div()
                                            .id("inst-close")
                                            .w(px(32.))
                                            .h(px(28.))
                                            .rounded(px(6.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|d| d.bg(rgb(0xB84545)))
                                            .on_click(|_, window, _| window.remove_window())
                                            .child("×"),
                                    ),
                            ),
                    )
                    // Minimal content card
                    .child(
                        div()
                            .flex_1()
                            .px_5()
                            .pb_5()
                            .flex()
                            .flex_col()
                            .justify_end()
                            .gap_3()
                            .child(
                                div()
                                    .p_4()
                                    .rounded(px(14.))
                                    .bg(card_bg)
                                    .border_1()
                                    .border_color(border)
                                    .flex()
                                    .flex_col()
                                    .gap_3()
                                    // Install directory selector
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .px_3()
                                                    .py_2()
                                                    .rounded(px(9.))
                                                    .bg(rgba(0x05070BD9))
                                                    .border_1()
                                                    .border_color(border)
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .text_xs()
                                                    .child(self.install_dir.display().to_string()),
                                            )
                                            .child(
                                                div()
                                                    .id("inst-browse")
                                                    .px_3()
                                                    .py_2()
                                                    .rounded(px(9.))
                                                    .bg(rgba(0x161B24E6))
                                                    .border_1()
                                                    .border_color(border)
                                                    .text_xs()
                                                    .cursor_pointer()
                                                    .hover(|d| d.border_color(accent))
                                                    .when(is_installing, |d| d.opacity(0.5))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.pick_dir(cx)
                                                    }))
                                                    .child("浏览"),
                                            )
                                            .child(
                                                div()
                                                    .id("inst-rescan")
                                                    .px_3()
                                                    .py_2()
                                                    .rounded(px(9.))
                                                    .bg(rgba(0x161B24E6))
                                                    .border_1()
                                                    .border_color(border)
                                                    .text_xs()
                                                    .cursor_pointer()
                                                    .hover(|d| d.border_color(accent))
                                                    .when(is_installing, |d| d.opacity(0.5))
                                                    .on_click(
                                                        cx.listener(|this, _, _, cx| {
                                                            this.rescan(cx)
                                                        }),
                                                    )
                                                    .child("重检"),
                                            ),
                                    )
                                    // Running process/service indicator
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .px_3()
                                            .py_2()
                                            .rounded(px(9.))
                                            .bg(if has_conflict {
                                                rgba(0xF59E0B1F)
                                            } else {
                                                rgba(0x22C55E1A)
                                            })
                                            .border_1()
                                            .border_color(if has_conflict {
                                                rgba(0xF59E0B88)
                                            } else {
                                                rgba(0x22C55E66)
                                            })
                                            .child(div().size(px(7.)).rounded_full().bg(
                                                if has_conflict {
                                                    rgb(0xF59E0B)
                                                } else {
                                                    rgb(0x22C55E)
                                                },
                                            ))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .line_clamp(1)
                                                    .text_ellipsis()
                                                    .child(conflict_summary),
                                            ),
                                    )
                                    // Administrator hint when running without elevation
                                    .when(self.not_elevated, |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .px_3()
                                                .py_2()
                                                .rounded(px(9.))
                                                .bg(rgba(0xEF44441F))
                                                .border_1()
                                                .border_color(rgba(0xEF444488))
                                                .child(
                                                    div().size(px(7.)).rounded_full().bg(rgb(0xEF4444)),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .line_clamp(2)
                                                        .child(
                                                            "未以管理员身份运行：停止驱动服务与覆盖受保护文件可能失败。请关闭本窗口，右键安装器选择「以管理员身份运行」。",
                                                        ),
                                                ),
                                        )
                                    })
                                    // Toggle options (no fluff)
                                    .child(
                                        div()
                                            .grid()
                                            .grid_cols(2)
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id("inst-toggle-stop")
                                                    .px_3()
                                                    .py_2()
                                                    .rounded(px(9.))
                                                    .bg(rgba(0x0D1118D9))
                                                    .border_1()
                                                    .border_color(border)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .cursor_pointer()
                                                    .text_xs()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.stop_running = !this.stop_running;
                                                        cx.notify();
                                                    }))
                                                    .child("结束运行中的进程和服务")
                                                    .child(self.toggle_switch(self.stop_running)),
                                            )
                                            .child(
                                                div()
                                                    .id("inst-toggle-overwrite")
                                                    .px_3()
                                                    .py_2()
                                                    .rounded(px(9.))
                                                    .bg(rgba(0x0D1118D9))
                                                    .border_1()
                                                    .border_color(border)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .cursor_pointer()
                                                    .text_xs()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.overwrite_existing =
                                                            !this.overwrite_existing;
                                                        cx.notify();
                                                    }))
                                                    .child("替换覆盖安装")
                                                    .child(
                                                        self.toggle_switch(self.overwrite_existing),
                                                    ),
                                            ),
                                    )
                                    // Progress + action bar
                                    .when(!self.status_text.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(
                                                            if self.state == InstallState::Failed {
                                                                rgb(0xF87171)
                                                            } else if is_done {
                                                                rgb(0x4ADE80)
                                                            } else {
                                                                muted
                                                            },
                                                        )
                                                        .child(self.status_text.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .h(px(4.))
                                                        .rounded_full()
                                                        .bg(rgba(0xFFFFFF18))
                                                        .overflow_hidden()
                                                        .child(
                                                            div()
                                                                .h_full()
                                                                .w(gpui::relative(
                                                                    self.progress.clamp(0.0, 1.0),
                                                                ))
                                                                .bg(if is_done {
                                                                    rgb(0x22C55E)
                                                                } else {
                                                                    accent
                                                                }),
                                                        ),
                                                ),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id("inst-toggle-shortcut")
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .cursor_pointer()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.create_shortcuts =
                                                            !this.create_shortcuts;
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        self.toggle_switch(self.create_shortcuts),
                                                    )
                                                    .child("创建桌面与开始菜单快捷方式"),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .id("inst-cancel")
                                                            .px_4()
                                                            .py_2()
                                                            .rounded(px(9.))
                                                            .bg(rgba(0x161B24E6))
                                                            .border_1()
                                                            .border_color(border)
                                                            .cursor_pointer()
                                                            .hover(|d| d.bg(rgba(0x232B38E6)))
                                                            .on_click(|_, window, _| {
                                                                window.remove_window()
                                                            })
                                                            .child(if is_done {
                                                                "关闭"
                                                            } else {
                                                                "取消"
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("inst-primary")
                                                            .px_5()
                                                            .py_2()
                                                            .rounded(px(9.))
                                                            .bg(accent)
                                                            .text_color(rgb(0xFFFFFF))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .cursor_pointer()
                                                            .hover(|d| d.opacity(0.9))
                                                            .when(is_installing, |d| d.opacity(0.5))
                                                            .on_click(cx.listener(
                                                                move |this, _, window, cx| {
                                                                    if this.state
                                                                        == InstallState::Done
                                                                    {
                                                                        this.launch_and_close(
                                                                            window,
                                                                        );
                                                                    } else {
                                                                        this.start_install(cx);
                                                                    }
                                                                },
                                                            ))
                                                            .child(if is_installing {
                                                                "安装中…"
                                                            } else if is_done {
                                                                "立即启动"
                                                            } else if is_overwrite {
                                                                "覆盖安装"
                                                            } else {
                                                                "安装"
                                                            }),
                                                    ),
                                            ),
                                    ),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_install_dir_from_quoted_and_unquoted_autostart_commands() {
        let quoted =
            r#""C:\Program Files\JiaoLong Control-Forge\JiaoLongControl-Forge.exe" --boot"#;
        assert_eq!(
            extract_exe_parent_from_command(quoted),
            Some(PathBuf::from(r"C:\Program Files\JiaoLong Control-Forge"))
        );
        let unquoted = r#"C:\Tools\JiaoLongControl-Forge.exe --extreme-performance"#;
        assert_eq!(
            extract_exe_parent_from_command(unquoted),
            Some(PathBuf::from(r"C:\Tools"))
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn detects_existing_program_files_install_dir() {
        let detected = detect_default_install_dir();
        eprintln!("Detected install dir: {}", detected.display());
        let expected = PathBuf::from(r"C:\Program Files\JiaoLong Control-Forge");
        if has_existing_install(&expected) {
            assert_eq!(detected, expected);
        }
    }
}

fn main() {
    #[cfg(target_os = "windows")]
    {
        if !is_elevated() && try_relaunch_elevated() {
            // Hand over to the elevated copy started through UAC.
            return;
        }
    }
    let (_, ico_path) = ensure_installer_assets();
    application().run(move |cx: &mut App| {
        cx.set_app_identity(
            "JiaoLong.ControlForge.Installer",
            "JiaoLong Control-Forge 安装器",
        );
        let bounds = Bounds::centered(None, Size::new(px(660.0), px(430.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                show: true,
                focus: true,
                is_resizable: false,
                is_minimizable: true,
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title(&format!("JiaoLong Control-Forge v{APP_VERSION} 安装器"));
                apply_window_icon(window, &ico_path);
                cx.new(|_| InstallerApp::new())
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
