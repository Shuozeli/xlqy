//! The state and the messages of 3.0 in English.

use std::path::Path;

use super::outbound::localize_frame;
use super::*;
use crate::v3::codec::{
    decode_state_frame, encode_state_frame, V3AffixWire, V3EquipItemWire, V3MapRecWire,
    V3StateWire, V3TitleEntryWire,
};
use crate::v3::config::V3ConfigBundle;

fn rules() -> V3ConfigBundle {
    V3ConfigBundle::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3"))
        .expect("data/v3")
}

/// A state with the texts of `data/v3` a character can meet.
fn state(rules: &V3ConfigBundle) -> V3StateWire {
    V3StateWire {
        message: crate::tr!(
            "一键回收 {} 件装备，获得 {} 钱、{} 元神{}",
            3,
            "12万5千",
            40,
            ""
        ),
        period_label: rules.dynamic_rates.schedules.holiday.label.clone(),
        equips: vec![V3EquipItemWire {
            item_uid: 7,
            name: "青锋剑".into(),
            affixes: vec![V3AffixWire {
                stat_id: "crit_rate".into(),
                label: "暴击率 +5%".into(),
                value: 5,
                gold: true,
            }],
            ..Default::default()
        }],
        titles: rules
            .titles
            .titles
            .iter()
            .map(|title| V3TitleEntryWire {
                id: title.id.clone(),
                name: title.name.clone(),
                description: title.description.clone(),
                condition_text: title.condition_text.clone(),
                bonus_summary: title.bonus.format_zh(),
                ..Default::default()
            })
            .collect(),
        map_recommendations: rules
            .map_policy
            .maps
            .iter()
            .map(|map| V3MapRecWire {
                map_name: map.map_name.clone(),
                tier_label: map.tier_label.clone(),
                material_tier_label: map.material_tier_label.clone(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_chinese_session_keeps_the_bytes_of_the_state() {
    // Arrange
    let frame = encode_state_frame(&state(&rules()));

    // Act
    let sent = localize_frame(Locale::ZhCn, frame.clone());

    // Assert
    assert_eq!(sent, frame);
}

#[test]
fn the_state_is_sent_in_english_and_its_names_stay_the_keys() {
    // Arrange
    let source = state(&rules());

    // Act
    let sent = localize_frame(Locale::En, encode_state_frame(&source));

    // Assert
    let shown = decode_state_frame(&sent).expect("state");
    assert!(shown.message.contains("125,000"), "{}", shown.message);
    assert!(!text::contains_cjk(&shown.message), "{}", shown.message);
    assert!(
        !text::contains_cjk(&shown.period_label),
        "{}",
        shown.period_label
    );
    assert_eq!(shown.equips, source.equips);
    for (title, own) in shown.titles.iter().zip(&source.titles) {
        assert_eq!(title.name, own.name);
        for text in [
            &title.description,
            &title.condition_text,
            &title.bonus_summary,
        ] {
            assert!(!text::contains_cjk(text), "{text}");
        }
    }
    for (map, own) in shown
        .map_recommendations
        .iter()
        .zip(&source.map_recommendations)
    {
        assert_eq!(map.map_name, own.map_name);
        for text in [&map.tier_label, &map.material_tier_label] {
            assert!(!text::contains_cjk(text), "{text}");
        }
    }
}

#[test]
fn every_name_of_the_rules_has_an_english_one() {
    // Arrange
    let rules = rules();

    // Act
    let missing: Vec<&str> = rules
        .names()
        .filter(|name| display_name(Locale::En, name).is_none())
        .collect();

    // Assert
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn a_boss_announcement_names_the_map_in_the_place_to_walk_to() {
    // Arrange
    let line = crate::v3::world_boss::format_boss_spawn_announcement(
        "武当魔尊",
        "武当山",
        [1280, 960],
        false,
    );

    // Act
    let english = system_text_match(Locale::En, &line).expect("template");

    // Assert
    assert!(!text::contains_cjk(&english), "{english}");
    let map = display_name(Locale::En, "武当山").expect("map");
    assert!(
        english.contains(&format!("[{map} (1280, 960)]")),
        "{english}"
    );
}

#[test]
fn counted_names_attributes_and_money_in_a_message_are_english() {
    // Arrange
    let salve = display_name(Locale::En, "金创药").expect("item");
    let crit = display_name(Locale::En, "暴击率").expect("attribute");

    // Act
    let shown = [
        "金创药×3、12万5千钱",
        "暴击率 +5%",
        "路人甲×3",
        "路人甲 +5%",
    ]
    .map(|value| argument_display_names(Locale::En, value).map(Cow::into_owned));

    // Assert
    assert_eq!(shown[0], Some(format!("{salve} x3, 125,000 coins")));
    assert_eq!(shown[1], Some(format!("{crit} +5%")));
    assert_eq!(shown[2..], [None, None]);
}
