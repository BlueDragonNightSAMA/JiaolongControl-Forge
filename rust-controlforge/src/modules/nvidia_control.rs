pub fn device_summaries() -> Result<Vec<String>, String> {
    let output = crate::modules::background_command("nvidia-smi")
        .args([
            "--query-gpu=name,driver_version,memory.total,pci.bus_id",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .map_err(|error| format!("无法启动 nvidia-smi：{error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let devices = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if devices.is_empty() {
        Err("没有读取到 NVIDIA 设备信息".into())
    } else {
        Ok(devices)
    }
}

fn run(index: u32, args: &[&str]) -> Result<(), String> {
    let index_text = index.to_string();
    let output = crate::modules::background_command("nvidia-smi")
        .arg("-i")
        .arg(index_text)
        .args(args)
        .output()
        .map_err(|error| format!("无法启动 nvidia-smi：{error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let detail = if stderr.is_empty() { stdout } else { stderr };
        Err(if detail.is_empty() {
            format!("nvidia-smi 执行失败，退出代码 {:?}", output.status.code())
        } else {
            format!("nvidia-smi：{detail}")
        })
    }
}

pub fn lock_gpu_clock(index: u32, min_mhz: u32, max_mhz: Option<u32>) -> Result<(), String> {
    let range = max_mhz
        .map(|max| format!("{min_mhz},{max}"))
        .unwrap_or_else(|| format!("{min_mhz},"));
    run(index, &["-lgc", &range])
}

pub fn reset_gpu_clock(index: u32) -> Result<(), String> {
    run(index, &["-rgc"])
}

pub fn lock_memory_clock(index: u32, min_mhz: u32, max_mhz: Option<u32>) -> Result<(), String> {
    let range = max_mhz
        .map(|max| format!("{min_mhz},{max}"))
        .unwrap_or_else(|| format!("{min_mhz},"));
    run(index, &["-lmc", &range])
}

pub fn reset_memory_clock(index: u32) -> Result<(), String> {
    run(index, &["-rmc"])
}

pub fn reset_all(index: u32) -> Result<(), String> {
    reset_gpu_clock(index)?;
    reset_memory_clock(index)
}
