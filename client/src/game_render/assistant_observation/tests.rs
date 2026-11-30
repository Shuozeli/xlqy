use super::{
    chat_config_report, efficiency_config_report, escape_config_report, medicine_config_report,
    meditation_config_report,
};
use xlqy_core::assistant::{chat, escape, medicine, meditation, protection::EfficiencyConfig};

#[test]
fn efficiency_report_exposes_both_fields_needed_by_browser_e2e() {
    // Arrange
    let config = EfficiencyConfig {
        enabled: true,
        interval_seconds: 20,
    };

    // Act
    let report = efficiency_config_report(&config);

    // Assert
    assert!(report.enabled);
    assert_eq!(report.interval_seconds, 20);
}

#[test]
fn medicine_report_preserves_source_numeric_fields_and_item_identity() {
    // Arrange
    let config = medicine::Config {
        enabled: true,
        life: medicine::Rule {
            enabled: true,
            threshold_percent: 37,
            interval_seconds: 9,
            item_name: "金创药".into(),
        },
        ..Default::default()
    };

    // Act
    let report = medicine_config_report(&config);

    // Assert
    assert!(report.enabled);
    assert!(report.life.enabled);
    assert_eq!(report.life.threshold_percent, 37);
    assert_eq!(report.life.interval_seconds, 9);
    assert_eq!(report.life.item_name, "金创药");
}

#[test]
fn meditation_report_preserves_each_resource_rule() {
    // Arrange
    let config = meditation::Config {
        enabled: true,
        mana: meditation::Rule {
            enabled: true,
            threshold_percent: 23,
        },
        ..Default::default()
    };

    // Act
    let report = meditation_config_report(&config);

    // Assert
    assert!(report.enabled);
    assert!(report.mana.enabled);
    assert_eq!(report.mana.threshold_percent, 23);
}

#[test]
fn escape_report_preserves_enabled_rarity_toggles() {
    // Arrange
    let config = escape::Config {
        enabled: true,
        green: true,
        blue: false,
        purple: true,
        gold: false,
    };

    // Act
    let report = escape_config_report(&config);

    // Assert
    assert!(report.enabled);
    assert!(report.green);
    assert!(!report.blue);
    assert!(report.purple);
    assert!(!report.gold);
}

#[test]
fn chat_report_borrows_the_exact_saved_lines() {
    // Arrange
    let config = chat::Config {
        enabled: true,
        channel: 3,
        interval_seconds: 45,
        lines: vec!["组队刷试炼".into(), "杭州集合".into()],
    };

    // Act
    let report = chat_config_report(&config);

    // Assert
    assert!(report.enabled);
    assert_eq!(report.channel, 3);
    assert_eq!(report.interval_seconds, 45);
    assert_eq!(report.lines, ["组队刷试炼", "杭州集合"]);
}
