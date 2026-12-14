//! Native Godot 4.7 BGM & SFX audio subsystem backed directly by the mmap'd
//! `XLPK` v1 asset shards (`NativeAssetStore`).
//!
//! - **BGM**: Plays `title.mp3` on pregame screens and switches smoothly on
//!   entering the world or crossing map portals (`Music.ini` table + instance
//!   `@` stripping + fallback themes for custom trial maps), respecting
//!   `SystemOption::Music` immediately.
//! - **SFX**: Decodes RIFF PCM `.wav` (converting 8-bit unsigned PCM cleanly to
//!   16-bit signed LE so classic 11 kHz clips play with zero DC pop), `.mp3`,
//!   and `.ogg` into cached `Gd<AudioStream>` handles, enforces the original
//!   `KmWavSound::BUFFER_COUNT = 3` concurrent voice cap per clip, applies
//!   DirectSound distance attenuation (`source_magic_gain`), and respects
//!   `SystemOption::Sound` immediately.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use godot::builtin::PackedByteArray;
use godot::classes::audio_stream_wav::Format as WavFormat;
use godot::classes::{AudioStream, AudioStreamMp3, AudioStreamOggVorbis, AudioStreamWav};
use godot::obj::{Gd, NewGd};

use crate::apk_pack::NativeAssetStore;
use crate::package_assets::registry_path;

include!(concat!(env!("OUT_DIR"), "/music_tracks.rs"));

/// `KmWavSound.h` BUFFER_COUNT: max simultaneous voices per unique `.wav`.
pub const MAX_VOICES_PER_SFX: usize = 3;
const MAX_QUEUED_SFX_PER_FRAME: usize = 16;
const MAX_CACHED_SFX_STREAMS: usize = 96;
/// Decoded sound effects kept for the next time; a few long clips must not
/// fill memory before the count does.
const MAX_CACHED_SFX_BYTES: usize = 12 * 1024 * 1024;
const BASE_MAGIC_GAIN: f32 = 0.55;

pub const SFX_UI_BUTTON: &str = "assets/ui/items/button.wav";
pub const SFX_ITEM_PICK: &str = "assets/ui/items/pick.wav";
pub const SFX_ITEM_PLACE: &str = "assets/ui/items/place.wav";
pub const SFX_ITEM_MONEY: &str = "assets/ui/items/money.wav";
pub const SFX_ITEM_REPAIR: &str = "assets/ui/items/repair.wav";
pub const SFX_ITEM_IDENTIFY: &str = "assets/ui/items/identify.wav";
pub const SFX_INVITATION_OR_LEVELUP: &str = "assets/ui/trade/invitation.wav";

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
static TELEMETRY: LazyLock<Mutex<AudioTelemetry>> =
    LazyLock::new(|| Mutex::new(AudioTelemetry::default()));

/// Resolve the BGM track filename (under `assets/audio/music/`) for `map`.
/// Strips `@instance` suffixes (e.g. `试炼幻境@12` -> `试炼幻境`) and falls back
/// to appropriate town/dungeon/wilderness tracks for custom expansion maps.
pub fn map_track(map: &str) -> Option<&'static str> {
    let base = map.split('@').next().unwrap_or(map).trim();
    if base.is_empty() {
        return None;
    }
    if let Some((_, track)) = MAP_TRACKS.iter().find(|(name, _)| *name == base) {
        return Some(*track);
    }
    if base.contains('城') || base.contains('府') || base.contains('岛') || base.contains('殿') {
        Some("城镇001.mp3")
    } else if base.contains('洞')
        || base.contains('塔')
        || base.contains("幻境")
        || base.contains('底')
        || base.contains("比武")
    {
        Some("山洞005.mp3")
    } else {
        Some("野外001.mp3")
    }
}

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

/// Pure stateful BGM + world SFX coordinator owned by `GameCore`.
#[derive(Debug)]
pub struct NativeAudioController {
    pub music_enabled: bool,
    pub sound_enabled: bool,
    pub desired_bgm_uri: String,
    craft_sound_serial: Option<u32>,
    prev_has_invite: bool,
    prev_level: Option<i64>,
}

