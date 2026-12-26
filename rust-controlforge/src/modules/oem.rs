const WMI_INSTANCE: &str = r"ACPI\PNP0C14\MIFS_0";

/// Calls the same MICommonInterface protocol used by the original C# controllers.
pub fn set_oem_value(method_id: u8, values: &[u8]) -> Result<(), String> {
    let mut bytes = [0_u8; 32];
    bytes[1] = 251;
    bytes[3] = method_id;
    for (target, value) in bytes[4..].iter_mut().zip(values.iter().copied()) {
        *target = value;
    }
    invoke_mi(&bytes)
}

pub fn get_oem_value(method_id: u8) -> Result<u8, String> {
    let mut bytes = [0_u8; 32];
    bytes[1] = 250;
    bytes[3] = method_id;
    let result = invoke_mi_read(&bytes)?;
    Ok(result)
}

#[derive(Default, serde::Deserialize)]
pub struct GeneralStates {
    pub fn_lock: Option<u8>,
    pub touchpad: Option<u8>,
    pub logo_light: Option<u8>,
}

/// Reads FnLock (11), Touchpad (12), and Logo light (15) in a single WMI session.
pub fn get_general_states() -> Result<(Option<bool>, Option<bool>, Option<bool>), String> {
    let script = format!(
        "$ErrorActionPreference='Stop'; \
$mi=Get-CimInstance -Namespace root/WMI -ClassName MICommonInterface | Where-Object InstanceName -eq '{WMI_INSTANCE}' | Select-Object -First 1; \
if (-not $mi) {{ throw 'MICommonInterface device not found' }}; \
function Read-Mi([byte]$id) {{ \
  [byte[]]$data = New-Object byte[] 32; $data[1] = 250; $data[3] = $id; \
  $r = Invoke-CimMethod -InputObject $mi -MethodName MiInterface -Arguments @{{InData=$data}}; \
  if ($r.OutData -and $r.OutData.Length -ge 5) {{ return [int]$r.OutData[4] }}; \
  return $null \
}}; \
[Console]::Write((@{{ fn_lock=(Read-Mi 11); touchpad=(Read-Mi 12); logo_light=(Read-Mi 15) }} | ConvertTo-Json -Compress))"
    );
    let output = crate::modules::background_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|error| format!("无法读取设备固件状态: {error}"))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let summary = error
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("WMI 读取失败")
            .to_owned();
        return Err(summary);
    }
    let parsed: GeneralStates = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("设备状态格式错误: {error}"))?;
    let to_bool = |v: Option<u8>| match v {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    };
    Ok((
        to_bool(parsed.fn_lock),
        to_bool(parsed.touchpad),
        to_bool(parsed.logo_light),
    ))
}

pub fn set_lock_state(method_id: u8, enabled: bool) -> Result<(), String> {
    set_oem_value(method_id, &[u8::from(enabled)])
}

pub fn tap_windows_lock_key(virtual_key: u8) -> Result<(), String> {
    if !matches!(virtual_key, 0x14 | 0x90) {
        return Err("不支持的 Windows 锁定键".into());
    }
    #[cfg(target_os = "windows")]
    unsafe {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn keybd_event(key: u8, scan: u8, flags: u32, extra_info: usize);
        }
        keybd_event(virtual_key, 0, 0, 0);
        keybd_event(virtual_key, 0, 2, 0);
        // Give the Windows input queue a moment so GetKeyState reflects the toggle.
        std::thread::sleep(std::time::Duration::from_millis(25));
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Windows 锁定键只支持 Windows".into())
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
    let script = format!(
        "Add-Type @'\nusing System; using System.Runtime.InteropServices;\npublic static class JiaoLongMedia {{ [DllImport(\"user32.dll\")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra); public static void Tap() {{ keybd_event({vk}, 0, 0, UIntPtr.Zero); keybd_event({vk}, 0, 2, UIntPtr.Zero); }} }}\n'@; [JiaoLongMedia]::Tap()"
    );
    let output = crate::modules::background_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|error| format!("无法发送媒体按键: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn invoke_mi(bytes: &[u8; 32]) -> Result<(), String> {
    let data = bytes
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        "$ErrorActionPreference='Stop'; $mi=Get-CimInstance -Namespace root/WMI -ClassName MICommonInterface | Where-Object InstanceName -eq '{WMI_INSTANCE}' | Select-Object -First 1; if (-not $mi) {{ throw 'MICommonInterface device not found' }}; [byte[]]$data=@({data}); $r=Invoke-CimMethod -InputObject $mi -MethodName MiInterface -Arguments @{{InData=$data}}; if (-not $r.OutData) {{ throw 'Firmware rejected the command' }}"
    );
    let output = crate::modules::background_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|error| format!("无法调用设备固件接口: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if error.is_empty() {
            format!("设备固件接口调用失败，退出代码 {:?}", output.status.code())
        } else {
            error
        })
    }
}

