use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Instant;

use copybox_core::models::AppSettings;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

use crate::window_fx::is_foreground_fullscreen_or_game;

static SOUND_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_CAPTURE_SOUND_MS: AtomicU64 = AtomicU64::new(0);

fn sound_now_ms() -> u64 {
    let ep = SOUND_EPOCH.get_or_init(Instant::now);
    (ep.elapsed().as_millis().min(u64::MAX as u128) as u64).saturating_add(1)
}

fn copy_wav() -> &'static Vec<u8> {
    static W: OnceLock<Vec<u8>> = OnceLock::new();
    W.get_or_init(|| synthesize_dual_tone_wav(587.33, 880.0, 42, 0.08))
}

/// Crisp, gentle rising fifth chime (G5 -> D6, 54ms) played when external clipboard copy is
/// captured cleanly by CopyBox. Distinct from paste/pop cues and comfortable for frequent use.
pub fn capture_wav() -> &'static Vec<u8> {
    static W: OnceLock<Vec<u8>> = OnceLock::new();
    W.get_or_init(|| synthesize_capture_chime_wav(783.99, 1174.66, 54, 0.10))
}

fn paste_wav() -> &'static Vec<u8> {
    static W: OnceLock<Vec<u8>> = OnceLock::new();
    W.get_or_init(|| synthesize_dual_tone_wav(523.25, 1046.50, 48, 0.09))
}

fn pop_wav() -> &'static Vec<u8> {
    static W: OnceLock<Vec<u8>> = OnceLock::new();
    W.get_or_init(|| synthesize_dual_tone_wav(440.0, 659.25, 36, 0.06))
}

/// Pure policy deciding whether the copy-capture confirmation chime is allowed to play.
/// Works independently of general UI interaction sound cues, while strictly honoring Manual DND.
pub fn should_play_capture_cue(settings: &AppSettings) -> bool {
    settings.copy_capture_sound && !settings.is_manual_dnd_mode
}

pub fn play_copy_cue(settings: &AppSettings) {
    play_if_allowed(settings, copy_wav());
}

/// Plays the gentle confirmation chime when a user successfully copies content into CopyBox,
/// debounced to 220ms so multi-format apps (Excel/Word/Browsers) firing back-to-back
/// `WM_CLIPBOARDUPDATE` bursts only chime cleanly once.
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
    play_wav_async(settings.enable_fullscreen_dnd, capture_wav());
}

/// Immediate preview playback when toggling Copy Capture Sound ON in Settings (bypasses debounce).
pub fn play_capture_cue_preview(settings: &AppSettings) {
    if !should_play_capture_cue(settings) {
        return;
    }
    play_wav_async(false, capture_wav());
}

pub fn play_paste_cue(settings: &AppSettings) {
    play_if_allowed(settings, paste_wav());
}

pub fn play_pop_cue(settings: &AppSettings) {
    play_if_allowed(settings, pop_wav());
}

fn play_if_allowed(settings: &AppSettings, wav: &'static [u8]) {
    if !settings.enable_sound_effects || settings.is_manual_dnd_mode {
        return;
    }
    play_wav_async(settings.enable_fullscreen_dnd, wav);
}

struct SoundWorkerSlot {
    pending: Mutex<Option<(bool, &'static [u8])>>,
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
            .name("copybox-sound".to_string())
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
                    let Some((check_fs, wav)) = guard.take() else {
                        continue;
                    };
                    drop(guard);
                    if !check_fs || !is_foreground_fullscreen_or_game() {
                        unsafe {
                            let _ = PlaySoundW(
                                PCWSTR(wav.as_ptr() as *const u16),
                                None,
                                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                            );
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

fn play_wav_async(check_fs: bool, wav: &'static [u8]) {
    // Single lazily-spawned worker thread ("keep latest request" slot): eliminates per-cue
    // OS thread creation overhead and preserves chronological ordering so an older capture cue
    // can never overtake and cut off a newer paste/pop cue!
    let slot = sound_worker();
    if let Ok(mut pending) = slot.pending.lock() {
        *pending = Some((check_fs, wav));
        slot.wake.notify_one();
    }
}

/// Synthesizes a smooth two-note glass chime with continuous phase across the pitch transition
/// and subtle harmonic shimmer, avoiding any click/pop transient at the midpoint.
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
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes_len.to_le_bytes());

    let half = total_samples / 2;
    for i in 0..total_samples {
        let t = i as f64 / SAMPLE_RATE as f64;
        let freq = if i < half { freq1 } else { freq2 };
        let progress = i as f64 / total_samples.max(1) as f64;
        let attack = (i as f64 / 120.0).min(1.0);
        let decay = (-4.2 * progress).exp();
        let sample = (2.0 * std::f64::consts::PI * freq * t).sin() * amplitude * attack * decay;
        let pcm = (sample * i16::MAX as f64).clamp(i16::MIN as f64, i16::MAX as f64) as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_chime_wav_and_policy_respect_toggle_and_dnd() {
        let wav = capture_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert!(wav.len() > 2000);

        let mut s = AppSettings::default();
        assert!(s.copy_capture_sound);
        assert!(should_play_capture_cue(&s));
        // Works even when general interaction sound cues are off
        s.enable_sound_effects = false;
        assert!(should_play_capture_cue(&s));
        // Manual DND silences capture chime cleanly
        s.is_manual_dnd_mode = true;
        assert!(!should_play_capture_cue(&s));
        s.is_manual_dnd_mode = false;
        s.copy_capture_sound = false;
        assert!(!should_play_capture_cue(&s));
    }
}
