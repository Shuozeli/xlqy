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

mod cache;
mod queue;
mod wav;

pub use cache::GodotAudioCache;
pub use queue::{
    current_telemetry, drain_sfx, enqueue_sfx, source_magic_gain, update_telemetry, AudioTelemetry,
    QueuedSfx,
};
pub use wav::{decode_wav_to_pcm16, DecodedWavPcm16};

use queue::TELEMETRY;

include!(concat!(env!("OUT_DIR"), "/music_tracks.rs"));

/// `KmWavSound.h` BUFFER_COUNT: max simultaneous voices per unique `.wav`.
pub const MAX_VOICES_PER_SFX: usize = 3;
pub const SFX_UI_BUTTON: &str = "assets/ui/items/button.wav";
pub const SFX_ITEM_PICK: &str = "assets/ui/items/pick.wav";
pub const SFX_ITEM_PLACE: &str = "assets/ui/items/place.wav";
pub const SFX_ITEM_MONEY: &str = "assets/ui/items/money.wav";
pub const SFX_ITEM_REPAIR: &str = "assets/ui/items/repair.wav";
pub const SFX_ITEM_IDENTIFY: &str = "assets/ui/items/identify.wav";
pub const SFX_INVITATION_OR_LEVELUP: &str = "assets/ui/trade/invitation.wav";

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
    if base.contains('城') || base.contains('府') || base.contains('岛') || base.contains('殿')
    {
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

/// Pure stateful BGM + world SFX coordinator owned by `GameCore`.
#[derive(Debug)]
pub struct NativeAudioController {
    pub music_enabled: bool,
    pub sound_enabled: bool,
    pub desired_bgm_uri: String,
    craft_sound_serial: Option<u32>,
    prev_open_requests: usize,
    prev_level: Option<i64>,
}

impl Default for NativeAudioController {
    fn default() -> Self {
        Self {
            music_enabled: true,
            sound_enabled: true,
            desired_bgm_uri: format!("assets/audio/music/{TITLE_TRACK}"),
            craft_sound_serial: None,
            prev_open_requests: 0,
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
        open_requests: usize,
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
            self.prev_open_requests = 0;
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
        if open_requests > self.prev_open_requests && sound_enabled {
            enqueue_sfx(SFX_INVITATION_OR_LEVELUP, 0.70);
        }
        self.prev_open_requests = open_requests;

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

#[cfg(test)]
mod tests;
