use super::*;

#[test]
fn options_screen_mode_and_chosen_zoom_round_trip_through_ini_lines() {
    // Arrange
    let mut options = UiModel::default().system_options;
    options[SystemOption::Sound.index()] = false;
    options[SystemOption::SmoothScroll.index()] = false;
    options[SystemOption::ConfirmItemSale.index()] = true;

    // Act
    let encoded = encode(&(options, ScreenMode::Windowed, Some(WorldZoom::Fifty), None));
    let (decoded, mode, zoom, _) = decode(&encoded);

    // Assert
    assert!(encoded.starts_with("version=2\n"), "{encoded}");
    assert_eq!(decoded, options);
    assert_eq!(mode, ScreenMode::Windowed);
    assert_eq!(zoom, Some(WorldZoom::Fifty));
}

#[test]
fn an_untouched_zoom_is_not_stored_and_follows_the_default() {
    // Arrange
    let model = UiModel::default();

    // Act
    let encoded = encode(&current(&model));
    let mut reloaded = UiModel::default();
    reloaded.settings.restore_world_zoom(decode(&encoded).2);

    // Assert
    assert!(!encoded.contains("world_zoom="), "{encoded}");
    assert_eq!(reloaded.settings.world_zoom, WorldZoom::Seventy);
    assert_eq!(reloaded.settings.chosen_world_zoom(), None);
}

#[test]
fn every_zoom_step_round_trips_and_unknown_steps_keep_the_default() {
    // Arrange
    let options = UiModel::default().system_options;

    // Act
    let decoded: Vec<_> = WorldZoom::ALL
        .into_iter()
        .map(|zoom| decode(&encode(&(options, ScreenMode::Fullscreen, Some(zoom), None))).2)
        .collect();
    let bogus = decode("version=2\nworld_zoom=75\n").2;
    let garbage = decode("version=2\nworld_zoom=big\n").2;

    // Assert
    assert_eq!(decoded, WorldZoom::ALL.map(Some).to_vec());
    assert_eq!(bogus, None);
    assert_eq!(garbage, None);
}

#[test]
fn a_v2_file_keeps_a_chosen_eighty_percent() {
    // Arrange: written by this version after the player picked 80%.
    let stored = "version=2\nscreen_mode=windowed\nworld_zoom=80\n";

    // Act
    let (_, _, zoom, _) = decode(stored);

    // Assert
    assert_eq!(zoom, Some(WorldZoom::Eighty));
}

#[test]
fn legacy_files_without_a_zoom_line_follow_the_new_default() {
    // Arrange: an options file written before 画面缩放 existed.
    let legacy = "opt.3=0\nscreen_mode=windowed\n";

    // Act
    let (_, mode, zoom, _) = decode(legacy);

    // Assert
    assert_eq!(mode, ScreenMode::Windowed);
    assert_eq!(zoom, None);
}

#[test]
fn legacy_eighty_percent_is_the_untouched_old_default_and_migrates() {
    // Arrange: every unversioned save wrote the 80% default, chosen or not.
    let legacy = "opt.3=0\nscreen_mode=windowed\nworld_zoom=80\n";

    // Act
    let (options, mode, zoom, _) = decode(legacy);

    // Assert: the other settings survive; the zoom follows the 70% default.
    assert!(!options[SystemOption::Sound.index()]);
    assert_eq!(mode, ScreenMode::Windowed);
    assert_eq!(zoom, None);
}

#[test]
fn legacy_non_default_zoom_steps_are_player_choices_and_are_kept() {
    // Arrange
    let steps = [100, 90, 70];

    // Act
    let kept: Vec<_> = steps
        .iter()
        .map(|percent| decode(&format!("screen_mode=windowed\nworld_zoom={percent}\n")).2)
        .collect();

    // Assert
    assert_eq!(kept, [Some(WorldZoom::Full), Some(WorldZoom::Ninety), Some(WorldZoom::Seventy)]);
}

