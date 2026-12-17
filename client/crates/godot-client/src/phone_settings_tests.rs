use super::*;

fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("xlqy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_chosen_language_survives_a_restart() {
    // Arrange
    let dir = folder("locale");
    // Act
    remember_locale(Some(&dir), Locale::En);
    let after = remembered_locale(Some(&dir));
    // Assert
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(after, Locale::En);
}

#[test]
fn nothing_chosen_is_chinese() {
    // Arrange
    let dir = folder("no-locale");
    std::fs::write(dir.join(LOCALE_FILE), "klingon").unwrap();
    // Act
    let locales = [remembered_locale(None), remembered_locale(Some(&dir))];
    // Assert
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(locales, [Locale::ZhCn, Locale::ZhCn]);
}

#[test]
fn a_switch_without_effect_is_not_offered() {
    // Arrange
    let model = ui::UiModel::default();
    // Act
    let rows = option_rows(&model);
    // Assert: 26 options, 7 not on the phone; `idx` still names the option.
    assert_eq!(rows.len(), SystemOption::ALL.len() - NOT_ON_PHONE.len());
    for row in &rows {
        let option = SystemOption::ALL[row["idx"].as_u64().unwrap() as usize];
        assert!(!NOT_ON_PHONE.contains(&option));
        assert_eq!(row["label"], option.label());
    }
}

#[test]
fn the_hud_follows_the_minimap_and_chat_switches() {
    // Arrange
    let mut model = ui::UiModel::default();
    let before = look(&model);
    // Act
    for option in [SystemOption::MinimapVisible, SystemOption::MinimapNpcs, SystemOption::ChatBackground] {
        ui::reduce(&mut model, ui::UiEvent::ToggleSystemOption(option));
    }
    let after = look(&model);
    // Assert
    for key in ["minimap", "minimapNpcs", "chatBackground"] {
        assert_ne!(before[key], after[key], "{key}");
    }
    assert_eq!(before["minimapCoords"], after["minimapCoords"]);
}

#[test]
fn only_an_offered_ui_scale_is_set() {
    // Arrange
    let asked = [100, 80, 120, 70, 85];
    // Act
    let steps = asked.map(ui_scale);
    // Assert
    assert_eq!(steps, [Some(UiScale::Full), Some(UiScale::Eighty), None, None, None]);
}
