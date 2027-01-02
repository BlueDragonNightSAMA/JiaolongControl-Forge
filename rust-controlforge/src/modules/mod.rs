pub mod audio;
pub mod autostart;
pub mod battery;
pub mod diag;
pub mod fan_control;
pub mod hotkeys;
pub mod keyboard_gradient;
pub mod keyboard_hook;
pub mod media_session;
pub mod nvapi;
pub mod nvidia_control;
pub mod oem;
pub mod ryzen_smu;
pub mod system_info;
pub mod tray;
pub mod wmi;

/// Console helpers must not create a terminal when launched by the GUI subsystem.
/// Keep their normal pipes and allow native file/color dialogs to open.
pub(crate) fn background_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

#[cfg(test)]
mod tests {
    #[test]
    fn background_powershell_has_no_console_and_returns_output() {
        let output = super::background_command("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", "[Console]::Write([Console]::IsOutputRedirected); [Console]::Write((Get-Process -Id $PID).MainWindowHandle)"])
            .output().unwrap();
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout), "True0");
    }
}
