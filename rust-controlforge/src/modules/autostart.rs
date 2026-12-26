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
        let task_run = format!("\"{}\" --boot", exe.display());
        let output = crate::modules::background_command("schtasks")
            .args([
                "/Create", "/TN", TASK_NAME, "/SC", "ONLOGON", "/DELAY", "0000:10", "/RL",
                "HIGHEST", "/F", "/TR", &task_run,
            ])
            .output()
            .map_err(|error| format!("无法创建开机任务: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(command_error("创建开机任务失败", &output))
        }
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
