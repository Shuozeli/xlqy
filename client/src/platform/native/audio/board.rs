//! What is playing: one music track and a small pool of voices per effect,
//! all feeding one mixer. Knows nothing about the device, so tests can pull
//! the mixed samples themselves.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use rodio::mixer::Mixer;
use rodio::{Decoder, Player};

use crate::game_render::vfx::sound::{choose_voice, Voice};

/// The browser build's music volume.
const MUSIC_GAIN: f32 = 0.6;

type Bytes = Arc<[u8]>;
type Load = dyn Fn(&str) -> Option<Vec<u8>> + Send;

#[derive(Default)]
struct Effect {
    /// `None`: the file could not be read; it stays silent.
    bytes: Option<Bytes>,
    voices: Vec<Player>,
}

pub(super) struct Board {
    load: Box<Load>,
    /// 1, or 0 for `XLQY_MUTE=1`.
    master: f32,
    mixer: Option<Mixer>,
    track: Option<String>,
    music: Option<Player>,
    effects: HashMap<String, Effect>,
    held: bool,
}

impl Board {
    pub(super) fn new(load: Box<Load>, master: f32) -> Self {
        Self {
            load,
            master,
            mixer: None,
            track: None,
            music: None,
            effects: HashMap::new(),
            held: false,
        }
    }

    /// A (new) output device. The current track starts over on it.
    pub(super) fn connect(&mut self, mixer: Mixer) {
        self.mixer = Some(mixer);
        for effect in self.effects.values_mut() {
            effect.voices.clear();
        }
        self.music = None;
        if let Some(track) = self.track.clone() {
            self.play_music(track);
        }
    }

    pub(super) fn disconnect(&mut self) {
        self.mixer = None;
        self.music = None;
        for effect in self.effects.values_mut() {
            effect.voices.clear();
        }
    }

    pub(super) fn play_music(&mut self, track: String) {
        self.music = None;
        if let Some(mixer) = &self.mixer {
            match (self.load)(&track).map(|bytes| decoder(bytes.into())) {
                Some(Ok(source)) => {
                    let player = Player::connect_new(mixer);
                    player.set_volume(MUSIC_GAIN * self.master);
                    if self.held {
                        player.pause();
                    }
                    player.append(source);
                    self.music = Some(player);
                }
                Some(Err(error)) => eprintln!("[audio] {track}: {error}"),
                None => eprintln!("[audio] {track}: unavailable"),
            }
        }
        self.track = Some(track);
    }

    pub(super) fn stop_music(&mut self) {
        self.music = None;
        self.track = None;
    }

    /// The track that was playing has reached its end.
    pub(super) fn music_ended(&self) -> bool {
        self.music.as_ref().is_some_and(Player::empty)
    }

    pub(super) fn hold(&mut self) {
        self.held = true;
        if let Some(music) = &self.music {
            music.pause();
        }
        for effect in self.effects.values_mut() {
            effect.voices.clear();
        }
    }

    pub(super) fn resume(&mut self) {
        self.held = false;
        if let Some(music) = &self.music {
            music.play();
        }
    }

    pub(super) fn preload(&mut self, reference: &str) {
        if !self.effects.contains_key(reference) {
            let bytes = (self.load)(reference).map(Bytes::from);
            if bytes.is_none() {
                eprintln!("[audio] {reference}: unavailable");
            }
            let effect = Effect {
                bytes,
                voices: Vec::new(),
            };
            self.effects.insert(reference.to_owned(), effect);
        }
    }

    pub(super) fn play_effect(&mut self, reference: &str, gain: f32) {
        if self.held {
            return;
        }
        self.preload(reference);
        let (Some(mixer), Some(effect)) = (&self.mixer, self.effects.get_mut(reference)) else {
            return;
        };
        let Some(bytes) = effect.bytes.clone() else {
            return;
        };
        let playing: Vec<bool> = effect.voices.iter().map(|voice| !voice.empty()).collect();
        let index = match choose_voice(&playing) {
            Voice::Reuse(index) => index,
            Voice::Create => {
                effect.voices.push(Player::connect_new(mixer));
                effect.voices.len() - 1
            }
            Voice::Drop => return,
        };
        match decoder(bytes) {
            Ok(source) => {
                let voice = &effect.voices[index];
                voice.set_volume(gain.clamp(0.0, 1.0) * self.master);
                voice.append(source);
            }
            Err(error) => {
                eprintln!("[audio] {reference}: {error}");
                effect.bytes = None;
            }
        }
    }
}

fn decoder(bytes: Bytes) -> Result<Decoder<Cursor<Bytes>>, rodio::decoder::DecoderError> {
    let length = bytes.len() as u64;
    Decoder::builder()
        .with_data(Cursor::new(bytes))
        .with_byte_len(length)
        .build()
}
