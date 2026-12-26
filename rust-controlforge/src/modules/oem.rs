//! OEM firmware interface backed by pure native Rust COM WMI (`crate::modules::wmi`).
//! Zero powershell.exe subprocesses.

/// Calls the same MICommonInterface protocol used by the original C# controllers.
pub fn set_oem_value(method_id: u8, values: &[u8]) -> Result<(), String> {
    crate::modules::wmi::mi_write(method_id, values)
}

pub fn get_oem_value(method_id: u8) -> Result<u8, String> {
    crate::modules::wmi::mi_read(method_id)
}

/// Reads FnLock (11), Touchpad (12), and Logo light (15) via the cached COM WMI session.
pub fn get_general_states() -> Result<(Option<bool>, Option<bool>, Option<bool>), String> {
    let to_bool = |res: Result<u8, String>| match res.ok() {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    };
    let fn_lock = to_bool(get_oem_value(11));
    let touchpad = to_bool(get_oem_value(12));
    let logo_light = to_bool(get_oem_value(15));
    Ok((fn_lock, touchpad, logo_light))
}

pub fn set_lock_state(method_id: u8, enabled: bool) -> Result<(), String> {
    set_oem_value(method_id, &[u8::from(enabled)])
}

pub fn tap_windows_lock_key(virtual_key: u8) -> Result<(), String> {
    if !matches!(virtual_key, 0x14 | 0x90) {
        return Err("不支持的 Windows 锁定键".into());
    }
    tap_virtual_key(virtual_key, true)
}

fn tap_virtual_key(virtual_key: u8, wait_for_queue: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    unsafe {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn keybd_event(key: u8, scan: u8, flags: u32, extra_info: usize);
        }
        keybd_event(virtual_key, 0, 0, 0);
        keybd_event(virtual_key, 0, 2, 0);
        if wait_for_queue {
            // Give the Windows input queue a moment so GetKeyState reflects the toggle.
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (virtual_key, wait_for_queue);
        Err("仅支持 Windows".into())
    }
}

pub fn set_performance_mode(mode: u8) -> Result<(), String> {
    set_oem_value(8, &[mode])
}

pub fn set_cpu_power(kind: u8, value: u8) -> Result<(), String> {
    set_oem_value(23, &[kind, value])
}

pub fn set_max_fan(enabled: bool) -> Result<(), String> {
    set_oem_value(20, &[u8::from(enabled)])
}

pub fn set_gpu_mode(mode: u8) -> Result<(), String> {
    set_oem_value(9, &[mode])
}

pub fn set_logo_light(enabled: bool) -> Result<(), String> {
    set_oem_value(15, &[u8::from(enabled)])
}

pub fn set_keyboard_color(red: u8, green: u8, blue: u8) -> Result<(), String> {
    set_oem_value(17, &[red, green, blue])
}

pub fn set_keyboard_brightness(level: u8) -> Result<(), String> {
    set_oem_value(18, &[level.min(3)])
}

pub fn send_media_command(command: &str) -> Result<(), String> {
    let vk = match command {
        "prev" => 0xB1,
        "next" => 0xB0,
        "playpause" => 0xB3,
        _ => return Err("未知媒体控制命令".into()),
    };
    tap_virtual_key(vk, false)
}

pub fn set_cpu_max_frequency(mhz: u32) -> Result<(), String> {
    run_powercfg(&format!(
        "/setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCFREQMAX {mhz}"
    ))?;
    run_powercfg(&format!(
        "/setdcvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCFREQMAX {mhz}"
    ))?;
    run_powercfg("/setactive SCHEME_CURRENT")
}

pub fn set_turbo(enabled: bool) -> Result<(), String> {
    let mode = if enabled { 2 } else { 0 };
    run_powercfg(&format!(
        "/setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PERFBOOSTMODE {mode}"
    ))?;
    run_powercfg(&format!(
        "/setdcvalueindex SCHEME_CURRENT SUB_PROCESSOR PERFBOOSTMODE {mode}"
    ))?;
    run_powercfg("/setactive SCHEME_CURRENT")
}

fn run_powercfg(arguments: &str) -> Result<(), String> {
    let output = crate::modules::background_command("powercfg")
        .args(arguments.split_whitespace())
        .output()
        .map_err(|error| format!("无法运行 powercfg: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if error.is_empty() {
            format!("powercfg {arguments} 失败")
        } else {
            format!("powercfg {arguments} 失败: {error}")
        })
    }
}

/// Lightweight in-process COM WMI reader for single OEM values (zero child processes).
#[derive(Default)]
pub struct MiValueReader;

impl MiValueReader {
    pub fn read(&mut self, method_id: u8) -> Option<u8> {
        crate::modules::wmi::mi_read(method_id).ok()
    }

    pub fn stop(&mut self) {}
}

/// Lightweight in-process COM WMI reader for OSD status (zero child processes).
#[derive(Default)]
pub struct OsdReader;

#[derive(Default, Debug, Clone, Copy)]
pub struct OsdStatus {
    pub mode: Option<u8>,
    pub fn_lock: Option<bool>,
    pub touchpad: Option<bool>,
}

impl OsdReader {
    pub fn read(&mut self) -> Option<OsdStatus> {
        let mode = crate::modules::wmi::mi_read(8).ok();
        let to_lock = |id: u8| match crate::modules::wmi::mi_read(id).ok() {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        };
        Some(OsdStatus {
            mode,
            fn_lock: to_lock(11),
            touchpad: to_lock(12),
        })
    }
}

#[cfg(test)]
#[test]
fn osd_reader_returns_status_in_process() {
    let mut reader = OsdReader::default();
    assert!(reader.read().is_some());
}
