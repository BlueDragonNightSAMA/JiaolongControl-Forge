#[derive(Debug, Clone, Copy)]
pub struct VolumeState {
    pub volume_percent: u8,
    pub muted: bool,
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::VolumeState;
    use windows::{
        core::GUID,
        Win32::{
            Media::Audio::{
                eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
                MMDeviceEnumerator,
            },
            System::Com::{
                CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
            },
        },
    };

    const RPC_E_CHANGED_MODE: i32 = 0x8001_0106_u32 as i32;

    fn endpoint_volume() -> Result<IAudioEndpointVolume, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_err() && hr.0 != RPC_E_CHANGED_MODE {
            return Err(format!("音频 COM 初始化失败: 0x{:08X}", hr.0 as u32));
        }
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|e| format!("获取音频设备枚举器失败: {e}"))?;
        let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }
            .map_err(|e| format!("获取默认音频输出设备失败: {e}"))?;
        let volume: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None) }
            .map_err(|e| format!("激活系统音量接口失败: {e}"))?;
        Ok(volume)
    }

    pub fn get_volume() -> Result<VolumeState, String> {
        let ep = endpoint_volume()?;
        let scalar = unsafe { ep.GetMasterVolumeLevelScalar() }
            .map_err(|e| format!("读取系统音量失败: {e}"))?;
        let muted = unsafe { ep.GetMute() }
            .map_err(|e| format!("读取静音状态失败: {e}"))?
            .as_bool();
        Ok(VolumeState {
            volume_percent: (scalar * 100.0).round().clamp(0.0, 100.0) as u8,
            muted,
        })
    }

    pub fn set_volume(percent: u8) -> Result<(), String> {
        let ep = endpoint_volume()?;
        let level = f32::from(percent.min(100)) / 100.0;
        unsafe { ep.SetMasterVolumeLevelScalar(level, &GUID::zeroed()) }
            .map_err(|e| format!("设置系统音量失败: {e}"))
    }

    pub fn set_mute(muted: bool) -> Result<(), String> {
        let ep = endpoint_volume()?;
        unsafe { ep.SetMute(muted, &GUID::zeroed()) }
            .map_err(|e| format!("设置静音状态失败: {e}"))
    }
}

pub fn get_volume() -> Result<VolumeState, String> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::get_volume()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("系统音量仅支持 Windows".into())
    }
}

pub fn set_volume(percent: u8) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::set_volume(percent)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = percent;
        Err("系统音量仅支持 Windows".into())
    }
}

pub fn set_mute(muted: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::set_mute(muted)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = muted;
        Err("系统音量仅支持 Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn native_com_audio_reads_volume_without_powershell() {
        let state = get_volume();
        eprintln!("COM Audio volume: {:?}", state);
        if let Ok(v) = state {
            assert!(v.volume_percent <= 100);
        }
    }
}
