use super::*;
use crate::{reduce as reduce_ui, ScreenMode, UiEvent};

#[test]
fn world_zoom_defaults_to_seventy_percent_and_is_not_a_player_choice() {
    // Arrange
    let model = UiModel::default();

    // Act
    let zoom = model.settings.world_zoom;

    // Assert: decision 35 (owner, 2026-11-25) moved the default from 80%.
    assert_eq!(zoom, WorldZoom::Seventy);
    assert_eq!(zoom.factor(), 0.7);
    assert_eq!(model.settings.chosen_world_zoom(), None);
}

#[test]
fn world_zoom_offers_every_step_from_one_hundred_down_to_fifty() {
    // Arrange
    let expected = [100, 90, 80, 70, 60, 50];

    // Act
    let percents = WorldZoom::ALL.map(WorldZoom::percent);

    // Assert
    assert_eq!(percents, expected);
    assert_eq!(WorldZoom::Fifty.factor(), 0.5);
    assert_eq!(WorldZoom::Sixty.factor(), 0.6);
}

#[test]
fn world_zoom_steps_round_trip_through_their_percent() {
    // Arrange
    let percents = [100, 90, 80, 70, 60, 50];

    // Act
    let zooms: Vec<_> = percents.into_iter().map(WorldZoom::from_percent).collect();

    // Assert
    assert_eq!(zooms, WorldZoom::ALL.map(Some).to_vec());
    assert_eq!(WorldZoom::from_percent(75), None);
    assert_eq!(WorldZoom::from_percent(0), None);
    assert_eq!(WorldZoom::from_percent(40), None);
}

#[test]
fn every_system_option_belongs_to_exactly_one_section() {
    // Arrange
    let listed: Vec<SystemOption> = SettingsSection::ALL
        .into_iter()
        .flat_map(|section| section.options().iter().copied())
        .collect();

    // Act
    let missing: Vec<_> = SystemOption::ALL
        .into_iter()
        .filter(|option| listed.iter().filter(|listed| *listed == option).count() != 1)
        .collect();

    // Assert
    assert!(missing.is_empty(), "options not listed exactly once: {missing:?}");
    assert_eq!(listed.len(), SystemOption::ALL.len());
}

#[test]
fn set_world_zoom_event_changes_only_the_zoom_and_records_the_choice() {
    // Arrange
    let mut model = UiModel::default();
    let options = model.system_options;

    // Act
    reduce_ui(
        &mut model,
        UiEvent::SystemSettings(SystemSettingsEvent::SetWorldZoom(WorldZoom::Fifty)),
    );

    // Assert
    assert_eq!(model.settings.world_zoom, WorldZoom::Fifty);
    assert_eq!(model.settings.chosen_world_zoom(), Some(WorldZoom::Fifty));
    assert_eq!(model.system_options, options);
}

#[test]
fn choosing_the_default_step_is_still_a_player_choice() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    reduce_ui(
        &mut model,
        UiEvent::SystemSettings(SystemSettingsEvent::SetWorldZoom(WorldZoom::default())),
    );

    // Assert: a later default change must not move this player.
    assert_eq!(model.settings.chosen_world_zoom(), Some(WorldZoom::Seventy));
}

#[test]
fn restoring_a_stored_zoom_applies_it_or_keeps_the_default() {
    // Arrange
    let mut chosen = SystemSettings::default();
    let mut untouched = SystemSettings::default();

    // Act
    chosen.restore_world_zoom(Some(WorldZoom::Sixty));
    untouched.restore_world_zoom(None);

    // Assert
    assert_eq!((chosen.world_zoom, chosen.chosen_world_zoom()), (WorldZoom::Sixty, Some(WorldZoom::Sixty)));
    assert_eq!((untouched.world_zoom, untouched.chosen_world_zoom()), (WorldZoom::Seventy, None));
}

#[test]
fn select_section_event_switches_the_shown_section() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    reduce_ui(
        &mut model,
        UiEvent::SystemSettings(SystemSettingsEvent::SelectSection(SettingsSection::Game)),
    );

    // Assert
    assert_eq!(model.settings.section, SettingsSection::Game);
}

#[test]
fn reset_defaults_restores_options_screen_mode_and_zoom() {
    // Arrange
    let mut model = UiModel::default();
    model.system_options[SystemOption::Sound.index()] = false;
    model.system_options[SystemOption::TradeEnabled.index()] = true;
    model.settings.restore_world_zoom(Some(WorldZoom::Full));
    model.screen_mode = ScreenMode::Windowed;

    // Act
    reduce_ui(&mut model, UiEvent::SystemSettings(SystemSettingsEvent::ResetDefaults));

    // Assert: 恢复默认 also forgets the choice, so the default applies again.
    assert_eq!(model.system_options, UiModel::default().system_options);
    assert_eq!(model.settings.world_zoom, WorldZoom::Seventy);
    assert_eq!(model.settings.chosen_world_zoom(), None);
    assert_eq!(model.screen_mode, ScreenMode::Fullscreen);
}

