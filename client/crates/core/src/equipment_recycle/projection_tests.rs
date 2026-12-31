use super::class_rewards;
use crate::i18n::{with_ui_locale, Locale};
use crate::v3_ui::format_money_zh;

fn percent(ppm: &serde_json::Value) -> String {
    format!("{}%", ppm.as_u64().unwrap() as f64 / 10_000.0)
}

#[test]
fn the_rewards_shown_are_those_of_the_rules() {
    // Arrange
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/items/equipment_recycle.json");
    let rules = std::fs::read_to_string(path).expect("the rules");
    let rules: serde_json::Value = serde_json::from_str(&rules).expect("JSON");

    // Act
    let shown = with_ui_locale(Locale::ZhCn, class_rewards);

    // Assert
    for (line, class) in shown.iter().zip(rules["classes"].as_array().unwrap()) {
        let money = class["gold"].as_u64().unwrap();
        let mut parts = vec![
            format!("— {}钱", format_money_zh(money).replace('钱', "")),
            format!(" {}元神", class["numen"]),
            format!(" {}强化宝石", percent(&class["enhance_gem_ppm"])),
        ];
        if class["inlay_gem_ppm"] != 0 {
            parts.push(format!(" {}属性宝石", percent(&class["inlay_gem_ppm"])));
        }
        for part in parts {
            assert!(line.contains(&part), "{line} lacks {part}");
        }
    }
}
