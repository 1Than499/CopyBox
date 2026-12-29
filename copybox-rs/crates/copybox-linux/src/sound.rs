//! Pure-Rust synthesized notification chimes with optional subprocess playback on Linux
//! (`pw-play` -> `paplay` -> `aplay`), keeping zero external audio `.so` dependencies.

pub fn synthesize_capture_chime_wav(
    freq1: f64,
    freq2: f64,
    duration_ms: u32,
    amplitude: f64,
) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 44100;
    let total_samples = ((SAMPLE_RATE as usize) * (duration_ms as usize)) / 1000;
    let data_bytes_len = (total_samples * 2) as u32;

    let mut out = Vec::with_capacity(44 + data_bytes_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + data_bytes_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes_len.to_le_bytes());

    let split = (total_samples * 42) / 100;
    let mut phase = 0.0f64;
    let mut phase2 = 0.0f64;
    for i in 0..total_samples {
        let freq = if i < split { freq1 } else { freq2 };
        phase += 2.0 * std::f64::consts::PI * freq / SAMPLE_RATE as f64;
        phase2 += 2.0 * std::f64::consts::PI * (freq * 2.0) / SAMPLE_RATE as f64;
        let progress = i as f64 / total_samples.max(1) as f64;
        let attack = (i as f64 / 110.0).min(1.0);
        let tail_fade = ((total_samples.saturating_sub(i)) as f64 / 160.0).min(1.0);
        let decay = (-3.6 * progress).exp();
        let wave = phase.sin() * 0.85 + phase2.sin() * 0.15;
        let sample = wave * amplitude * attack * decay * tail_fade;
        let pcm = (sample * i16::MAX as f64).clamp(i16::MIN as f64, i16::MAX as f64) as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

pub fn synthesize_dual_tone_wav(
    freq1: f64,
    freq2: f64,
    duration_ms: u32,
    amplitude: f64,
) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 44100;
    let total_samples = ((SAMPLE_RATE as usize) * (duration_ms as usize)) / 1000;
    let data_bytes_len = (total_samples * 2) as u32;

    let mut out = Vec::with_capacity(44 + data_bytes_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + data_bytes_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes_len.to_le_bytes());

    let half = total_samples / 2;
    let mut phase = 0.0f64;
    let fade_samples = (total_samples / 10).max(16);
    for i in 0..total_samples {
        let freq = if i < half { freq1 } else { freq2 };
        phase += 2.0 * std::f64::consts::PI * freq / SAMPLE_RATE as f64;
        let progress = i as f64 / total_samples.max(1) as f64;
        let attack = (i as f64 / 120.0).min(1.0);
        let tail_fade = ((total_samples - 1 - i) as f64 / fade_samples as f64).min(1.0);
        let decay = (-4.2 * progress).exp();
        let sample = phase.sin() * amplitude * attack * decay * tail_fade;
        let pcm = (sample * i16::MAX as f64).clamp(i16::MIN as f64, i16::MAX as f64) as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

pub fn should_play_capture_flags(copy_capture_sound: bool, is_manual_dnd_mode: bool) -> bool {
    copy_capture_sound && !is_manual_dnd_mode
}

#[cfg(target_os = "linux")]
mod linux_player {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::Instant;

    use copybox_core::models::AppSettings;

    use crate::optional_tools::first_available_bin;

    use super::{
        should_play_capture_flags, synthesize_capture_chime_wav, synthesize_dual_tone_wav,
    };

    #[derive(Clone, Copy)]
    enum CueKind {
        Copy,
        Capture,
        Paste,
        Pop,
    }

    impl CueKind {
        fn file_name(self) -> &'static str {
            match self {
                CueKind::Copy => "copy.wav",
                CueKind::Capture => "capture.wav",
                CueKind::Paste => "paste.wav",
                CueKind::Pop => "pop.wav",
            }
        }

        fn build_wav(self) -> Vec<u8> {
            match self {
                CueKind::Copy => synthesize_dual_tone_wav(587.33, 880.0, 42, 0.08),
                CueKind::Capture => synthesize_capture_chime_wav(783.99, 1174.66, 54, 0.10),
                CueKind::Paste => synthesize_dual_tone_wav(523.25, 1046.50, 48, 0.09),
                CueKind::Pop => synthesize_dual_tone_wav(440.0, 659.25, 36, 0.06),
            }
        }
    }

    static SOUND_EPOCH: OnceLock<Instant> = OnceLock::new();
    static LAST_CAPTURE_SOUND_MS: AtomicU64 = AtomicU64::new(0);

    fn sound_now_ms() -> u64 {
        let ep = SOUND_EPOCH.get_or_init(Instant::now);
        (ep.elapsed().as_millis().min(u64::MAX as u128) as u64).saturating_add(1)
    }

    fn audio_cache_dir() -> PathBuf {
        if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
            let trimmed = rt.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("copybox_audio");
            }
        }
        if let Ok(cache) = std::env::var("XDG_CACHE_HOME") {
            let trimmed = cache.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("copybox").join("audio");
            }
        }
        let uid = unsafe { libc::geteuid() };
        std::env::temp_dir().join(format!("copybox_audio_{uid}"))
    }

    fn ensure_cue_file(kind: CueKind) -> Option<PathBuf> {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = audio_cache_dir();
        if let Ok(meta) = std::fs::symlink_metadata(&dir) {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return None;
            }
            let uid = unsafe { libc::geteuid() };
            if meta.uid() != uid {
                return None;
            }
        } else {
            std::fs::create_dir_all(&dir).ok()?;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        let path = dir.join(kind.file_name());
        let valid = std::fs::symlink_metadata(&path)
            .ok()
            .is_some_and(|m| m.is_file() && !m.file_type().is_symlink() && m.len() > 44);
        if !valid {
            let wav = kind.build_wav();
            let tmp = dir.join(format!(".{}.tmp.{}", kind.file_name(), std::process::id()));
            std::fs::write(&tmp, wav).ok()?;
            let _ = std::fs::rename(&tmp, &path);
        }
        Some(path)
    }

    fn play_wav_with_timeout(bin_name: &str, bin_path: &PathBuf, wav_path: &PathBuf) -> bool {
        use std::time::Duration;
        let mut cmd = Command::new(bin_path);
        if bin_name == "aplay" {
            cmd.arg("-q");
        }
        let Ok(mut child) = cmd
            .arg(wav_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        let deadline = Instant::now() + Duration::from_millis(1500);
        loop {
            match child.try_wait() {
                Ok(Some(st)) => return st.success(),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(15));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
            }
        }
    }

    struct SoundWorkerSlot {
        pending: Mutex<Option<CueKind>>,
        wake: Condvar,
    }

    fn sound_worker() -> &'static SoundWorkerSlot {
        static WORKER: OnceLock<SoundWorkerSlot> = OnceLock::new();
        WORKER.get_or_init(|| {
            let slot = SoundWorkerSlot {
                pending: Mutex::new(None),
                wake: Condvar::new(),
            };
            let _ = std::thread::Builder::new()
                .name("copybox-linux-sound".to_string())
                .stack_size(256 * 1024)
                .spawn(|| {
                    let s = sound_worker();
                    let mut guard = match s.pending.lock() {
                        Ok(g) => g,
                        Err(e) => e.into_inner(),
                    };
                    loop {
                        while guard.is_none() {
                            guard = match s.wake.wait(guard) {
                                Ok(g) => g,
                                Err(e) => e.into_inner(),
                            };
                        }
                        let Some(kind) = guard.take() else {
                            continue;
                        };
                        drop(guard);

                        if let Some(wav_path) = ensure_cue_file(kind) {
                            for candidate in ["pw-play", "paplay", "aplay"] {
                                if let Some((name, bin_path)) = first_available_bin(&[candidate]) {
                                    if play_wav_with_timeout(name, &bin_path, &wav_path) {
                                        break;
                                    }
                                }
                            }
                        }

                        guard = match s.pending.lock() {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                    }
                });
            slot
        })
    }

    fn enqueue_cue(kind: CueKind) {
        let slot = sound_worker();
        if let Ok(mut pending) = slot.pending.lock() {
            *pending = Some(kind);
            slot.wake.notify_one();
        }
    }

    pub fn should_play_capture_cue(settings: &AppSettings) -> bool {
        should_play_capture_flags(settings.copy_capture_sound, settings.is_manual_dnd_mode)
    }

    pub fn play_copy_cue(settings: &AppSettings) {
        if settings.enable_sound_effects && !settings.is_manual_dnd_mode {
            enqueue_cue(CueKind::Copy);
        }
    }

    pub fn play_capture_cue(settings: &AppSettings) {
        if !should_play_capture_cue(settings) {
            return;
        }
        let now = sound_now_ms();
        let prev = LAST_CAPTURE_SOUND_MS.load(Ordering::Relaxed);
        if prev != 0 && now.saturating_sub(prev) < 220 {
            return;
        }
        if LAST_CAPTURE_SOUND_MS
            .compare_exchange(prev, now, Ordering::SeqCst, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        enqueue_cue(CueKind::Capture);
    }

    pub fn play_capture_cue_preview(settings: &AppSettings) {
        if should_play_capture_cue(settings) {
            enqueue_cue(CueKind::Capture);
        }
    }

    pub fn play_paste_cue(settings: &AppSettings) {
        if settings.enable_sound_effects && !settings.is_manual_dnd_mode {
            enqueue_cue(CueKind::Paste);
        }
    }

    pub fn play_pop_cue(settings: &AppSettings) {
        if settings.enable_sound_effects && !settings.is_manual_dnd_mode {
            enqueue_cue(CueKind::Pop);
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux_player::{
    play_capture_cue, play_capture_cue_preview, play_copy_cue, play_paste_cue, play_pop_cue,
    should_play_capture_cue,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_synthesized_wav_headers_are_valid() {
        let cap = synthesize_capture_chime_wav(783.99, 1174.66, 54, 0.10);
        assert_eq!(&cap[0..4], b"RIFF");
        assert_eq!(&cap[8..12], b"WAVE");
        assert!(cap.len() > 2000);

        let pop = synthesize_dual_tone_wav(440.0, 659.25, 36, 0.06);
        assert_eq!(&pop[0..4], b"RIFF");
        assert_eq!(&pop[8..12], b"WAVE");
        assert!(pop.len() > 1500);

        assert!(should_play_capture_flags(true, false));
        assert!(!should_play_capture_flags(true, true));
        assert!(!should_play_capture_flags(false, false));
    }
}
