//! Each skill stage sounds once, when it starts.

use std::collections::HashSet;

use super::sound;

/// Started stages remembered before the finished ones are forgotten: hours
/// of fighting must not keep every cast's key.
const MAX_PLAYED: usize = 1024;

/// `sounds`: (stage key, sound URL, gain) of every stage now on screen. A
/// stage that starts while sound is off or the window is minimised stays
/// silent for good.
pub(super) fn play_started(
    played: &mut HashSet<String>,
    sounds: Vec<(String, String, f32)>,
    enabled: bool,
) {
    if played.len() > MAX_PLAYED {
        played.retain(|key| sounds.iter().any(|(sounding, ..)| sounding == key));
    }
    for (key, url, gain) in sounds {
        if played.insert(key) && enabled {
            sound::play(&url, gain);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(key: &str) -> Vec<(String, String, f32)> {
        vec![(key.into(), "a.mp3".into(), 1.0)]
    }

    #[test]
    fn hours_of_casts_keep_a_bounded_number_of_keys() {
        // Arrange
        let mut played = HashSet::new();

        // Act
        for cast in 0..MAX_PLAYED * 5 {
            play_started(&mut played, stage(&format!("cast-{cast}")), false);
        }

        // Assert
        assert!(played.len() <= MAX_PLAYED + 1, "{}", played.len());
    }

    #[test]
    fn a_stage_still_on_screen_is_not_forgotten() {
        // Arrange
        let mut played: HashSet<String> =
            (0..=MAX_PLAYED).map(|cast| format!("old-{cast}")).collect();
        played.insert("flying".into());

        // Act
        play_started(&mut played, stage("flying"), false);

        // Assert
        assert_eq!(played, HashSet::from(["flying".to_string()]));
    }
}
