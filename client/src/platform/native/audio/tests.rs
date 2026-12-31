//! The mixed samples, pulled without a device.

use std::num::NonZero;

use rodio::mixer::{mixer, MixerSource};

use super::board::Board;

const RATE: u32 = 22_050;

/// A mono 16-bit WAV holding `amplitude` for `frames` samples.
fn wav(amplitude: i16, frames: u32) -> Vec<u8> {
    let data_bytes = frames * 2;
    let mut file = Vec::new();
    file.extend(b"RIFF");
    file.extend((36 + data_bytes).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 2).to_le_bytes());
    file.extend(2u16.to_le_bytes());
    file.extend(16u16.to_le_bytes());
    file.extend(b"data");
    file.extend(data_bytes.to_le_bytes());
    for _ in 0..frames {
        file.extend(amplitude.to_le_bytes());
    }
    file
}

fn board(master: f32) -> (Board, MixerSource) {
    let load = |reference: &str| match reference {
        "long" => Some(wav(16_384, RATE * 10)),
        "short" => Some(wav(16_384, 2_000)),
        _ => None,
    };
    let mut board = Board::new(Box::new(load), master);
    let (input, output) = mixer(NonZero::new(1).unwrap(), NonZero::new(RATE).unwrap());
    board.connect(input);
    (board, output)
}

/// The loudest sample of the next `count`; silence when nothing plays.
fn peak(output: &mut MixerSource, count: usize) -> f32 {
    (0..count)
        .filter_map(|_| output.next())
        .fold(0.0, |peak: f32, sample| peak.max(sample.abs()))
}

#[test]
fn music_plays_at_the_browser_volume_and_stops() {
    // Arrange
    let (mut board, mut output) = board(1.0);

    // Act
    board.play_music("long".into());
    let playing = peak(&mut output, 4_000);
    board.stop_music();
    peak(&mut output, 4_000);
    let stopped = peak(&mut output, 4_000);

    // Assert: half scale times the music gain 0.6.
    assert!((playing - 0.3).abs() < 0.01, "{playing}");
    assert_eq!(stopped, 0.0);
}

#[test]
fn the_end_of_a_track_is_noticed_so_the_next_one_can_start() {
    // Arrange
    let (mut board, mut output) = board(1.0);
    board.play_music("short".into());
    peak(&mut output, 500);
    let during = board.music_ended();

    // Act
    peak(&mut output, 8_000);

    // Assert
    assert!(!during);
    assert!(board.music_ended());
}

#[test]
fn a_minimised_window_is_silent_and_the_music_goes_on_afterwards() {
    // Arrange
    let (mut board, mut output) = board(1.0);
    board.play_music("long".into());
    board.play_effect("long", 0.5);
    peak(&mut output, 1_000);

    // Act
    board.hold();
    board.play_effect("long", 1.0);
    peak(&mut output, 4_000);
    let hidden = peak(&mut output, 4_000);
    board.resume();
    peak(&mut output, 1_000);
    let shown = peak(&mut output, 4_000);

    // Assert
    assert_eq!(hidden, 0.0);
    assert!((shown - 0.3).abs() < 0.01, "only the music: {shown}");
}

#[test]
fn one_effect_never_sounds_more_than_three_times_at_once() {
    // Arrange
    let (mut board, mut output) = board(1.0);

    // Act
    for _ in 0..8 {
        board.play_effect("long", 0.2);
    }
    let loudness = peak(&mut output, 4_000);

    // Assert: three voices of half scale at gain 0.2.
    assert!((loudness - 0.3).abs() < 0.01, "{loudness}");
}

#[test]
fn a_missing_file_is_silent() {
    // Arrange
    let (mut board, mut output) = board(1.0);

    // Act
    board.play_music("missing".into());
    board.play_effect("missing", 1.0);

    // Assert
    assert_eq!(peak(&mut output, 2_000), 0.0);
    assert!(!board.music_ended());
}

#[test]
fn a_new_device_takes_over_the_current_track() {
    // Arrange
    let (mut board, _unplugged) = board(1.0);
    board.play_music("long".into());
    board.disconnect();

    // Act
    let (input, mut output) = mixer(NonZero::new(1).unwrap(), NonZero::new(RATE).unwrap());
    board.connect(input);

    // Assert
    assert!(peak(&mut output, 4_000) > 0.29);
}

/// Every shipped sound file decodes (needs the private `assets/`).
#[test]
fn every_shipped_track_and_effect_decodes() {
    // Arrange
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let files: Vec<_> = ["audio/music", "skills"]
        .iter()
        .filter_map(|directory| std::fs::read_dir(assets.join(directory)).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|kind| kind == "mp3" || kind == "wav")
        })
        .collect();

    // Act
    let silent: Vec<_> = files
        .iter()
        .filter(|path| {
            let bytes = std::fs::read(path).unwrap();
            rodio::Decoder::new(std::io::Cursor::new(bytes))
                .map_or(true, |mut source| source.all(|sample| sample == 0.0))
        })
        .collect();

    // Assert
    assert!(silent.is_empty(), "{silent:?}");
}
