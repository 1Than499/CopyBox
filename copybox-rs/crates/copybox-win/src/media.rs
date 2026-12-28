use std::sync::mpsc;
use std::time::Duration;

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

pub use copybox_platform::media::{MediaAction, MediaInfo};

/// Queries active system media via WinRT GSMTC with an 800ms timeout guard so a stalled
/// browser/media session can never permanently wedge CopyBox's hardware sync worker.
pub fn query_current_media() -> MediaInfo {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _com = crate::clipboard::ComThreadGuard::enter();
        let info = query_gsmtc_in_mta().unwrap_or_default();
        let _ = tx.send(info);
    });
    rx.recv_timeout(Duration::from_millis(800))
        .unwrap_or_default()
}

pub fn control_media(action: MediaAction) {
    std::thread::spawn(move || {
        let _com = crate::clipboard::ComThreadGuard::enter();
        let _ = control_gsmtc_in_mta(action);
    });
}

fn query_gsmtc_in_mta() -> windows::core::Result<MediaInfo> {
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;
    let session = mgr.GetCurrentSession()?;
    let props = session.TryGetMediaPropertiesAsync()?.get()?;
    let playback = session.GetPlaybackInfo()?;

    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();
    let is_playing =
        playback.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let source = session.SourceAppUserModelId()?.to_string();

    Ok(MediaInfo {
        has_media: !title.trim().is_empty() || is_playing,
        title,
        artist,
        is_playing,
        source_app_id: source,
    })
}

fn control_gsmtc_in_mta(action: MediaAction) -> windows::core::Result<()> {
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;
    let session = mgr.GetCurrentSession()?;
    match action {
        MediaAction::TogglePlayPause => {
            let _ = session.TryTogglePlayPauseAsync()?.get();
        }
        MediaAction::Next => {
            let _ = session.TrySkipNextAsync()?.get();
        }
        MediaAction::Previous => {
            let _ = session.TrySkipPreviousAsync()?.get();
        }
    }
    Ok(())
}