fn invoke_mi_read(bytes: &[u8; 32]) -> Result<u8, String> {
    let data = bytes
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        "$ErrorActionPreference='Stop'; $mi=Get-CimInstance -Namespace root/WMI -ClassName MICommonInterface | Where-Object InstanceName -eq '{WMI_INSTANCE}' | Select-Object -First 1; if (-not $mi) {{ throw 'MICommonInterface device not found' }}; [byte[]]$data=@({data}); $r=Invoke-CimMethod -InputObject $mi -MethodName MiInterface -Arguments @{{InData=$data}}; if (-not $r.OutData -or $r.OutData.Length -lt 5) {{ throw 'Firmware returned no value' }}; [Console]::Write([int]$r.OutData[4])"
    );
    let output = crate::modules::background_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|error| format!("无法读取设备固件接口: {error}"))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if error.is_empty() {
            format!("设备固件接口读取失败，退出代码 {:?}", output.status.code())
        } else {
            error
        });
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<u8>()
        .map_err(|error| format!("设备状态格式错误: {error}"))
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

/// Reuse one WMI session for OSD state. Closing the pipe also ends the worker on app exit.
#[derive(Default)]
pub struct OsdReader {
    worker: Option<(
        std::process::Child,
        std::io::BufReader<std::process::ChildStdout>,
    )>,
}

#[derive(Default, serde::Deserialize)]
pub struct OsdStatus {
    pub mode: Option<u8>,
    pub fn_lock: Option<bool>,
    pub touchpad: Option<bool>,
}

impl OsdReader {
    pub fn read(&mut self) -> Option<OsdStatus> {
        use std::{
            io::{BufRead, Write},
            process::Stdio,
        };
        if self.worker.is_none() {
            let script = r#"
$ErrorActionPreference = 'Stop'
function Read-Mi($id) {
  try {
    [byte[]]$data = New-Object byte[] 32
    $data[1] = 250; $data[3] = $id
    $r = Invoke-CimMethod -InputObject $mi -MethodName MiInterface -Arguments @{InData=$data}
    if ($r.OutData.Length -ge 5) { return [int]$r.OutData[4] }
  } catch {}
  return $null
}
function Read-Lock($id) {
  $value = Read-Mi $id
  if ($value -in 0,1) { return [bool]$value }
  return $null
}
while ($null -ne [Console]::In.ReadLine()) {
  $result = @{}
  try {
    $mi = Get-CimInstance -Namespace root/WMI -ClassName MICommonInterface | Where-Object InstanceName -eq 'ACPI\PNP0C14\MIFS_0' | Select-Object -First 1
    if ($mi) { $result = @{ mode=(Read-Mi 8); fn_lock=(Read-Lock 11); touchpad=(Read-Lock 12) } }
  } catch {}
  [Console]::Out.WriteLine(($result | ConvertTo-Json -Compress))
  [Console]::Out.Flush()
}
"#;
            let mut child = crate::modules::background_command("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", script])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let output = std::io::BufReader::new(child.stdout.take()?);
            self.worker = Some((child, output));
        }
        let (child, output) = self.worker.as_mut()?;
        let mut line = String::new();
        if child.stdin.as_mut()?.write_all(b"read\n").is_err()
            || output.read_line(&mut line).unwrap_or(0) == 0
        {
            self.stop();
            return None;
        }
        serde_json::from_str(&line).ok()
    }
    fn stop(&mut self) {
        if let Some((mut child, _)) = self.worker.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
impl Drop for OsdReader {
    fn drop(&mut self) {
        self.stop();
    }
}
#[cfg(test)]
#[test]
fn osd_reuses_one_reader_across_polls() {
    let mut reader = OsdReader::default();
    let mut ids = Vec::new();
    for _ in 0..4 {
        assert!(
            reader.read().is_some(),
            "status reader did not return valid JSON"
        );
        ids.push(reader.worker.as_ref().unwrap().0.id());
    }
    assert!(ids.iter().all(|id| *id == ids[0]));
}