impl Default for NativeAudioController {
    fn default() -> Self {
        Self {
            music_enabled: true,
            sound_enabled: true,
            desired_bgm_uri: format!("assets/audio/music/{TITLE_TRACK}"),
            craft_sound_serial: None,
            prev_has_invite: false,
            prev_level: None,
        }
    }
}

impl NativeAudioController {
    pub fn step(
        &mut self,
        music_enabled: bool,
        sound_enabled: bool,
        in_game: bool,
        map_name: &str,
        craft_serial: Option<u32>,
        has_invite: bool,
        hero_level: Option<i64>,
    ) {
        self.music_enabled = music_enabled;
        self.sound_enabled = sound_enabled;

        if !music_enabled {
            self.desired_bgm_uri.clear();
        } else if !in_game {
            self.desired_bgm_uri = format!("assets/audio/music/{TITLE_TRACK}");
        } else if let Some(track) = map_track(map_name) {
            self.desired_bgm_uri = format!("assets/audio/music/{track}");
        } else if self.desired_bgm_uri.is_empty() {
            self.desired_bgm_uri = format!("assets/audio/music/{TITLE_TRACK}");
        }

        if !in_game {
            self.craft_sound_serial = None;
            self.prev_has_invite = false;
            self.prev_level = None;
            if !sound_enabled {
                let _ = drain_sfx(false);
            }
            return;
        }

        // Craft / Enhance start sound (`\Sound\物件\鉴定.wav`)
        if craft_serial.is_some() && craft_serial != self.craft_sound_serial {
            if sound_enabled {
                enqueue_sfx(SFX_ITEM_IDENTIFY, 0.65);
            }
        }
        self.craft_sound_serial = craft_serial;

        // Incoming social/trade/team/guild invite chime
        if has_invite && !self.prev_has_invite && sound_enabled {
            enqueue_sfx(SFX_INVITATION_OR_LEVELUP, 0.70);
        }
        self.prev_has_invite = has_invite;

        // Hero level-up chime
        if let (Some(prev), Some(cur)) = (self.prev_level, hero_level) {
            if cur > prev && prev > 0 && sound_enabled {
                enqueue_sfx(SFX_INVITATION_OR_LEVELUP, 0.80);
            }
        }
        if hero_level.is_some_and(|lv| lv > 0) {
            self.prev_level = hero_level;
        }

        if !sound_enabled {
            let _ = drain_sfx(false);
        }

        let mut t = TELEMETRY.lock().unwrap();
        t.music_enabled = music_enabled;
        t.sound_enabled = sound_enabled;
    }
}

/// Decoded RIFF PCM WAV payload normalized to 16-bit signed little-endian PCM.
#[derive(Debug, PartialEq, Eq)]
pub struct DecodedWavPcm16 {
    pub sample_rate: u32,
    pub stereo: bool,
    pub pcm16_le: Vec<u8>,
}

/// Parse a RIFF WAVE buffer (8-bit unsigned or 16-bit signed linear PCM, with
/// arbitrary `LIST`/`fact`/`JUNK` metadata chunks) into clean 16-bit signed LE PCM.
pub fn decode_wav_to_pcm16(bytes: &[u8]) -> Result<DecodedWavPcm16, &'static str> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("invalid RIFF WAVE header");
    }
    let mut pos = 12usize;
    let mut fmt_info: Option<(u16, u16, u32, u16)> = None;
    let mut raw_data: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_len = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(chunk_len).min(bytes.len());

        if chunk_id == b"fmt " && data_end.saturating_sub(data_start) >= 16 {
            let fmt_slice = &bytes[data_start..data_end];
            let audio_fmt = u16::from_le_bytes([fmt_slice[0], fmt_slice[1]]);
            let channels = u16::from_le_bytes([fmt_slice[2], fmt_slice[3]]);
            let sample_rate =
                u32::from_le_bytes([fmt_slice[4], fmt_slice[5], fmt_slice[6], fmt_slice[7]]);
            let bits_per_sample = u16::from_le_bytes([fmt_slice[14], fmt_slice[15]]);
            fmt_info = Some((audio_fmt, channels, sample_rate, bits_per_sample));
        } else if chunk_id == b"data" {
            raw_data = Some(&bytes[data_start..data_end]);
            if fmt_info.is_some() {
                break;
            }
        }

        let padded = chunk_len.saturating_add(chunk_len & 1);
        pos = match data_start.checked_add(padded) {
            Some(next) if next > pos => next,
            _ => break,
        };
    }

    let (audio_fmt, channels, sample_rate, bits_per_sample) =
        fmt_info.ok_or("missing fmt chunk")?;
    if audio_fmt != 1 || channels == 0 || sample_rate == 0 {
        return Err("unsupported WAV format (expected PCM)");
    }
    let data = raw_data.ok_or("missing data chunk")?;

    let pcm16_le = match bits_per_sample {
        8 => {
            // Convert unsigned 8-bit [0..255] (center 128) -> signed 16-bit LE [-32768..32512]
            let mut out = Vec::with_capacity(data.len() * 2);
            for &u in data {
                let s16 = ((i16::from(u) - 128) * 256).to_le_bytes();
                out.extend_from_slice(&s16);
            }
            out
        }
        16 => {
            let even_len = data.len() & !1;
            data[..even_len].to_vec()
        }
        _ => return Err("unsupported WAV bit depth"),
    };

    Ok(DecodedWavPcm16 {
        sample_rate,
        stereo: channels >= 2,
        pcm16_le,
    })
}

