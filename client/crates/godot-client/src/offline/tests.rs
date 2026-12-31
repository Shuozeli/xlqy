use super::archive::read_hash;
use super::archive::APK_ARCHIVE;
use super::*;

fn apk(hash: &str) -> Candidate {
    Candidate {
        source: ArchiveSource::Apk(APK_ARCHIVE.into()),
        hash: hash.into(),
    }
}

fn update(hash: &str) -> Candidate {
    Candidate {
        source: ArchiveSource::File(PathBuf::from("/files/logic/versions/7/offline-data.tgz")),
        hash: hash.into(),
    }
}

#[test]
fn the_archive_matching_the_library_is_chosen() {
    // Arrange
    let found = [update("bbbb"), apk("aaaa")];

    // Act
    let chosen = choose_archive(&found, Some("aaaa"));

    // Assert
    assert_eq!(chosen, Ok(apk("aaaa")));
}

#[test]
fn an_update_archive_wins_when_it_matches() {
    // Arrange
    let found = [update("bbbb"), apk("aaaa")];

    // Act
    let chosen = choose_archive(&found, Some("bbbb"));

    // Assert
    assert_eq!(chosen, Ok(update("bbbb")));
}

#[test]
fn mismatched_data_is_refused_with_a_clear_message() {
    // Arrange
    let found = [apk("aaaa")];

    // Act
    let chosen = choose_archive(&found, Some("cccc"));

    // Assert
    let error = chosen.unwrap_err();
    assert!(error.contains("版本不一致"), "{error}");
    assert!(error.contains("cccc") && error.contains("aaaa"), "{error}");
}

#[test]
fn development_builds_take_the_first_archive() {
    // Arrange
    let found = [apk("aaaa")];

    // Act
    let chosen = choose_archive(&found, None);

    // Assert
    assert_eq!(chosen, Ok(apk("aaaa")));
}

#[test]
fn a_hash_file_must_hold_only_hex_digits() {
    // Arrange
    let texts = [Some("0123abcd\n".to_owned()), Some("../x".to_owned()), None];

    // Act
    let hashes = texts.map(read_hash);

    // Assert
    assert_eq!(hashes, [Some("0123abcd".to_owned()), None, None]);
}

#[test]
fn the_play_mode_round_trips_and_defaults_to_online() {
    // Arrange
    let dir = std::env::temp_dir().join(format!("xlqy-play-mode-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    // Act
    let fresh = load_play_mode(Some(&dir));
    save_play_mode(Some(&dir), xlqy_app::PlayMode::Offline);
    let saved = load_play_mode(Some(&dir));

    // Assert
    assert_eq!(fresh, xlqy_app::PlayMode::Online);
    let expected = if available() {
        xlqy_app::PlayMode::Offline
    } else {
        xlqy_app::PlayMode::Online
    };
    assert_eq!(saved, expected);
    let _ = std::fs::remove_dir_all(&dir);
}
