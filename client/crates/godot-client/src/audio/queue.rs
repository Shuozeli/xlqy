//! Sounds asked for in this frame, and what the E2E tests read.

use std::sync::{LazyLock, Mutex};

use super::MAX_VOICES_PER_SFX;

const MAX_QUEUED_SFX_PER_FRAME: usize = 16;
const BASE_MAGIC_GAIN: f32 = 0.55;

#[derive(Clone, Debug, PartialEq)]
pub struct QueuedSfx {
    pub uri: String,
    pub gain: f32,
}

#[derive(Clone, Debug, Default)]
pub struct AudioTelemetry {
    pub music_enabled: bool,
    pub sound_enabled: bool,
    pub bgm_playing: bool,
    pub bgm_uri: String,
    pub active_sfx_voices: u32,
    pub total_sfx_played: u64,
}

static SFX_QUEUE: LazyLock<Mutex<Vec<QueuedSfx>>> = LazyLock::new(|| Mutex::new(Vec::new()));

pub(super) static TELEMETRY: LazyLock<Mutex<AudioTelemetry>> =
    LazyLock::new(|| Mutex::new(AudioTelemetry::default()));

/// DirectSound distance attenuation (`KmMagic::PlaySound`, `blade2/src/KmMagic.cpp:937-947`).
pub fn source_magic_gain(dx: i32, dy: i32) -> f32 {
    let (dx, dy) = (f64::from(dx), f64::from(dy));
    let distance = (dx * dx + 4.0 * dy * dy).sqrt().floor();
    let centibels = (distance * 4.0).min(10_000.0);
    let g = BASE_MAGIC_GAIN * 10f64.powf(-centibels / 2_000.0) as f32;
    g.clamp(0.0, 1.0)
}

/// Enqueue a sound effect (`uri` relative to `assets/` or `/static/...`).
/// Enforces `MAX_VOICES_PER_SFX` per burst so multi-hit AoE skills never clip.
pub fn enqueue_sfx(uri: &str, gain: f32) {
    let trimmed = uri.trim();
    if trimmed.is_empty() || gain <= 0.005 {
        return;
    }
    let normalized = crate::static_asset_url(trimmed);
    let mut q = SFX_QUEUE.lock().unwrap();
    if q.len() >= MAX_QUEUED_SFX_PER_FRAME {
        return;
    }
    let same_count = q.iter().filter(|s| s.uri == normalized).count();
    if same_count >= MAX_VOICES_PER_SFX {
        return;
    }
    q.push(QueuedSfx {
        uri: normalized,
        gain: gain.clamp(0.01, 1.0),
    });
}

pub fn drain_sfx(sound_enabled: bool) -> Vec<QueuedSfx> {
    let mut q = SFX_QUEUE.lock().unwrap();
    if !sound_enabled {
        q.clear();
        return Vec::new();
    }
    std::mem::take(&mut *q)
}

pub fn update_telemetry(
    music_enabled: bool,
    sound_enabled: bool,
    bgm_playing: bool,
    bgm_uri: String,
    active_sfx_voices: u32,
    total_sfx_played: u64,
) {
    let mut t = TELEMETRY.lock().unwrap();
    t.music_enabled = music_enabled;
    t.sound_enabled = sound_enabled;
    t.bgm_playing = bgm_playing;
    t.bgm_uri = bgm_uri;
    t.active_sfx_voices = active_sfx_voices;
    t.total_sfx_played = total_sfx_played;
}

pub fn current_telemetry() -> AudioTelemetry {
    TELEMETRY.lock().unwrap().clone()
}
