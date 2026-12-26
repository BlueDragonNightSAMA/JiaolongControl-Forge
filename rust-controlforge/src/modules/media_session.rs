#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaSessionSnapshot {
    pub title: String,
    pub artist: String,
    pub source_app_id: String,
    pub playing: bool,
}

#[cfg(target_os = "windows")]
pub fn current_session() -> Result<Option<MediaSessionSnapshot>, String> {
    use windows::{
        Media::Control::{
            GlobalSystemMediaTransportControlsSessionManager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus,
        },
        Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    };

    struct ApartmentGuard;
    impl Drop for ApartmentGuard {
        fn drop(&mut self) {
            unsafe { RoUninitialize() };
        }
    }

    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
        .map_err(|error| format!("初始化 Windows 媒体会话失败：{error}"))?;
    let _apartment = ApartmentGuard;
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .and_then(|operation| operation.get())
        .map_err(|error| format!("读取 Windows 媒体会话失败：{error}"))?;
    let Ok(session) = manager.GetCurrentSession() else {
        return Ok(None);
    };
    let playing = session
        .GetPlaybackInfo()
        .map(|info| {
            info.PlaybackStatus().is_ok_and(|status| {
                status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
            })
        })
        .unwrap_or(false);
    let properties = match session
        .TryGetMediaPropertiesAsync()
        .and_then(|operation| operation.get())
    {
        Ok(properties) => properties,
        Err(_) => return Ok(None),
    };
    let title = properties
        .Title()
        .map(|value| value.to_string_lossy())
        .unwrap_or_default()
        .trim()
        .to_owned();
    if title.is_empty() {
        return Ok(None);
    }
    let artist = properties
        .Artist()
        .map(|value| value.to_string_lossy())
        .unwrap_or_default()
        .trim()
        .to_owned();
    let source_app_id = session
        .SourceAppUserModelId()
        .map(|value| value.to_string_lossy())
        .unwrap_or_default();
    Ok(Some(MediaSessionSnapshot {
        title,
        artist,
        source_app_id,
        playing,
    }))
}

#[cfg(not(target_os = "windows"))]
pub fn current_session() -> Result<Option<MediaSessionSnapshot>, String> {
    Err("Windows 媒体会话仅支持 Windows".into())
}
