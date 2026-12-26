use serde::Deserialize;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

#[derive(Debug, Clone, Deserialize)]
pub struct TelemetrySnapshot {
    pub cpu_usage_percent: Option<f64>,
    pub cpu_frequency_mhz: Option<f64>,
    pub cpu_temperature_c: Option<f64>,
    pub cpu_voltage_v: Option<f64>,
    #[serde(default)]
    pub cpu_package_power_watts: Option<f64>,
    pub cpu_fan_rpm: Option<f64>,
    pub gpu_fan_rpm: Option<f64>,
    pub performance_mode: Option<u8>,
    pub max_fan_enabled: Option<bool>,
    #[serde(default)]
    pub gpu_status: String,
    pub gpu_usage_percent: Option<f64>,
    pub gpu_memory_usage_percent: Option<f64>,
    pub gpu_temperature_c: Option<f64>,
    pub gpu_core_clock_mhz: Option<f64>,
    pub gpu_memory_clock_mhz: Option<f64>,
    pub gpu_power_watts: Option<f64>,
    pub gpu_fan_percent: Option<f64>,
    pub system_theme_light: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct CpuSensorSample {
    cpu_usage_percent: Option<f64>,
    cpu_frequency_mhz: Option<f64>,
    cpu_temperature_c: Option<f64>,
    cpu_voltage_v: Option<f64>,
    cpu_package_power_watts: Option<f64>,
}

enum SamplerCommand {
    Start(u32),
    Stop,
}

pub struct TelemetrySampler {
    commands: Sender<SamplerCommand>,
    readings: Receiver<Result<TelemetrySnapshot, String>>,
    reading_sender: Sender<Result<TelemetrySnapshot, String>>,
    gpu_index: Arc<AtomicU32>,
    worker_receiver: Mutex<Option<Receiver<SamplerCommand>>>,
}

impl TelemetrySampler {
    pub fn new(gpu_index: u32) -> Self {
        let (command_tx, command_rx) = mpsc::channel();
        let (reading_tx, reading_rx) = mpsc::channel();
        Self {
            commands: command_tx,
            readings: reading_rx,
            reading_sender: reading_tx,
            gpu_index: Arc::new(AtomicU32::new(gpu_index)),
            worker_receiver: Mutex::new(Some(command_rx)),
        }
    }

    pub fn start(&self) {
        if let Ok(mut receiver) = self.worker_receiver.lock() {
            if let Some(receiver) = receiver.take() {
                let readings = self.reading_sender.clone();
                thread::spawn(move || sampler_worker(receiver, readings));
            }
        }
        let _ = self.commands.send(SamplerCommand::Start(
            self.gpu_index.load(Ordering::Relaxed),
        ));
    }

    pub fn set_gpu_index(&self, gpu_index: u32) {
        if self.gpu_index.swap(gpu_index, Ordering::Relaxed) != gpu_index {
            let _ = self.commands.send(SamplerCommand::Stop);
            let _ = self.commands.send(SamplerCommand::Start(gpu_index));
        }
    }

    pub fn stop(&self) {
        let _ = self.commands.send(SamplerCommand::Stop);
    }

