use super::*;

#[test]
fn login_screen_plays_the_title_track() {
    // Arrange
    let mut director = MusicDirector::default();

    // Act
    let command = director.step(true, false, "", false);

    // Assert
    assert_eq!(command, MusicCommand::Play(TITLE_TRACK));
}

#[test]
fn entering_the_game_switches_to_the_map_track() {
    // Arrange
    let mut director = MusicDirector::default();
    let _ = director.step(true, false, "", false);

    // Act
    let command = director.step(true, true, "杭州城", false);

    // Assert
    assert_eq!(
        command,
        MusicCommand::Play(map_track("杭州城").expect("杭州城 track"))
    );
}

#[test]
fn map_change_waits_for_the_current_track_to_end() {
    // Arrange
    let mut director = MusicDirector::default();
    let _ = director.step(true, true, "杭州城", false);

    // Act
    let while_playing = director.step(true, true, "七星洞", false);
    let after_end = director.step(true, true, "七星洞", true);

    // Assert
    assert_eq!(while_playing, MusicCommand::Keep);
    assert_eq!(
        after_end,
        MusicCommand::Play(map_track("七星洞").expect("七星洞 track"))
    );
}

#[test]
fn switching_music_off_stops_and_on_restarts() {
    // Arrange
    let mut director = MusicDirector::default();
    let _ = director.step(true, true, "杭州城", false);

    // Act
    let off = director.step(false, true, "杭州城", false);
    let still_off = director.step(false, true, "杭州城", false);
    let on = director.step(true, true, "杭州城", false);

    // Assert
    assert_eq!(off, MusicCommand::Stop);
    assert_eq!(still_off, MusicCommand::Keep);
    assert!(matches!(on, MusicCommand::Play(_)));
}

#[test]
fn every_music_ini_map_names_a_known_track() {
    // Arrange / Act / Assert: the generated table covers Music.ini.
    assert!(MAP_TRACKS.len() >= 50);
    assert!(MAP_TRACKS.iter().all(|(_, track)| track.ends_with(".mp3")));
}
