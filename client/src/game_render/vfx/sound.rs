//! Source magic sound rules (`KmMagic::PlaySound`, blade2/src/KmMagic.cpp:
//! 937-947; `KmWavSound`, blade/src/KmWavSound.cpp).
//!
//! * A magic object plays its 发出 sound when it enters MAGIC_MOVE and its
//!   爆炸 sound when it enters MAGIC_BLOW; no state plays a 飞行 sound.
//! * Volume is `-GetDistance(hero) * 4` hundredths of a decibel, where
//!   `GetDistance = sqrt(dx² + 4dy²)`.
//! * Every wav owns `BUFFER_COUNT = 3` DirectSound buffers; a Play while all
//!   three are still playing is dropped, so the 32 rays of 天默人间 or the
//!   nine pieces of a firewall never sound more than three times at once.

use xlqy_core::{source_move_kind, SkillVisualStage};

/// `KmWavSound.h` BUFFER_COUNT.
pub(crate) const SOURCE_VOICES_PER_SOUND: usize = 3;
/// HTML audio gain for a source 0 dB magic sound, balanced against music.
const BASE_GAIN: f32 = 0.5;

/// The presentation's source 发出/爆炸 sound URLs.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StageSounds<'a> {
    pub cast: Option<&'a str>,
    pub explode: Option<&'a str>,
}

/// Sound that starts with `stage`. The 发出 sound belongs to the MOVE (fly)
/// stage; a moving object without a fly image plays it with its SEND image.
pub(crate) fn source_stage_sound<'a>(
    stage: SkillVisualStage,
    move_code: i32,
    has_fly_image: bool,
    sounds: StageSounds<'a>,
) -> Option<&'a str> {
    match stage {
        SkillVisualStage::Fly => sounds.cast,
        SkillVisualStage::Explode => sounds.explode,
        SkillVisualStage::Cast
            if !has_fly_image && source_move_kind(move_code).has_move_stage() =>
        {
            sounds.cast
        }
        SkillVisualStage::Cast => None,
    }
}

/// HTML audio volume for a magic sound `(dx, dy)` world pixels from the hero.
pub(crate) fn source_magic_gain(dx: i32, dy: i32) -> f32 {
    let (dx, dy) = (f64::from(dx), f64::from(dy));
    let distance = (dx * dx + 4.0 * dy * dy).sqrt().floor();
    // DirectSound volume in 1/100 dB, clamped at DSBVOLUME_MIN.
    let centibels = (distance * 4.0).min(10_000.0);
    BASE_GAIN * 10f64.powf(-centibels / 2_000.0) as f32
}

/// `KmWavSound::GetFreeBuffer`: whether another voice of one wav may start
/// while `playing` voices of it are still sounding.
pub(crate) fn source_voice_free(playing: usize) -> bool {
    playing < SOURCE_VOICES_PER_SOUND
}

