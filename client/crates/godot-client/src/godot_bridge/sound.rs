//! Sounds and music.

use godot::{
    builtin::{Array, GString, VarDictionary},
    classes::AudioStream,
    obj::Gd,
    prelude::*,
};

use super::XlqyBridge;
use crate::audio;

#[godot_api(secondary)]
impl XlqyBridge {
    #[func]
    pub fn poll_audio_frame(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        let music_on = self.core.audio_ctrl.music_enabled;
        let sound_on = self.core.audio_ctrl.sound_enabled;
        d.set("musicEnabled", music_on);
        d.set("soundEnabled", sound_on);
        d.set("bgmUri", self.core.audio_ctrl.desired_bgm_uri.as_str());
        let mut sfx_arr: Array<VarDictionary> = Array::new();
        for ev in audio::drain_sfx(sound_on) {
            let mut item = VarDictionary::new();
            item.set("uri", ev.uri.as_str());
            item.set("gain", ev.gain);
            sfx_arr.push(&item);
        }
        d.set("sfx", &sfx_arr);
        d
    }

    #[func]
    pub fn load_audio_stream(&mut self, uri: GString, looped: bool) -> Option<Gd<AudioStream>> {
        let store = self.store.as_ref()?;
        self.audio_cache
            .load_stream(store, &uri.to_string(), looped)
    }

    #[func]
    pub fn play_ui_sfx(&self, uri: GString, gain: f32) {
        if self.core.audio_ctrl.sound_enabled {
            audio::enqueue_sfx(&uri.to_string(), gain);
        }
    }

    #[func]
    pub fn report_audio_telemetry(
        &self,
        bgm_playing: bool,
        bgm_uri: GString,
        active_sfx_voices: i32,
        total_sfx_played: i64,
    ) {
        audio::update_telemetry(
            self.core.audio_ctrl.music_enabled,
            self.core.audio_ctrl.sound_enabled,
            bgm_playing,
            bgm_uri.to_string(),
            active_sfx_voices.max(0) as u32,
            total_sfx_played.max(0) as u64,
        );
    }
}
