//! The item hint in an English session (user report 2026-11-19: equipment
//! attribute text stayed Chinese after switching to English).
//!
//! Every kind is built with every attribute the hint can show (强化, 洗练,
//! timed effects, 五行, requirements, pet and food rows); the English lines
//! must hold no CJK ideograph, and the Chinese lines must be unchanged by the
//! English tables. Item names go through the session name table, so the
//! fixtures use names the test can recognise.

use super::*;
use crate::equipment_progression::{InlayStack, InlayStat, RefineLine, RefineStat, RefineTier};
use crate::i18n::{text::contains_cjk, with_ui_locale, Locale};
use crate::item_catalogue::ScaledRestore;
use crate::ItemKind;

const KINDS: [ItemKind; 15] = [
    ItemKind::Hat,
    ItemKind::Adorn,
    ItemKind::Ring,
    ItemKind::Wrist,
    ItemKind::Cloth,
    ItemKind::Shoes,
    ItemKind::Weapon,
    ItemKind::Mount,
    ItemKind::Pet,
    ItemKind::Gem,
    ItemKind::Material,
    ItemKind::Food,
    ItemKind::PetFood,
    ItemKind::Charm,
    ItemKind::Task,
];

/// A tooltip that shows every line its kind can show.
fn full(kind: ItemKind, gender: i64, profession: i64, quality: i64, class: i64) -> ItemTooltip {
    let restore = ScaledRestore {
        flat: 60,
        pct_bp: 400,
        amount: 344,
    };
    ItemTooltip {
        name: "Sword".into(),
        kind,
        qty: 3,
        enchant: 12,
        wear: 0,
        wear_max: 80,
        bound: true,
        quality,
        item_class: class,
        wu_xing: 3,
        appearance_flags: u32::MAX,
        gem_count: 1,
        gem_max: 3,
        pet_level: 5,
        pet_exp: 10,
        pet_life: 50,
        pet_faith: 90,
        sale_price: 100,
        // Owned items draw 卖出价格; the 宝石/材料 fixtures stand for shelf
        // items, which draw 买入价格 instead.
        sell_cost: if matches!(kind, ItemKind::Gem | ItemKind::Material) {
            0
        } else {
            400
        },
        shop_price: 250,
        shop_currency: if kind == ItemKind::Gem {
            crate::ShopCurrency::ItemGold
        } else {
            crate::ShopCurrency::Gold
        },
        attack: [10, 11, 12, 13, 14, 15],
        defend: [20, 21, 22, 23, 24, 25],
        accuracy: 5,
        dodge: 6,
        life: 120,
        thew: 30,
        mana: 40,
        enhance: [1, 2, 3, 4],
        restore: [5, 6, 7, 0],
        fetch: [8, 9, 10, 0],
        luck: 2,
        speed: 3,
        req_level: 30,
        req_base_level: 30,
        req_gender: gender,
        req_profession: profession,
        req_numen: 4,
        req_strength: 5,
        req_celerity: 6,
        req_body: 7,
        req_soul: 8,
        duration_seconds: 5,
        food_restore: [restore; 3],
        cannot_drop: true,
        cannot_trade: true,
        cannot_player_sell: true,
        description: "A plain blade".into(),
        inlay_stacks: vec![
            InlayStack {
                stat: InlayStat::Strength,
                count: 2,
                bonus: 6,
            },
            InlayStack {
                stat: InlayStat::FireAttack,
                count: 3,
                bonus: 24,
            },
        ],
        refine_lines: RefineStat::ALL
            .into_iter()
            .zip(RefineTier::ALL.into_iter().cycle())
            .map(|(stat, tier)| RefineLine {
                stat,
                tier,
                value: 5,
            })
            .collect(),
        expires_at_day: 20_800,
        pet_spring_expires_day: 20_800,
        pet_spring_heal: 30,
        pet_spring_interval_secs: 10,
        pet_aptitude: 2,
        mount_tier: 1,
        ..ItemTooltip::default()
    }
}

/// Every variant of every kind: all genders, professions, qualities and
/// classes, and the unidentified form.
fn every_tooltip() -> Vec<ItemTooltip> {
    let mut tooltips = Vec::new();
    for kind in KINDS {
        for value in 0..5 {
            tooltips.push(full(kind, value % 3, value % 4, value, value));
        }
        tooltips.push(ItemTooltip {
            unidentified: true,
            ..full(kind, 1, 1, 0, 0)
        });
    }
    tooltips
}

fn all_lines(locale: Locale) -> Vec<String> {
    with_ui_locale(locale, || {
        every_tooltip()
            .iter()
            .flat_map(hint_lines)
            .map(|line| line.text)
            .collect()
    })
}

#[test]
fn english_item_hints_have_no_chinese_text() {
    // Arrange
    let locale = Locale::En;

    // Act
    let lines = all_lines(locale);

    // Assert
    let chinese: Vec<&String> = lines.iter().filter(|line| contains_cjk(line)).collect();
    assert!(lines.len() > 500, "only {} lines", lines.len());
    assert!(chinese.is_empty(), "Chinese in English hints:\n{chinese:#?}");
}

#[test]
fn english_item_hint_lines_fit_the_132_px_panel() {
    // Arrange
    let locale = Locale::En;

    // Act
    let lines = all_lines(locale);

    // Assert: 22 song12 ASCII cells per line.
    let wide: Vec<&String> = lines.iter().filter(|line| line.chars().count() > 22).collect();
    assert!(wide.is_empty(), "wider than the hint panel:\n{wide:#?}");
}

#[test]
fn chinese_item_hints_are_unchanged_by_the_english_tables() {
    // Arrange
    let tooltip = full(ItemKind::Weapon, 2, 1, 3, 4);

    // Act
    let lines = with_ui_locale(Locale::ZhCn, || hint_lines(&tooltip));

    // Assert
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert!(texts.contains(&"需要性别 女"));
    assert!(texts.contains(&"需要职业 释家"));
    assert!(texts.contains(&"品质类别 精品神器"));
    assert!(texts.contains(&"洗练：物攻 +5%（普通）"));
    assert!(texts.contains(&"洗练：火系攻击 +5（优秀）"));
}

#[test]
fn english_item_hint_translates_requirements_quality_and_refine_lines() {
    // Arrange
    let tooltip = full(ItemKind::Weapon, 2, 1, 3, 4);

    // Act
    let lines = with_ui_locale(Locale::En, || hint_lines(&tooltip));

    // Assert
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("Female")), "{texts:#?}");
    assert!(texts.iter().any(|t| t.contains("Buddhism")), "{texts:#?}");
    assert!(texts.iter().any(|t| t.contains("Divine Gear")), "{texts:#?}");
    assert!(texts.iter().any(|t| t.contains("Common")), "{texts:#?}");
}

#[test]
fn english_description_wraps_at_words_not_every_ten_characters() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "Salve".into(),
        kind: ItemKind::Obj,
        description: "Restores a little health over a short while".into(),
        ..ItemTooltip::default()
    };

    // Act
    let lines = with_ui_locale(Locale::En, || hint_lines(&tooltip));

    // Assert
    let description: Vec<&str> = lines
        .iter()
        .filter(|line| line.tone == HintTone::Description)
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(description, ["Restores a little", "health over a short", "while"]);
}