    pub fn try_next(&self) -> Option<Result<TelemetrySnapshot, String>> {
        let mut latest = None;
        loop {
            match self.readings.try_recv() {
                Ok(reading) => latest = Some(reading),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return latest,
            }
        }
    }
}

impl Drop for TelemetrySampler {
    fn drop(&mut self) {
        let _ = self.commands.send(SamplerCommand::Stop);
    }
}

pub fn system_prefers_light_theme() -> bool {
    let output = crate::modules::background_command("reg.exe")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .output();
    output.ok().is_some_and(|result| {
        result.status.success()
            && String::from_utf8_lossy(&result.stdout)
                .to_ascii_lowercase()
                .contains("0x1")
    })
}

fn sampler_worker(
    commands: Receiver<SamplerCommand>,
    readings: Sender<Result<TelemetrySnapshot, String>>,
) {
    while let Ok(command) = commands.recv() {
        let SamplerCommand::Start(gpu_index) = command else {
            continue;
        };

        let cpu_sensors = Arc::new(Mutex::new(CpuSensorSample::default()));
        let mut sensor_bridge = start_cpu_sensor_bridge(cpu_sensors.clone());
        let mut child = match start_powershell_sampler(readings.clone(), gpu_index, cpu_sensors) {
            Ok(child) => child,
            Err(error) => {
                let _ = readings.send(Err(error));
                if let Some(bridge) = sensor_bridge.as_mut() {
                    let _ = bridge.kill();
                    let _ = bridge.wait();
                }
                continue;
            }
        };

        let mut should_stop = false;
        while !should_stop {
            match commands.recv_timeout(Duration::from_millis(50)) {
                Ok(SamplerCommand::Stop) => should_stop = true,
                Ok(SamplerCommand::Start(_)) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => should_stop = true,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if let Ok(Some(status)) = child.try_wait() {
                        let _ = readings.send(Err(format!(
                            "后台硬件采样器已停止，退出代码 {:?}",
                            status.code()
                        )));
                        should_stop = true;
                    }
                }
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        if let Some(bridge) = sensor_bridge.as_mut() {
            let _ = bridge.kill();
            let _ = bridge.wait();
        }
    }
}

fn find_cpu_sensor_bridge() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    let mut candidates = vec![exe_dir.join("JiaoLongSensorBridge.exe")];
    if let Some(target_dir) = exe_dir.parent() {
        candidates.push(
            target_dir
                .join("sensor-bridge-publish")
                .join("JiaoLongSensorBridge.exe"),
        );
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn start_cpu_sensor_bridge(latest: Arc<Mutex<CpuSensorSample>>) -> Option<Child> {
    let bridge_path = find_cpu_sensor_bridge()?;
    let mut child = crate::modules::background_command(bridge_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().flatten() {
            if let Ok(sample) = serde_json::from_str::<CpuSensorSample>(&line) {
                if let Ok(mut current) = latest.lock() {
                    *current = sample;
                }
            }
        }
    });
    Some(child)
}

fn start_powershell_sampler(
    readings: Sender<Result<TelemetrySnapshot, String>>,
    gpu_index: u32,
    cpu_sensors: Arc<Mutex<CpuSensorSample>>,
) -> Result<Child, String> {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
function Metric($value) {
  $parsed = 0.0
  if ([double]::TryParse(([string]$value).Trim(), [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$parsed)) { return $parsed }
  return $null
}
while ($true) {
  $cycle = [Diagnostics.Stopwatch]::StartNew()
  $cpuUsage = $null
  $cpuFrequency = $null
  $cpuTemperature = $null
  $cpuFan = $null
  $gpuFan = $null
  $performanceMode = $null
  $maxFanEnabled = $null
  $systemThemeLight = $false
  try { $theme = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'; $systemThemeLight = ([int]$theme.AppsUseLightTheme -eq 1) } catch {}
  try {
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $cpuUsage = $cpu.LoadPercentage
    $cpuFrequency = $cpu.CurrentClockSpeed
  } catch {}
  try {
    $thermal = @(Get-CimInstance -Namespace root/WMI -ClassName MSAcpi_ThermalZoneTemperature |
      Where-Object { $_.CurrentTemperature -gt 0 } |
      ForEach-Object { ($_.CurrentTemperature / 10.0) - 273.15 })
    if ($thermal.Count -gt 0) { $cpuTemperature = ($thermal | Measure-Object -Maximum).Maximum }
  } catch {}
  try {
    if (-not $script:mi) {
      $script:mi = Get-CimInstance -Namespace root/WMI -ClassName MICommonInterface | Where-Object InstanceName -eq 'ACPI\PNP0C14\MIFS_0' | Select-Object -First 1
    }
    if ($script:mi) {
      [byte[]]$fanInput = New-Object byte[] 32
      $fanInput[1] = 250
      $fanInput[3] = 13
      $fanResult = Invoke-CimMethod -InputObject $script:mi -MethodName MiInterface -Arguments @{ InData = $fanInput }
      if ($fanResult.OutData -and $fanResult.OutData.Length -ge 8) {
        $rawGpuFan = ([int]$fanResult.OutData[5] -shl 8) -bor [int]$fanResult.OutData[4]
        $rawCpuFan = ([int]$fanResult.OutData[7] -shl 8) -bor [int]$fanResult.OutData[6]
        if ($rawGpuFan -ge 0 -and $rawGpuFan -lt 10000) { $gpuFan = $rawGpuFan }
        if ($rawCpuFan -ge 0 -and $rawCpuFan -lt 10000) { $cpuFan = $rawCpuFan }
      } else {
        $script:mi = $null
      }
      if ($script:mi) {
        [byte[]]$modeInput = New-Object byte[] 32
        $modeInput[1] = 250
        $modeInput[3] = 8
        $modeResult = Invoke-CimMethod -InputObject $script:mi -MethodName MiInterface -Arguments @{ InData = $modeInput }
        if ($modeResult.OutData -and $modeResult.OutData.Length -ge 5) { $performanceMode = [int]$modeResult.OutData[4] }
        [byte[]]$maxFanInput = New-Object byte[] 32
        $maxFanInput[1] = 250
        $maxFanInput[3] = 20
        $maxFanResult = Invoke-CimMethod -InputObject $script:mi -MethodName MiInterface -Arguments @{ InData = $maxFanInput }
        if ($maxFanResult.OutData -and $maxFanResult.OutData.Length -ge 5) { $maxFanEnabled = ([int]$maxFanResult.OutData[4] -eq 1) }
      }
    }
  } catch {
    $script:mi = $null
  }
  try {
    if (-not $script:fanEventRegistered) {
      $null = Register-CimIndicationEvent -Namespace root/WMI -Query 'SELECT * FROM HID_EVENT20' -SourceIdentifier 'JL_FAN_EVENT' -ErrorAction Stop
      $script:fanEventRegistered = $true
    }
    $fanEvents = @(Get-Event -SourceIdentifier 'JL_FAN_EVENT' -ErrorAction SilentlyContinue)
    if ($fanEvents.Count -gt 0) {
      $nowUtc = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
      foreach ($ev in $fanEvents) {
        $detail = $ev.SourceEventArgs.NewEvent.EventDetail
        if ($detail -and $detail.Length -ge 4) {
          $evName = [int]$detail[1]
          $evRpm = ([int]$detail[2] -shl 8) -bor [int]$detail[3]
          if ($evRpm -gt 0 -and $evRpm -lt 10000) {
            if ($evName -eq 26) { $script:evCpuFan = $evRpm; $script:evCpuFanAt = $nowUtc }
            elseif ($evName -eq 32) { $script:evGpuFan = $evRpm; $script:evGpuFanAt = $nowUtc }
          }
        }
      }
      Remove-Event -SourceIdentifier 'JL_FAN_EVENT' -ErrorAction SilentlyContinue
    }
    $nowUtc = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    if (($null -eq $cpuFan -or $cpuFan -eq 0) -and $script:evCpuFan -and ($nowUtc - $script:evCpuFanAt) -le 5) {
      $cpuFan = $script:evCpuFan
    }
    if (($null -eq $gpuFan -or $gpuFan -eq 0) -and $script:evGpuFan -and ($nowUtc - $script:evGpuFanAt) -le 5) {
      $gpuFan = $script:evGpuFan
    }
  } catch {}
  $gpuStatus = 'NVIDIA 驱动遥测不可用'
  $gpuUsage = $null; $gpuMemoryUsage = $null; $gpuTemperature = $null
  $gpuCoreClock = $null; $gpuMemoryClock = $null; $gpuPower = $null; $gpuFanPercent = $null
  try {
    $gpuInfo = [Diagnostics.ProcessStartInfo]::new()
    $gpuInfo.FileName = 'nvidia-smi.exe'
    $gpuInfo.Arguments = "-i $gpuIndex --query-gpu=utilization.gpu,utilization.memory,temperature.gpu,clocks.gr,clocks.mem,power.draw,fan.speed --format=csv,noheader,nounits"
    $gpuInfo.UseShellExecute = $false
    $gpuInfo.CreateNoWindow = $true
    $gpuInfo.RedirectStandardOutput = $true
    $proc = [Diagnostics.Process]::Start($gpuInfo)
    try {
      $gpuLine = $proc.StandardOutput.ReadLine()
      $proc.WaitForExit()
    } finally { $proc.Dispose() }
    $gpuFields = ([string]$gpuLine) -split ','
    if ($gpuFields.Length -ge 7) {
      $gpuUsage = Metric $gpuFields[0]; $gpuMemoryUsage = Metric $gpuFields[1]
      $gpuTemperature = Metric $gpuFields[2]; $gpuCoreClock = Metric $gpuFields[3]
      $gpuMemoryClock = Metric $gpuFields[4]; $gpuPower = Metric $gpuFields[5]
      $gpuFanPercent = Metric $gpuFields[6]; $gpuStatus = 'NVIDIA 驱动遥测已读取'
    }
  } catch {}
  $snapshot = [pscustomobject]@{
    cpu_usage_percent = $cpuUsage; cpu_frequency_mhz = $cpuFrequency
    cpu_temperature_c = $cpuTemperature; cpu_voltage_v = $null
    cpu_fan_rpm = $cpuFan; gpu_fan_rpm = $gpuFan; performance_mode = $performanceMode
    max_fan_enabled = $maxFanEnabled
    gpu_status = $gpuStatus; gpu_usage_percent = $gpuUsage
    gpu_memory_usage_percent = $gpuMemoryUsage; gpu_temperature_c = $gpuTemperature
    gpu_core_clock_mhz = $gpuCoreClock; gpu_memory_clock_mhz = $gpuMemoryClock
    gpu_power_watts = $gpuPower; gpu_fan_percent = $gpuFanPercent
    system_theme_light = $systemThemeLight
  }
  [Console]::Out.WriteLine(($snapshot | ConvertTo-Json -Compress))
  [Console]::Out.Flush()
  $remaining = 500 - $cycle.ElapsedMilliseconds
  if ($remaining -gt 0) { Start-Sleep -Milliseconds $remaining }
  else { Start-Sleep -Milliseconds 50 }
}
"#;
    let script = script.replace(
        "$ErrorActionPreference = 'SilentlyContinue'",
        &format!("$ErrorActionPreference = 'SilentlyContinue'\n$gpuIndex = {gpu_index}"),
    );

    let mut child = crate::modules::background_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("无法启动常驻硬件采样器: {error}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取常驻硬件采样器输出".to_owned())?;
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            match line {
                Ok(line) if !line.trim().is_empty() => {
                    let reading = serde_json::from_str::<TelemetrySnapshot>(&line)
                        .map(|mut snapshot| {
                            if let Ok(sensors) = cpu_sensors.lock() {
                                if sensors.cpu_usage_percent.is_some() {
                                    snapshot.cpu_usage_percent = sensors.cpu_usage_percent;
                                }
                                if sensors.cpu_frequency_mhz.is_some() {
                                    snapshot.cpu_frequency_mhz = sensors.cpu_frequency_mhz;
                                }
                                if sensors.cpu_temperature_c.is_some() {
                                    snapshot.cpu_temperature_c = sensors.cpu_temperature_c;
                                }
                                snapshot.cpu_voltage_v = sensors.cpu_voltage_v;
                                snapshot.cpu_package_power_watts = sensors.cpu_package_power_watts;
                            }
                            snapshot
                        })
                        .map_err(|error| format!("遥测数据格式错误: {error}"));
                    if readings.send(reading).is_err() {
                        break;
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    let _ = readings.send(Err(format!("读取遥测数据失败: {error}")));
                    break;
                }
            }
        }
    });

    Ok(child)
}

#[derive(Debug, Clone, Deserialize)]
pub struct SystemOverview {
    #[serde(default = "unknown_cpu")]
    pub cpu_name: String,
    #[serde(default)]
    pub cpu_core_count: u32,
    #[serde(default = "unknown_gpu")]
    pub gpu_name: String,
    #[serde(default = "unknown_os")]
    pub os_version: String,
    #[serde(default = "unknown_memory")]
    pub memory_info: String,
}

fn unknown_cpu() -> String {
    "未检测到 CPU".into()
}

fn unknown_gpu() -> String {
    "未检测到 GPU".into()
}

fn unknown_os() -> String {
    "未检测到 Windows 版本".into()
}

fn unknown_memory() -> String {
    "未检测到内存信息".into()
}

pub fn query_overview() -> Result<SystemOverview, String> {
    let script = r#"
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$cpuInfo = Get-CimInstance Win32_Processor | Select-Object -First 1
$cpu = $cpuInfo.Name
$cpuCoreCount = $cpuInfo.NumberOfCores
$gpus = @(Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name)
$gpu = $gpus | Where-Object { $_ -match 'NVIDIA|AMD Radeon RX' } | Select-Object -First 1
if (-not $gpu) { $gpu = $gpus | Select-Object -First 1 }
$os = Get-CimInstance Win32_OperatingSystem | Select-Object -First 1 -ExpandProperty Caption
$memory = @(Get-CimInstance Win32_PhysicalMemory)
$bytes = ($memory | Measure-Object -Property Capacity -Sum).Sum
$speed = ($memory | Where-Object Speed | Select-Object -First 1 -ExpandProperty Speed)
$memoryText = if ($bytes) { '{0} GB {1}' -f [math]::Round($bytes / 1GB), $(if ($speed) { "$speed MHz" } else { '' }) } else { '未检测到内存信息' }
[pscustomobject]@{
  cpu_name = "$cpu".Trim()
  cpu_core_count = [int]$cpuCoreCount
  gpu_name = "$gpu".Trim()
  os_version = "$os".Replace('Microsoft', '').Trim()
  memory_info = $memoryText.Trim()
} | ConvertTo-Json -Compress
"#;

    let output = crate::modules::background_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|error| format!("无法启动 Windows 系统信息查询: {error}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if detail.is_empty() {
            format!("系统信息查询失败，退出代码 {:?}", output.status.code())
        } else {
            format!("系统信息查询失败: {detail}")
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(stdout.trim()).map_err(|error| format!("系统信息结果无法读取: {error}"))
}
