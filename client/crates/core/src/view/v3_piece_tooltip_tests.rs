use super::*;
use crate::item_hint::hint_lines;
use crate::v3_ui::UiAffixLine;
use crate::{ItemDef, ItemKind, ItemReq, ItemStats};

fn world() -> WorldSnapshot {
    let staff = ItemDef {
        definition_id: "item/staff".into(),
        name: "寒戈杖".into(),
        kind: ItemKind::Weapon,
        equip_slot: 6,
        req: ItemReq { level: 60, profession: 2, ..Default::default() },
        stats: ItemStats {
            attack: [100, 40, 0, 0, 0, 0],
            accuracy: 30,
            durability_max: 100,
            ..Default::default()
        },
        source_cost: Some(5_000),
        ..Default::default()
    };
    WorldSnapshot { item_defs: vec![staff].into(), ..Default::default() }
}

/// As `S2cV3State` names it: the number is in the label too.
fn affix(label: &str, value: i32, is_gold: bool) -> UiAffixLine {
    UiAffixLine {
        id: String::new(),
        label: format!("{label} +{value}%"),
        value,
        unit: String::new(),
        is_gold,
    }
}

fn staff(tier: u8) -> UiEquipEntry {
    UiEquipEntry {
        item_uid: 7,
        name: "寒戈杖".into(),
        tier,
        level: 60,
        affixes: vec![affix("攻击吸血", 6, true), affix("暴击率", 7, false)],
        ..Default::default()
    }
}

fn text(piece: &UiEquipEntry) -> Vec<String> {
    let tooltip = v3_piece_tooltip(&world(), piece).expect("the catalogue knows it");
    hint_lines(&tooltip).into_iter().map(|line| line.text).collect()
}

#[test]
fn a_piece_in_the_30_bag_shows_its_base_attributes_and_what_it_asks() {
    // Act
    let lines = text(&staff(0));

    // Assert: quality 4 of 凡器 is worth 40 %.
    for line in [
        "寒戈杖[武器]",
        "需要职业 儒家",
        "需要等级 60",
        "耐久度 140/140",
        "品质类别 极品凡器",
        "增加命中 42",
        "增加物攻 140",
        "增加法攻 56",
        "★ 天生：攻击吸血 +6%",
        "• 天生：暴击率 +7%",
    ] {
        assert!(lines.iter().any(|shown| shown == line), "no {line} in {lines:?}");
    }
    assert!(!lines.iter().any(|line| line.contains("卖出价格")), "{lines:?}");
}

/// The other half is `a_piece_becomes_the_item_that_the_client_shows_for_it`
/// in the server's `v3_service/gear_tests.rs`.
#[test]
fn it_is_the_item_that_the_server_makes_of_the_piece() {
    // Act
    let shown = v3_piece_tooltip(&world(), &staff(2)).expect("the catalogue knows it");

    // Assert
    assert_eq!((shown.item_class, shown.quality), (2, 4));
    assert_eq!(shown.appearance_flags, 9_999_999);
    assert_eq!((shown.wear, shown.wear_max), (240, 240));
    // 6 + 7 = 13: 火.
    assert_eq!(shown.wu_xing, 4);
}

#[test]
fn stars_and_the_enchantment_of_a_piece_are_shown() {
    // Arrange
    let mut piece = staff(1);
    piece.enhance_stars = 3;
    piece.enchant_label = Some("24h 破军 +4%".into());
    piece.enchant_remaining_secs = 7_200;

    // Act
    let lines = text(&piece);

    // Assert
    assert!(lines.iter().any(|line| line.starts_with("★★★☆")), "{lines:?}");
    assert!(lines.iter().any(|line| line == "◆ 24h附魔：破军 +4%"), "{lines:?}");
}

#[test]
fn a_piece_that_the_catalogue_does_not_know_has_no_hint() {
    // Arrange
    let piece = UiEquipEntry { name: "无名剑".into(), ..Default::default() };

    // Act
    let hint = v3_piece_tooltip(&world(), &piece);

    // Assert
    assert!(hint.is_none());
}

#[test]
fn only_a_quest_ring_with_lines_is_shown_as_tradable() {
    // Arrange
    let silver = ItemDef {
        definition_id: "item/7b55168eae47af9f".into(),
        name: "启缘银戒".into(),
        kind: ItemKind::Ring,
        cannot_trade: true,
        ..Default::default()
    };
    let world = WorldSnapshot { item_defs: vec![silver].into(), ..Default::default() };
    let old = crate::world::ItemInstance {
        definition_id: "item/7b55168eae47af9f".into(),
        name: "启缘银戒".into(),
        qty: 1,
        ..Default::default()
    };
    let weekly = crate::world::ItemInstance {
        v3_innate_affixes: vec!["• 天生：暴击率 +7%".into()],
        ..old.clone()
    };

    // Act
    let shown = [&old, &weekly].map(|ring| {
        let tooltip = crate::item_instance_tooltip(&world, ring).expect("the catalogue knows it");
        hint_lines(&tooltip).iter().any(|line| line.text == "不可交易")
    });

    // Assert
    assert_eq!(shown, [true, false]);
}
