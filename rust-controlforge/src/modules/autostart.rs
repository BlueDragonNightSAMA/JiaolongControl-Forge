use std::path::Path;

const TASK_NAME: &str = "JiaoLongControl";

pub fn is_enabled() -> bool {
    crate::modules::background_command("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        register_task(&exe)
    } else {
        let output = crate::modules::background_command("schtasks")
            .args(["/Delete", "/TN", TASK_NAME, "/F"])
            .output()
            .map_err(|error| format!("无法删除开机任务: {error}"))?;
        if output.status.success() || output.status.code() == Some(1) {
            Ok(())
        } else {
            Err(command_error("删除开机任务失败", &output))
        }
    }
}

/// Sync an existing autostart task when exe path changed or older task lacks
/// resident settings (`ExecutionTimeLimit=PT0S`, battery flags, `UserId`).
/// Never creates a task if autostart is currently disabled.
pub fn sync_if_enabled() {
    let Ok(output) = crate::modules::background_command("schtasks")
        .args(["/Query", "/TN", TASK_NAME, "/XML"])
        .output()
    else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let xml = decode_schtasks_output(&output.stdout);
    if task_is_stale(&xml, &exe) {
        let _ = register_task(&exe);
    }
}

fn current_user_id() -> Option<String> {
    let user = std::env::var("USERNAME").ok()?;
    let user = user.trim();
    if user.is_empty() {
        return None;
    }
    let domain = std::env::var("USERDOMAIN").ok();
    let domain = domain.as_deref().map(str::trim).unwrap_or("");
    if domain.is_empty() {
        Some(user.to_owned())
    } else {
        Some(format!("{domain}\\{user}"))
    }
}

fn register_task(exe: &Path) -> Result<(), String> {
    let work_dir = exe
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let exe_str = exe.to_string_lossy();
    let user_id = current_user_id();
    let xml = build_task_xml(&exe_str, &work_dir, user_id.as_deref());
    let temp_path = std::env::temp_dir().join(format!(
        "jiaolong-autostart-{}.xml",
        std::process::id()
    ));
    let mut bytes = Vec::with_capacity(2 + xml.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&temp_path, &bytes)
        .map_err(|error| format!("无法写入开机任务配置: {error}"))?;
    let xml_arg = temp_path.to_string_lossy().into_owned();
    let output = crate::modules::background_command("schtasks")
        .args(["/Create", "/TN", TASK_NAME, "/XML", &xml_arg, "/F"])
        .output();
    let _ = std::fs::remove_file(&temp_path);
    let output = output.map_err(|error| format!("无法创建开机任务: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(command_error("创建开机任务失败", &output))
    }
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn xml_unescape(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn build_task_xml(exe_path: &str, work_dir: &str, user_id: Option<&str>) -> String {
    let exe_esc = xml_escape(exe_path);
    let work_dir_xml = if work_dir.is_empty() {
        String::new()
    } else {
        format!(
            "\n      <WorkingDirectory>{}</WorkingDirectory>",
            xml_escape(work_dir)
        )
    };
    let user_xml = user_id
        .map(|id| format!("\n      <UserId>{}</UserId>", xml_escape(id)))
        .unwrap_or_default();
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>JiaoLongControl-Forge AutoStart</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>{user_xml}
      <Delay>PT10S</Delay>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">{user_xml}
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe_esc}</Command>
      <Arguments>--boot</Arguments>{work_dir_xml}
    </Exec>
  </Actions>
</Task>"#
    )
}

fn extract_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim())
}

fn task_is_stale(xml: &str, current_exe: &Path) -> bool {
    let current = current_exe.to_string_lossy();
    let cmd_matches = extract_tag(xml, "Command")
        .map(|raw| xml_unescape(raw).trim_matches('"').eq_ignore_ascii_case(&current))
        .unwrap_or(false);
    if !cmd_matches {
        return true;
    }
    let has_unlimited_time = extract_tag(xml, "ExecutionTimeLimit")
        .map(|v| v.eq_ignore_ascii_case("PT0S"))
        .unwrap_or(false);
    let battery_ok = extract_tag(xml, "DisallowStartIfOnBatteries")
        .map(|v| v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
        && extract_tag(xml, "StopIfGoingOnBatteries")
            .map(|v| v.eq_ignore_ascii_case("false"))
            .unwrap_or(false);
    let has_trigger_user = extract_tag(xml, "LogonTrigger")
        .and_then(|block| extract_tag(block, "UserId"))
        .map(|v| !v.is_empty())
        .unwrap_or(false);
    !(has_unlimited_time && battery_ok && has_trigger_user)
}

fn decode_schtasks_output(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]));
        return char::decode_utf16(units)
            .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn command_error(prefix: &str, output: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let detail = if stderr.is_empty() { stdout } else { stderr };
    if detail.is_empty() {
        format!("{prefix}，退出代码 {:?}", output.status.code())
    } else {
        format!("{prefix}: {detail}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_task_xml_with_resident_settings_and_escaping() {
        let xml = build_task_xml(
            r"C:\Program Files\JiaoLong & Co\JiaoLongControl-Forge.exe",
            r"C:\Program Files\JiaoLong & Co",
            Some(r"PC\User"),
        );
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(xml.contains("<StartWhenAvailable>true</StartWhenAvailable>"));
        assert!(xml.contains("<StopOnIdleEnd>false</StopOnIdleEnd>"));
        assert!(xml.contains("<Command>C:\\Program Files\\JiaoLong &amp; Co\\JiaoLongControl-Forge.exe</Command>"));
        assert!(!task_is_stale(
            &xml,
            Path::new(r"C:\Program Files\JiaoLong & Co\JiaoLongControl-Forge.exe")
        ));
    }

    #[test]
    fn detects_stale_autostart_task_xml() {
        let current = Path::new(r"C:\Program Files\JiaoLong Control-Forge\JiaoLongControl-Forge.exe");
        let fresh = build_task_xml(&current.to_string_lossy(), r"C:\Program Files\JiaoLong Control-Forge", Some(r"PC\User"));
        assert!(!task_is_stale(&fresh, current));

        let moved = Path::new(r"D:\Apps\JiaoLongControl-Forge.exe");
        assert!(task_is_stale(&fresh, moved));

        let legacy_72h = fresh.replace("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>", "<ExecutionTimeLimit>PT72H</ExecutionTimeLimit>");
        assert!(task_is_stale(&legacy_72h, current));

        let no_user = fresh.replace("<UserId>PC\\User</UserId>", "");
        assert!(task_is_stale(&no_user, current));
    }
}
