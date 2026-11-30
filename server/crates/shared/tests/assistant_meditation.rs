use xlqy3_shared::assistant_meditation::{Config, Rule};

#[test]
fn missing_rows_keep_execution_disabled_not_first_open_ui_defaults() {
    // Arrange
    let stored = r#"{"enabled":false}"#;
    // Act
    let config: Config = serde_json::from_str(stored).unwrap();
    // Assert
    assert_eq!(config, Config::default());
    assert_eq!(
        config.life,
        Rule {
            enabled: false,
            threshold_percent: 50
        }
    );
}

#[test]
fn editable_percent_is_preserved_without_suggestion_clamping() {
    // Arrange
    let config = Config {
        enabled: true,
        life: Rule {
            enabled: true,
            threshold_percent: 137,
        },
        mana: Rule {
            enabled: true,
            threshold_percent: -5,
        },
        ..Default::default()
    };
    // Act
    let decoded: Config = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
    // Assert
    assert_eq!(decoded, config);
}

#[test]
fn medicine_fields_are_not_accepted_as_meditation_settings() {
    // Arrange
    let stored = r#"{"enabled":true,"threshold_percent":20,"interval_seconds":2,"item_name":"药"}"#;
    // Act
    let result = serde_json::from_str::<Rule>(stored);
    // Assert
    assert!(result.is_err());
}
