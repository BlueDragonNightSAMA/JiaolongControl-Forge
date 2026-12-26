//! Native WinRT SMTC media session reader running on a single persistent MTA worker thread.
//! Avoids per-poll `RoInitialize`/`RequestAsync` churn and bounds async waits so headset
//! play/pause bursts can never deadlock or peg the CPU.

use std::sync::{
    mpsc::{self, Receiver, Sender, TryRecvError},
    Mutex,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaSessionSnapshot {
    pub title: String,
    pub artist: String,
    pub source_app_id: String,
    pub playing: bool,
}

#[derive(Clone, Debug)]
pub enum MediaUpdate {
    Session(Option<MediaSessionSnapshot>),
    Error(String),
}

pub struct MediaSessionWatcher {
    rx: Mutex<Receiver<MediaUpdate>>,
    tx_stop: Sender<()>,
}

impl MediaSessionWatcher {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let (tx_stop, rx_stop) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("jiaolong-media-session".into())
            .spawn(move || watcher_loop(tx, rx_stop));
        Self {
            rx: Mutex::new(rx),
            tx_stop,
        }
    }

    pub fn try_next(&self) -> Option<MediaUpdate> {
        let rx = self.rx.lock().ok()?;
        let mut latest = None;
        loop {
            match rx.try_recv() {
                Ok(update) => latest = Some(update),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return latest,
            }
        }
    }
}

impl Drop for MediaSessionWatcher {
    fn drop(&mut self) {
        let _ = self.tx_stop.send(());
    }
}

#[cfg(target_os = "windows")]
fn wait_with_timeout<T>(
    op: &windows::Foundation::IAsyncOperation<T>,
    timeout: std::time::Duration,
) -> Option<T>
where
    T: windows::core::RuntimeType,
{
    use windows::Foundation::AsyncStatus;
    let start = std::time::Instant::now();
    loop {
        match op.Status() {
            Ok(AsyncStatus::Completed) => return op.GetResults().ok(),
            Ok(AsyncStatus::Error) | Ok(AsyncStatus::Canceled) | Err(_) => return None,
            Ok(AsyncStatus::Started) | Ok(_) => {
                if start.elapsed() >= timeout {
                    let _ = op.Cancel();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn watcher_loop(tx: Sender<MediaUpdate>, rx_stop: Receiver<()>) {
    use std::time::{Duration, Instant};
    use windows::{
        Media::Control::{
            GlobalSystemMediaTransportControlsSessionManager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus,
        },
        Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    };

    const RPC_E_CHANGED_MODE: i32 = 0x8001_0106_u32 as i32;
    let init = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let must_uninit = init.is_ok();
    if let Err(err) = &init {
        if err.code().0 != RPC_E_CHANGED_MODE {
            let _ = tx.send(MediaUpdate::Error(format!(
                "初始化 Windows 媒体会话失败：{err}"
            )));
            return;
        }
    }

    struct UninitGuard(bool);
    impl Drop for UninitGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { RoUninitialize() };
            }
        }
    }
    let _guard = UninitGuard(must_uninit);

    let manager = match GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()
        .and_then(|op| wait_with_timeout(&op, Duration::from_secs(3)))
    {
        Some(m) => m,
        None => {
            let _ = tx.send(MediaUpdate::Error("无法连接 Windows 媒体会话服务".into()));
            return;
        }
    };

    let mut cached_source = String::new();
    let mut cached_playing: Option<bool> = None;
    let mut cached_snapshot: Option<MediaSessionSnapshot> = None;
    let mut last_prop_fetch: Option<Instant> = None;

    loop {
        if rx_stop.recv_timeout(Duration::from_millis(1200)).is_ok() {
            break;
        }

        let session = match manager.GetCurrentSession() {
            Ok(s) => s,
            Err(_) => {
                if cached_snapshot.is_some() || !cached_source.is_empty() {
                    cached_source.clear();
                    cached_playing = None;
                    cached_snapshot = None;
                    let _ = tx.send(MediaUpdate::Session(None));
                }
                continue;
            }
        };

        let source = session
            .SourceAppUserModelId()
            .map(|v| v.to_string_lossy())
            .unwrap_or_default();
        let playing = session
            .GetPlaybackInfo()
            .map(|info| {
                info.PlaybackStatus().is_ok_and(|s| {
                    s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
                })
            })
            .unwrap_or(false);

        let source_changed = source != cached_source;
        let state_changed = cached_playing != Some(playing);
        let prop_cooldown_ok =
            last_prop_fetch.is_none_or(|t| t.elapsed() >= Duration::from_millis(1500));

        // Only cross-process fetch media properties when source changes, or periodically while
        // playing (to catch track changes), with a strict cooldown + timeout so rapid headset
        // play/pause presses never storm the media player's COM server.
        let should_fetch_props =
            source_changed || (prop_cooldown_ok && (state_changed || playing || cached_snapshot.is_none()));

        if should_fetch_props {
            last_prop_fetch = Some(Instant::now());
            if let Some(props) = session
                .TryGetMediaPropertiesAsync()
                .ok()
                .and_then(|op| wait_with_timeout(&op, Duration::from_millis(1200)))
            {
                let title = props
                    .Title()
                    .map(|v| v.to_string_lossy())
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                let artist = props
                    .Artist()
                    .map(|v| v.to_string_lossy())
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                let next = if title.is_empty() {
                    None
                } else {
                    Some(MediaSessionSnapshot {
                        title,
                        artist,
                        source_app_id: source.clone(),
                        playing,
                    })
                };
                if next != cached_snapshot {
                    cached_snapshot = next.clone();
                    let _ = tx.send(MediaUpdate::Session(next));
                }
            } else if source_changed {
                cached_snapshot = None;
                let _ = tx.send(MediaUpdate::Session(None));
            }
            cached_source = source;
            cached_playing = Some(playing);
        } else if state_changed {
            cached_playing = Some(playing);
            if let Some(mut snap) = cached_snapshot.clone() {
                snap.playing = playing;
                cached_snapshot = Some(snap.clone());
                let _ = tx.send(MediaUpdate::Session(Some(snap)));
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn watcher_loop(tx: Sender<MediaUpdate>, rx_stop: Receiver<()>) {
    let _ = tx.send(MediaUpdate::Error("Windows 媒体会话仅支持 Windows".into()));
    let _ = rx_stop.recv();
}