/// Which pooled voice a play reuses: the first idle one, else a new voice
/// while fewer than `SOURCE_VOICES_PER_SOUND` play, else none (dropped).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Voice {
    Reuse(usize),
    Create,
    Drop,
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn choose_voice(playing: &[bool]) -> Voice {
    if let Some(idle) = playing.iter().position(|playing| !playing) {
        return Voice::Reuse(idle);
    }
    if source_voice_free(playing.len()) {
        Voice::Create
    } else {
        Voice::Drop
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// Decoded voices per wav URL, kept for reuse instead of a new element
    /// (fetch + decode) on every play.
    static VOICES: std::cell::RefCell<std::collections::HashMap<String, Vec<web_sys::HtmlAudioElement>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Cut every sounding voice while the window is minimised. The voices stay
/// pooled; a paused one counts as idle.
#[cfg(target_arch = "wasm32")]
pub(crate) fn silence_if(silent: bool) {
    if !silent {
        return;
    }
    VOICES.with(|voices| {
        for audio in voices.borrow().values().flatten().filter(|audio| !audio.paused()) {
            let _ = audio.pause();
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn silence_if(_silent: bool) {}

/// Fetch and decode one idle voice of `url` ahead of its first play.
#[cfg(target_arch = "wasm32")]
pub(crate) fn preload(url: &str) {
    let url = &crate::runtime_config::asset_urls::media_url(url);
    VOICES.with(|voices| {
        let mut voices = voices.borrow_mut();
        let pool = voices.entry(url.to_owned()).or_default();
        if pool.is_empty() {
            if let Ok(audio) = web_sys::HtmlAudioElement::new_with_src(url) {
                audio.set_preload("auto");
                audio.load();
                pool.push(audio);
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn preload(_url: &str) {}

#[cfg(target_arch = "wasm32")]
pub(crate) fn play(url: &str, gain: f32) {
    let url = &crate::runtime_config::asset_urls::media_url(url);
    VOICES.with(|voices| {
        let mut voices = voices.borrow_mut();
        let pool = voices.entry(url.to_owned()).or_default();
        let playing = pool
            .iter()
            .map(|audio| !audio.ended() && !audio.paused())
            .collect::<Vec<_>>();
        let audio = match choose_voice(&playing) {
            Voice::Reuse(index) => pool[index].clone(),
            Voice::Create => match web_sys::HtmlAudioElement::new_with_src(url) {
                Ok(audio) => {
                    pool.push(audio.clone());
                    audio
                }
                Err(_) => return,
            },
            Voice::Drop => return,
        };
        audio.set_current_time(0.0);
        audio.set_volume(f64::from(gain.clamp(0.0, 1.0)));
        // Awaiting the play promise handles its rejection: a pause before
        // playback starts (AbortError) or the autoplay policy
        // (NotAllowedError) is expected, not an uncaught page error.
        if let Ok(started) = audio.play() {
            wasm_bindgen_futures::spawn_local(async move {
                let _ = wasm_bindgen_futures::JsFuture::from(started).await;
            });
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn play(_url: &str, _gain: f32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_pooled_voice_is_reused_before_creating_another() {
        // Arrange
        let playing = [true, false];

        // Act
        let voice = choose_voice(&playing);

        // Assert
        assert_eq!(voice, Voice::Reuse(1));
    }

    #[test]
    fn play_beyond_the_source_buffer_count_is_dropped() {
        // Arrange
        let playing = [true; SOURCE_VOICES_PER_SOUND];

        // Act
        let voice = choose_voice(&playing);

        // Assert
        assert_eq!(voice, Voice::Drop);
    }

    #[test]
    fn first_play_without_a_preloaded_voice_creates_one() {
        // Arrange
        let playing: [bool; 0] = [];

        // Act
        let voice = choose_voice(&playing);

        // Assert
        assert_eq!(voice, Voice::Create);
    }

    const SOUNDS: StageSounds<'static> = StageSounds {
        cast: Some("cast.wav"),
        explode: Some("explode.wav"),
    };

    #[test]
    fn a_flight_plays_its_send_sound_when_it_starts_flying() {
        // Arrange: 天默人间 is 运动 4 with 发出/爆炸 sounds and no SEND image.

        // Act
        let fly = source_stage_sound(SkillVisualStage::Fly, 4, true, SOUNDS);

        // Assert
        assert_eq!(fly, Some("cast.wav"));
    }

    #[test]
    fn a_send_image_is_silent_when_a_fly_image_follows() {
        // Arrange / Act
        let cast = source_stage_sound(SkillVisualStage::Cast, 10, true, SOUNDS);

        // Assert
        assert_eq!(cast, None);
    }

    #[test]
    fn fixed_and_wall_objects_never_play_the_send_sound() {
        // Arrange / Act: OnFixed/OnLineWall go SEND -> BLOW with 爆炸 only.
        let wall = source_stage_sound(SkillVisualStage::Cast, 27, false, SOUNDS);

        // Assert
        assert_eq!(wall, None);
    }

    #[test]
    fn an_explosion_plays_the_blow_sound() {
        // Arrange / Act
        let explode = source_stage_sound(SkillVisualStage::Explode, 27, false, SOUNDS);

        // Assert
        assert_eq!(explode, Some("explode.wav"));
    }

    #[test]
    fn sound_at_the_hero_plays_at_the_base_gain() {
        // Arrange / Act
        let gain = source_magic_gain(0, 0);

        // Assert
        assert!((gain - BASE_GAIN).abs() < f32::EPSILON);
    }

    #[test]
    fn distance_attenuates_four_centibels_per_source_pixel() {
        // Arrange: dy counts double, so (0, 125) is GetDistance 250 = -10 dB.

        // Act
        let gain = source_magic_gain(0, 125);

        // Assert
        assert!((gain - BASE_GAIN * 10f32.powf(-0.5)).abs() < 1e-4);
    }

    #[test]
    fn a_fourth_overlapping_voice_of_one_wav_is_dropped() {
        // Arrange / Act / Assert
        assert!(source_voice_free(2));
        assert!(!source_voice_free(3));
    }
}