/// Resolves & caches `Gd<AudioStream>` objects from `NativeAssetStore`.
#[derive(Default)]
pub struct GodotAudioCache {
    sfx_streams: HashMap<String, Gd<AudioStream>>,
    sfx_bytes: usize,
    failed: std::collections::HashSet<String>,
}

impl GodotAudioCache {
    /// Forget the cached sounds; one that is playing plays to its end.
    pub fn clear(&mut self) {
        self.sfx_streams.clear();
        self.sfx_bytes = 0;
    }

    pub fn load_stream(
        &mut self,
        store: &NativeAssetStore,
        uri: &str,
        looped: bool,
    ) -> Option<Gd<AudioStream>> {
        if self.failed.contains(uri) {
            return None;
        }
        if !looped {
            if let Some(cached) = self.sfx_streams.get(uri) {
                return Some(cached.clone());
            }
        }

        let rel = if let Some(rest) = uri.strip_prefix("/static/") {
            rest.to_owned()
        } else if let Some(rest) = uri.strip_prefix("assets/") {
            rest.to_owned()
        } else if let Some(mapped) = registry_path(uri) {
            mapped.to_owned()
        } else {
            uri.trim_start_matches('/').to_owned()
        };

        let Ok(bytes) = store.read_relative(&rel) else {
            self.failed.insert(uri.to_owned());
            return None;
        };
        if bytes.is_empty() {
            self.failed.insert(uri.to_owned());
            return None;
        }

        let lower = rel.to_ascii_lowercase();
        let stream: Gd<AudioStream> = if lower.ends_with(".mp3") {
            let mut mp3 = AudioStreamMp3::new_gd();
            mp3.set_data(&PackedByteArray::from(bytes.as_slice()));
            mp3.set_loop(looped);
            mp3.upcast::<AudioStream>()
        } else if lower.ends_with(".ogg") {
            let mut ogg =
                AudioStreamOggVorbis::load_from_buffer(&PackedByteArray::from(bytes.as_slice()))?;
            ogg.set_loop(looped);
            ogg.upcast::<AudioStream>()
        } else if lower.ends_with(".wav") {
            let decoded = decode_wav_to_pcm16(&bytes).ok()?;
            let mut wav = AudioStreamWav::new_gd();
            wav.set_format(WavFormat::FORMAT_16_BITS);
            wav.set_mix_rate(decoded.sample_rate as i32);
            wav.set_stereo(decoded.stereo);
            wav.set_data(&PackedByteArray::from(decoded.pcm16_le.as_slice()));
            wav.upcast::<AudioStream>()
        } else {
            return None;
        };

        if !looped {
            // A WAV holds at most twice its file (8-bit samples become 16-bit).
            let size = bytes.len() * 2;
            if self.sfx_streams.len() >= MAX_CACHED_SFX_STREAMS
                || self.sfx_bytes + size > MAX_CACHED_SFX_BYTES
            {
                self.clear();
            }
            self.sfx_bytes += size;
            self.sfx_streams.insert(uri.to_owned(), stream.clone());
        }
        Some(stream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_test_wav(channels: u16, sample_rate: u32, bits: u16, extra_junk: bool, payload: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&0u32.to_le_bytes()); // patched below
        buf.extend_from_slice(b"WAVE");
        if extra_junk {
            buf.extend_from_slice(b"JUNK");
            buf.extend_from_slice(&3u32.to_le_bytes());
            buf.extend_from_slice(&[1, 2, 3, 0]); // odd chunk + 1 pad byte
        }
        buf.extend_from_slice(b"fmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
        buf.extend_from_slice(&channels.to_le_bytes());
        buf.extend_from_slice(&sample_rate.to_le_bytes());
        let byte_rate = sample_rate * u32::from(channels) * u32::from(bits / 8);
        buf.extend_from_slice(&byte_rate.to_le_bytes());
        let block_align = channels * (bits / 8);
        buf.extend_from_slice(&block_align.to_le_bytes());
        buf.extend_from_slice(&bits.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(payload);
        let riff_len = (buf.len() - 8) as u32;
        buf[4..8].copy_from_slice(&riff_len.to_le_bytes());
        buf
    }

    #[test]
    fn decodes_8bit_unsigned_and_16bit_signed_wav_with_extra_chunks() {
        let wav8 = build_test_wav(1, 11_025, 8, true, &[128, 255, 0]);
        let dec8 = decode_wav_to_pcm16(&wav8).expect("valid 8-bit wav");
        assert_eq!(dec8.sample_rate, 11_025);
        assert!(!dec8.stereo);
        assert_eq!(dec8.pcm16_le.len(), 6);
        assert_eq!(i16::from_le_bytes([dec8.pcm16_le[0], dec8.pcm16_le[1]]), 0);
        assert_eq!(i16::from_le_bytes([dec8.pcm16_le[2], dec8.pcm16_le[3]]), 32_512);
        assert_eq!(i16::from_le_bytes([dec8.pcm16_le[4], dec8.pcm16_le[5]]), -32_768);

        let wav16 = build_test_wav(2, 22_050, 16, false, &[0x34, 0x12, 0x78, 0x56]);
        let dec16 = decode_wav_to_pcm16(&wav16).expect("valid 16-bit stereo wav");
        assert_eq!(dec16.sample_rate, 22_050);
        assert!(dec16.stereo);
        assert_eq!(dec16.pcm16_le, vec![0x34, 0x12, 0x78, 0x56]);
    }

    #[test]
    fn map_track_handles_instances_and_bgm_controller_respects_mute_and_transitions() {
        assert!(map_track("杭州城").is_some());
        let trial_track = map_track("试炼幻境@99").expect("dungeon instance track");
        assert!(trial_track.starts_with("山洞") && trial_track.ends_with(".mp3"));
        let valley_track = map_track("灵兽谷@3").expect("valley instance track");
        assert!(valley_track.ends_with(".mp3"));

        let mut ctrl = NativeAudioController::default();
        ctrl.step(true, true, false, "", None, false, None);
        assert_eq!(ctrl.desired_bgm_uri, format!("assets/audio/music/{TITLE_TRACK}"));

        ctrl.step(true, true, true, "试炼幻境@42", None, false, Some(50));
        assert_eq!(ctrl.desired_bgm_uri, format!("assets/audio/music/{trial_track}"));

        // Muting music immediately clears desired BGM URI
        ctrl.step(false, true, true, "试炼幻境@42", None, false, Some(50));
        assert_eq!(ctrl.desired_bgm_uri, "");

        // Re-enabling music restores map BGM
        ctrl.step(true, true, true, "灵兽谷@2", None, false, Some(50));
        assert_eq!(ctrl.desired_bgm_uri, format!("assets/audio/music/{valley_track}"));
    }

    #[test]
    fn sfx_queue_caps_duplicate_voices_and_clears_when_muted() {
        let _ = drain_sfx(false);
        for _ in 0..7 {
            enqueue_sfx("assets/ui/items/pick.wav", 0.7);
        }
        let batch = drain_sfx(true);
        assert_eq!(batch.len(), MAX_VOICES_PER_SFX);

        enqueue_sfx("assets/ui/items/money.wav", 0.8);
        assert!(drain_sfx(false).is_empty());
        assert!(drain_sfx(true).is_empty());
    }
}