#[test]
fn an_unknown_version_fails_closed_to_every_default() {
    // Arrange: a future or corrupt file; nothing in it may be trusted.
    let defaults = UiModel::default();
    let future = "version=3\nopt.3=0\nscreen_mode=windowed\nworld_zoom=50\nui_scale=80\n";
    let corrupt = "version=two\nopt.3=0\nworld_zoom=60\n";

    // Act
    let decoded = [decode(future), decode(corrupt)];

    // Assert
    for (options, mode, zoom, ui_scale) in decoded {
        assert_eq!(options, defaults.system_options);
        assert_eq!(mode, defaults.screen_mode);
        assert_eq!(zoom, None);
        assert_eq!(ui_scale, None);
    }
}

#[test]
fn malformed_or_partial_options_keep_source_defaults() {
    // Arrange
    let defaults = UiModel::default();

    // Act
    let (decoded, mode, _, _) = decode("garbage\nopt.99=1\nopt.3=0\nscreen_mode=bogus\n");

    // Assert
    let mut expected = defaults.system_options;
    expected[SystemOption::Sound.index()] = false;
    assert_eq!(decoded, expected);
    assert_eq!(mode, defaults.screen_mode);
}

#[test]
fn a_chosen_ui_scale_round_trips_as_an_optional_v2_line() {
    // Arrange
    let mut model = UiModel::default();
    model.settings.restore_ui_scale(Some(UiScale::Eighty));

    // Act
    let encoded = encode(&current(&model));
    let (_, _, zoom, ui_scale) = decode(&encoded);

    // Assert: no version bump; the world zoom stays untouched.
    assert!(encoded.starts_with("version=2\n"), "{encoded}");
    assert!(encoded.contains("ui_scale=80\n"), "{encoded}");
    assert_eq!(ui_scale, Some(UiScale::Eighty));
    assert_eq!(zoom, None);
}

#[test]
fn an_untouched_ui_scale_is_not_stored_and_stays_at_one_hundred_percent() {
    // Arrange
    let model = UiModel::default();

    // Act
    let encoded = encode(&current(&model));
    let mut reloaded = UiModel::default();
    reloaded.settings.restore_ui_scale(decode(&encoded).3);

    // Assert
    assert!(!encoded.contains("ui_scale="), "{encoded}");
    assert_eq!(reloaded.settings.ui_scale, UiScale::Full);
    assert_eq!(reloaded.settings.chosen_ui_scale(), None);
}

#[test]
fn every_ui_scale_step_round_trips_and_unknown_steps_keep_the_default() {
    // Arrange
    let options = UiModel::default().system_options;

    // Act
    let decoded: Vec<_> = UiScale::ALL
        .into_iter()
        .map(|scale| decode(&encode(&(options, ScreenMode::Fullscreen, None, Some(scale)))).3)
        .collect();
    let bogus = decode("version=2\nui_scale=75\n").3;
    let too_big = decode("version=2\nui_scale=200\n").3;
    let garbage = decode("version=2\nui_scale=huge\n").3;

    // Assert
    assert_eq!(decoded, UiScale::ALL.map(Some).to_vec());
    assert_eq!((bogus, too_big, garbage), (None, None, None));
}

#[test]
fn ui_scale_and_world_zoom_are_stored_independently() {
    // Arrange
    let options = UiModel::default().system_options;
    let prefs = (options, ScreenMode::Windowed, Some(WorldZoom::Fifty), Some(UiScale::OneTwenty));

    // Act
    let decoded = decode(&encode(&prefs));

    // Assert
    assert_eq!(decoded, prefs);
}

#[test]
fn a_v2_file_written_before_ui_scale_keeps_the_default_scale() {
    // Arrange: 0.8.11/0.8.12 files carry no ui_scale line.
    let stored = "version=2\nscreen_mode=windowed\nworld_zoom=60\n";

    // Act
    let (_, _, zoom, ui_scale) = decode(stored);

    // Assert
    assert_eq!(zoom, Some(WorldZoom::Sixty));
    assert_eq!(ui_scale, None);
}
