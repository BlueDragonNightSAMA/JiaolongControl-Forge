//! 轻量诊断日志与文件夹打开工具。
//!
//! 日志写入 exe 同级的 `logs/` 目录（`diagnostic.log`、`panic.log`），
//! 供用户反馈问题时直接打包发送；不引入额外依赖。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn logs_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("logs")
}

pub fn logs_dir_display() -> String {
    logs_dir().display().to_string()
}

fn timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}", now.as_secs(), now.subsec_millis())
}

fn append_text(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(text.as_bytes());
        let _ = file.flush();
    }
}

/// 追加一条诊断日志（线程安全，立即落盘）。
pub fn log_line(scope: &str, message: &str) {
    let _guard = LOG_LOCK.lock();
    let line = format!(
        "[{}][{}] {}\n",
        timestamp(),
        scope,
        message.replace(['\r', '\n'], " ")
    );
    append_text(&logs_dir().join("diagnostic.log"), &line);
}

/// 安装 panic 钩子：把 panic 消息、位置与回溯写入 `logs/panic.log`，再交给默认钩子。
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|text| (*text).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".to_owned());
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_else(|| "unknown location".to_owned());
        let backtrace = std::backtrace::Backtrace::force_capture();
        let text = format!(
            "[{}] PANIC {}\n  at {}\n  backtrace:\n{}\n\n",
            timestamp(),
            payload.replace(['\r', '\n'], " "),
            location,
            backtrace
        );
        // 不使用 LOG_LOCK：panic 可能发生在持锁期间，避免钩子内死锁。
        append_text(&logs_dir().join("panic.log"), &text);
        default_hook(info);
    }));
}

/// 导出白名单 EC 只读证据快照到 `logs/ec-snapshot.txt`（只追加，不覆盖历史）。
/// 仅复用电池模块的 0x92 只读事务，不触发任何 EC 写入。
pub fn export_ec_readonly_snapshot() -> Result<PathBuf, String> {
    let text = crate::modules::battery::readonly_snapshot_text()?;
    let path = logs_dir().join("ec-snapshot.txt");
    let entry = format!("[{}] EC 只读证据快照\n{}\n\n", timestamp(), text);
    append_text(&path, &entry);
    log_line("diag", &format!("已导出 EC 只读快照：{}", path.display()));
    Ok(path)
}

pub fn open_log_dir() {
    let dir = logs_dir();
    if let Err(error) = fs::create_dir_all(&dir) {
        log_line("diag", &format!("创建日志目录失败：{error}"));
    }
    open_folder(&dir);
}

/// 在后台线程用系统 Shell 打开文件夹（兼容管理员权限进程；失败时回退 explorer.exe）。
pub fn open_folder(path: &Path) {
    let path = path.to_path_buf();
    std::thread::spawn(move || open_folder_blocking(&path));
}

#[cfg(target_os = "windows")]
fn open_folder_blocking(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> isize;
    }
    let file = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<u16>>();
    let verb = "open"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect::<Vec<u16>>();
    let result = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if result > 32 {
        return;
    }
    log_line(
        "diag",
        &format!("ShellExecuteW 打开文件夹失败（code={result}），回退 explorer.exe：{}", path.display()),
    );
    let explorer = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:/Windows"))
        .join("explorer.exe");
    let program = if explorer.is_file() {
        explorer
    } else {
        PathBuf::from("explorer.exe")
    };
    let _ = crate::modules::background_command(program).arg(path).spawn();
}

#[cfg(not(target_os = "windows"))]
fn open_folder_blocking(path: &Path) {
    log_line("diag", &format!("当前平台不支持自动打开文件夹：{}", path.display()));
}
