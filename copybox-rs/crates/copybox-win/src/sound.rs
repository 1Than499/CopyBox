use std::sync::OnceLock;

use copybox_core::models::AppSettings;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

use crate::window_fx::is_foreground_fullscreen_or_game;

fn copy_wav() -> &'static Vec<u8> {
    static W: OnceLock<Vec<u8>> = OnceLock::new();
    W.get_or_init(|| synthesize_dual_tone_wav(587.33, 880.0, 42, 0.08))
}

fn paste_wav() -> &'static Vec<u8> {
    static W: OnceLock<Vec<u8>> = OnceLock::new();
    W.get_or_init(|| synthesize_dual_tone_wav(523.25, 1046.50, 48, 0.09))
}

fn pop_wav() -> &'static Vec<u8> {
    static W: OnceLock<Vec<u8>> = OnceLock::new();
    W.get_or_init(|| synthesize_dual_tone_wav(440.0, 659.25, 36, 0.06))
}

pub fn play_copy_cue(settings: &AppSettings) {
    play_if_allowed(settings, copy_wav());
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
    let check_fs = settings.enable_fullscreen_dnd;
    std::thread::spawn(move || {
        if check_fs && is_foreground_fullscreen_or_game() {
            return;
        }
        unsafe {
            let _ = PlaySoundW(
                PCWSTR(wav.as_ptr() as *const u16),
                None,
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    });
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
