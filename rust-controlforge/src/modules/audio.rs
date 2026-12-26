#[derive(Debug, Clone, Copy)]
pub struct VolumeState {
    pub volume_percent: u8,
    pub muted: bool,
}

const TYPE_DEFINITION: &str = r#"
using System;
using System.Runtime.InteropServices;
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
class MMDeviceEnumerator {}
[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
  int EnumAudioEndpoints(int flow, int state, out IntPtr devices);
  int GetDefaultAudioEndpoint(int flow, int role, out IMMDevice endpoint);
  int GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id, out IntPtr device);
  int RegisterEndpointNotificationCallback(IntPtr client);
  int UnregisterEndpointNotificationCallback(IntPtr client);
}
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
  int Activate(ref Guid iid, int clsctx, IntPtr activationParams, [MarshalAs(UnmanagedType.Interface)] out object obj);
}
[ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioEndpointVolume {
  int RegisterControlChangeCallback(IntPtr guid, IntPtr notify);
  int UnregisterControlChangeCallback(IntPtr notify);
  int GetChannelCount(out uint count);
  int SetMasterVolumeLevel(float db, ref Guid context);
  int SetMasterVolumeLevelScalar(float value, ref Guid context);
  int GetMasterVolumeLevel(out float db);
  int GetMasterVolumeLevelScalar(out float value);
  int SetChannelVolumeLevel(uint channel, float db, ref Guid context);
  int SetChannelVolumeLevelScalar(uint channel, float value, ref Guid context);
  int GetChannelVolumeLevel(uint channel, out float db);
  int GetChannelVolumeLevelScalar(uint channel, out float value);
  int SetMute([MarshalAs(UnmanagedType.Bool)] bool mute, ref Guid context);
  int GetMute([MarshalAs(UnmanagedType.Bool)] out bool mute);
}
public static class JiaoLongAudio {
  static IAudioEndpointVolume Endpoint() {
    var enumerator = (IMMDeviceEnumerator)new MMDeviceEnumerator();
    IMMDevice device;
    Marshal.ThrowExceptionForHR(enumerator.GetDefaultAudioEndpoint(0, 1, out device));
    var iid = typeof(IAudioEndpointVolume).GUID;
    object obj;
    Marshal.ThrowExceptionForHR(device.Activate(ref iid, 1, IntPtr.Zero, out obj));
    return (IAudioEndpointVolume)obj;
  }
  public static string Get() {
    var ep = Endpoint(); float value; bool muted; var context = Guid.Empty;
    Marshal.ThrowExceptionForHR(ep.GetMasterVolumeLevelScalar(out value));
    Marshal.ThrowExceptionForHR(ep.GetMute(out muted));
    return ((int)Math.Round(value * 100.0)).ToString() + "," + (muted ? "1" : "0");
  }
  public static void Set(int value) {
    var ep = Endpoint(); var context = Guid.Empty;
    Marshal.ThrowExceptionForHR(ep.SetMasterVolumeLevelScalar(Math.Max(0, Math.Min(100, value)) / 100.0f, ref context));
  }
  public static void Mute(bool value) {
    var ep = Endpoint(); var context = Guid.Empty;
    Marshal.ThrowExceptionForHR(ep.SetMute(value, ref context));
  }
}
"#;

pub fn get_volume() -> Result<VolumeState, String> {
    let output = run(&format!(
        "Add-Type @'\n{TYPE_DEFINITION}\n'@; [Console]::Write([JiaoLongAudio]::Get())"
    ))?;
    let mut values = output.split(',');
    let volume_percent = values
        .next()
        .and_then(|value| value.trim().parse::<u8>().ok())
        .ok_or_else(|| "系统音量返回格式错误".to_owned())?;
    let muted = values.next().map(str::trim) == Some("1");
    Ok(VolumeState {
        volume_percent,
        muted,
    })
}

pub fn set_volume(percent: u8) -> Result<(), String> {
    run(&format!(
        "Add-Type @'\n{TYPE_DEFINITION}\n'@; [JiaoLongAudio]::Set({percent})"
    ))
    .map(|_| ())
}

pub fn set_mute(muted: bool) -> Result<(), String> {
    run(&format!(
        "Add-Type @'\n{TYPE_DEFINITION}\n'@; [JiaoLongAudio]::Mute({muted})"
    ))
    .map(|_| ())
}

fn run(script: &str) -> Result<String, String> {
    let output = crate::modules::background_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|error| format!("无法访问系统音量: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if error.is_empty() {
            format!("系统音量操作失败，退出代码 {:?}", output.status.code())
        } else {
            format!("系统音量操作失败: {error}")
        })
    }
}