#[test]
fn ui_scale_defaults_to_the_source_size_and_is_not_a_player_choice() {
    // Arrange
    let model = UiModel::default();

    // Act
    let scale = model.settings.ui_scale;

    // Assert: decision 37 keeps every existing player at 100%.
    assert_eq!(scale, UiScale::Full);
    assert_eq!(scale.factor(), 1.0);
    assert_eq!(model.settings.chosen_ui_scale(), None);
}

#[test]
fn ui_scale_offers_seventy_to_one_hundred_twenty_percent() {
    // Arrange
    let expected = [70, 80, 90, 100, 110, 120];

    // Act
    let percents = UiScale::ALL.map(UiScale::percent);

    // Assert
    assert_eq!(percents, expected);
    assert_eq!(UiScale::Seventy.factor(), 0.7);
    assert_eq!(UiScale::OneTwenty.factor(), 1.2);
}

#[test]
fn ui_scale_steps_round_trip_through_their_percent() {
    // Arrange
    let percents = [70, 80, 90, 100, 110, 120];

    // Act
    let scales: Vec<_> = percents.into_iter().map(UiScale::from_percent).collect();

    // Assert
    assert_eq!(scales, UiScale::ALL.map(Some).to_vec());
    assert_eq!(UiScale::from_percent(60), None);
    assert_eq!(UiScale::from_percent(130), None);
    assert_eq!(UiScale::from_percent(105), None);
}

#[test]
fn set_ui_scale_event_changes_only_the_ui_scale() {
    // Arrange
    let mut model = UiModel::default();
    let zoom = model.settings.world_zoom;

    // Act
    reduce_ui(&mut model, UiEvent::SystemSettings(SystemSettingsEvent::SetUiScale(UiScale::Eighty)));

    // Assert: the world zoom is independent of the UI scale.
    assert_eq!(model.settings.ui_scale, UiScale::Eighty);
    assert_eq!(model.settings.chosen_ui_scale(), Some(UiScale::Eighty));
    assert_eq!(model.settings.world_zoom, zoom);
    assert_eq!(model.settings.chosen_world_zoom(), None);
}

#[test]
fn set_world_zoom_event_leaves_the_ui_scale_alone() {
    // Arrange
    let mut model = UiModel::default();
    model.settings.restore_ui_scale(Some(UiScale::OneTwenty));

    // Act
    reduce_ui(&mut model, UiEvent::SystemSettings(SystemSettingsEvent::SetWorldZoom(WorldZoom::Fifty)));

    // Assert
    assert_eq!(model.settings.ui_scale, UiScale::OneTwenty);
}

#[test]
fn reset_defaults_restores_the_ui_scale_to_one_hundred_percent() {
    // Arrange
    let mut model = UiModel::default();
    model.settings.restore_ui_scale(Some(UiScale::Seventy));

    // Act
    reduce_ui(&mut model, UiEvent::SystemSettings(SystemSettingsEvent::ResetDefaults));

    // Assert
    assert_eq!(model.settings.ui_scale, UiScale::Full);
    assert_eq!(model.settings.chosen_ui_scale(), None);
}

#[test]
fn a_player_who_picked_no_pictures_follows_the_default_of_the_client() {
    // Arrange
    let mut untouched = UiModel::default();
    let mut chosen = UiModel::default();
    chosen.settings.restore_art(Some(ArtSet::Original));

    // Act
    untouched.settings.set_default_art(ArtSet::Enlarged);
    chosen.settings.set_default_art(ArtSet::Enlarged);
    let stored = prefs::encode(&prefs::current(&untouched));

    // Assert: the default is never stored as a choice.
    assert_eq!((untouched.settings.art, chosen.settings.art), (ArtSet::Enlarged, ArtSet::Original));
    assert!(!stored.contains("art="), "{stored}");
}

#[test]
fn resetting_the_settings_returns_to_the_pictures_of_the_client() {
    // Arrange
    let mut model = UiModel::default();
    model.settings.set_default_art(ArtSet::Enlarged);
    model.settings.restore_art(Some(ArtSet::Original));

    // Act
    reduce_ui(&mut model, UiEvent::SystemSettings(SystemSettingsEvent::ResetDefaults));

    // Assert
    assert_eq!((model.settings.art, model.settings.chosen_art()), (ArtSet::Enlarged, None));
}
