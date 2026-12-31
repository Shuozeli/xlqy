//! Sounds that stay ready to play.

use godot::obj::NewGd;
use std::collections::HashMap;

use godot::{
    builtin::PackedByteArray,
    classes::{
        audio_stream_wav::Format as WavFormat, AudioStream, AudioStreamMp3, AudioStreamOggVorbis,
        AudioStreamWav,
    },
    obj::Gd,
};

use super::wav::decode_wav_to_pcm16;
use crate::{apk_pack::NativeAssetStore, package_assets::registry_path};

const MAX_CACHED_SFX_STREAMS: usize = 96;

/// Decoded sound effects kept for the next time; a few long clips must not
/// fill memory before the count does.
const MAX_CACHED_SFX_BYTES: usize = 12 * 1024 * 1024;

/// Resolves & caches `Gd<AudioStream>` objects from `NativeAssetStore`.
#[derive(Default)]
pub struct GodotAudioCache {
    pub(super) sfx_streams: HashMap<String, Gd<AudioStream>>,
    pub(super) sfx_bytes: usize,
    pub(super) failed: std::collections::HashSet<String>,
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
