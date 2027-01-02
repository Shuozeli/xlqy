use std::collections::BTreeSet;
use std::path::PathBuf;

use rand::rngs::mock::StepRng;
use rand::SeedableRng;

use super::*;

fn source_data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

#[test]
fn level_zero_node_rolls_quality_one_about_one_time_in_ten() {
    // Arrange: GetQuality(1, 1, 10) is one GmRandom(1, 10) == 1 draw.
    let mut rng = rand::rngs::SmallRng::seed_from_u64(7);

    // Act
    let scores = (0..10_000)
        .map(|_| source_quality_roll(0, &mut rng))
        .collect::<Vec<_>>();

    // Assert
    let ones = scores.iter().filter(|score| **score == 1).count();
    assert!(scores.iter().all(|score| *score <= 1));
    assert!((800..=1_200).contains(&ones), "{ones}");
}

#[test]
fn gathered_material_keeps_its_rolled_class_and_quality() {
    // Arrange: score 7 is class 1, quality 2 for a kind-10 material.
    let mut material = xlqy3_shared::models::ItemSlot {
        kind: 10,
        ..Default::default()
    };

    // Act
    for score in [6, 7, 8] {
        assert_eq!(
            gathered_quality(material.kind, score, 10),
            GatheredQuality {
                class: 1,
                quality: 2,
                wear_max: 17,
            },
        );
    }
    apply_source_quality(&mut material, 7, 10);

    // Assert
    assert_eq!((material.item_class, material.quality), (1, 2));
    assert_eq!((material.wear_max, material.wear), (17, 17));
}

#[test]
fn gathered_food_drops_its_rolled_quality() {
    // Arrange: InitItemData clears class/quality for kind >= ITEM_FOOD.
    let mut food = xlqy3_shared::models::ItemSlot {
        kind: 11,
        ..Default::default()
    };

    // Act
    apply_source_quality(&mut food, 7, 10);

    // Assert
    assert_eq!((food.item_class, food.quality, food.wear_max), (0, 0, 10));
}

#[test]
fn selected_catalogue_loads_all_resource_tables_and_rewards() {
    let data = source_data();
    let items = ItemCatalogue::load(&data).expect("source items");
    let catalogue =
        SourceGatheringCatalogue::load(&data, &items).expect("source gathering tables");
    assert_eq!(
        catalogue.len(),
        SELECTED_RESOURCE_TABLES + SELECTED_PEEL_TABLES + V3_RESOURCE_TABLES + V3_PEEL_TABLES
    );
    let ore = catalogue
        .rule(EntityInteraction::Dig, "初级矿藏")
        .expect("starter ore");
    assert_eq!(ore.interaction, EntityInteraction::Dig);
    assert_eq!(ore.source_action, 4);
    assert_eq!(ore.skill_id, "生活/挖矿");
    assert_eq!(ore.skill_display_name, "采矿");
    assert_eq!(ore.server_command, "挖矿");
    assert_eq!(ore.ready_seconds, 5);

    let herbs = catalogue
        .rule(EntityInteraction::Gather, "初级药草")
        .expect("starter herbs");
    assert_eq!(herbs.interaction, EntityInteraction::Gather);
    assert_eq!(herbs.source_action, 5);
    assert_eq!(herbs.skill_id, "生活/采集");
    assert_eq!(herbs.skill_display_name, "摘取");
    assert_eq!(herbs.server_command, "采集");
    assert_eq!(herbs.ready_seconds, 5);

    let peel = catalogue
        .rule(EntityInteraction::Item, "雪貂")
        .expect("snow-marten peeling");
    assert_eq!(peel.interaction, EntityInteraction::Item);
    assert_eq!(peel.source_action, 3);
    assert_eq!(peel.skill_id, "生活/剥取");
    assert_eq!(peel.skill_display_name, "剥取");
    assert_eq!(peel.server_command, "剥取");
    assert_eq!(peel.ready_seconds, 5);

    // Assert
    assert_eq!(catalogue.resource_names(EntityInteraction::Dig).len(), 20);
    assert_eq!(
        catalogue.resource_names(EntityInteraction::Gather).len(),
        26
    );
    assert_eq!(catalogue.resource_names(EntityInteraction::Item).len(), 47);
    for (inter, node, reward) in [
        (EntityInteraction::Dig, "八级矿藏", "玄天陨铁"),
        (EntityInteraction::Dig, "八级灵石", "太初灵石"),
        (EntityInteraction::Gather, "八级药草", "九叶还魂草"),
        (EntityInteraction::Gather, "八级神木", "建木神枝"),
        (EntityInteraction::Gather, "八级灵泉", "瑶池仙露"),
        (EntityInteraction::Item, "灵境雪麟", "太古兽皮"),
        (EntityInteraction::Item, "太古玄龟", "神兽灵筋"),
    ] {
        let rule = catalogue.rule(inter, node).expect(node);
        assert_eq!(rule.required_level, 8, "{node}");
        assert!(
            catalogue.may_yield(inter, node, reward),
            "{node} -> {reward}"
        );
    }
}

#[test]
fn ordered_roll_consumes_level_row_and_rotates_success_to_tail() {
    let mut catalogue = SourceGatheringCatalogue {
        categories: vec![SourceCategory {
            id: "dig".into(),
            interaction: "Dig".into(),
            source_action: 4,
            entity_state: "Dig".into(),
            skill_id: "生活/挖矿".into(),
            skill_display_name: "采矿".into(),
            server_command: "挖矿".into(),
            ready_seconds: 5,
            source: SourceContract {
                sha256: SELECTED_DIG_SHA256.into(),
            },
            tables: vec![ResourceTable {
                name: "测试矿藏".into(),
                required_level: 0,
                entries: vec![
                    ResourceEntry {
                        name: "等级".into(),
                        value: 10_000,
                        is_level: true,
                        source_line: 1,
                    },
                    ResourceEntry {
                        name: "铁矿石".into(),
                        value: 10_000,
                        is_level: false,
                        source_line: 2,
                    },
                    ResourceEntry {
                        name: "孔雀石".into(),
                        value: 10_000,
                        is_level: false,
                        source_line: 3,
                    },
                ],
            }],
        }],
        bonus_items: HashSet::new(),
    };
    let mut rng = StepRng::new(0, 0);
    let first = catalogue
        .roll(EntityInteraction::Dig, "测试矿藏", &mut rng)
        .expect("first reward");
    let second = catalogue
        .roll(EntityInteraction::Dig, "测试矿藏", &mut rng)
        .expect("rotated reward");
    assert_eq!(first.item_name, "铁矿石");
    assert_eq!(second.item_name, "孔雀石");
}

#[test]
fn source_client_range_uses_truncated_anisotropic_distance() {
    assert!(source_client_resource_in_range(1_000, 1_000, 1_100, 1_000));
    assert!(source_client_resource_in_range(1_000, 1_000, 1_000, 1_050));
    assert!(!source_client_resource_in_range(1_000, 1_000, 1_000, 1_051));
    assert!(!source_client_resource_in_range(1_000, 1_000, 1_101, 1_000));
}

#[test]
fn gathering_proficiency_stops_at_the_selected_source_cap() {
    let mut skill = SkillEntry {
        skill_id: "生活/采集".into(),
        name: "摘取".into(),
        level: 1,
        exp: 399,
        cooldown_ticks: 0,
    };
    add_source_live_exp(&mut skill, 50);
    assert_eq!(skill.exp, 400);

    skill.level = 10;
    skill.exp = 9_999;
    add_source_live_exp(&mut skill, 50);
    assert_eq!(skill.exp, 9_999);
}

#[test]
fn mixed_tables_classify_exact_quest_and_event_bonus_items_only() {
    let data = source_data();
    let items = ItemCatalogue::load(&data).expect("source items");
    let catalogue = SourceGatheringCatalogue::load(&data, &items).expect("gathering");

    let mut mixed_bonus = BTreeSet::new();
    for category in &catalogue.categories {
        for table in &category.tables {
            let has_normal = table
                .entries
                .iter()
                .any(|e| !e.is_level && !catalogue.bonus_items.contains(&e.name));
            if !has_normal {
                continue;
            }
            for entry in table.entries.iter().filter(|e| !e.is_level) {
                if catalogue.bonus_items.contains(&entry.name) {
                    mixed_bonus.insert(entry.name.as_str());
                }
            }
        }
    }
    let expected: BTreeSet<&str> = [
        "谪仙露",
        "断龙石",
        "洛羽仙芝",
        "病之凝魄",
        "命之丹",
        "法之丹",
        "生之凝魄",
    ]
    .into_iter()
    .collect();
    assert_eq!(
        mixed_bonus, expected,
        "unexpected bonus item classification on mixed tables"
    );
    for normal in [
        "聚神魄",
        "纳华水",
        "噬仙液",
        "红宝石",
        "蓝宝石",
        "乌蔹莓",
        "金沙矿石",
        "人间泪",
        "魃魄",
        "五行灵石",
        "并蒂莲",
    ] {
        assert!(
            !catalogue.bonus_items.contains(normal),
            "{normal} must remain a normal material"
        );
    }
}

#[test]
fn mixed_table_rolls_normal_material_and_bonus_quest_item_independently() {
    let data = source_data();
    let items = ItemCatalogue::load(&data).expect("source items");
    let mut catalogue = SourceGatheringCatalogue::load(&data, &items).expect("gathering");
    let mut rng = StepRng::new(0, 0);

    // 五级矿藏 has bonus [谪仙露, 断龙石] and normal [红宝石, 蓝宝石].
    // With roll=1 on every entry, both primary AND bonus hit together and rotate.
    let first = catalogue.roll_with_bonus(EntityInteraction::Dig, "五级矿藏", &mut rng);
    assert_eq!(
        first.primary.as_ref().map(|r| r.item_name.as_str()),
        Some("红宝石")
    );
    assert_eq!(
        first.bonus.as_ref().map(|r| r.item_name.as_str()),
        Some("谪仙露")
    );

    let second = catalogue.roll_with_bonus(EntityInteraction::Dig, "五级矿藏", &mut rng);
    assert_eq!(
        second.primary.as_ref().map(|r| r.item_name.as_str()),
        Some("蓝宝石")
    );
    assert_eq!(
        second.bonus.as_ref().map(|r| r.item_name.as_str()),
        Some("断龙石")
    );

    // 五级药草 has bonus [谪仙露, 洛羽仙芝] and normal [狼牙草, 薄荷, 红花, 桂花].
    let herb_first = catalogue.roll_with_bonus(EntityInteraction::Gather, "五级药草", &mut rng);
    assert_eq!(
        herb_first.primary.as_ref().map(|r| r.item_name.as_str()),
        Some("狼牙草")
    );
    assert_eq!(
        herb_first.bonus.as_ref().map(|r| r.item_name.as_str()),
        Some("谪仙露")
    );

    let herb_second = catalogue.roll_with_bonus(EntityInteraction::Gather, "五级药草", &mut rng);
    assert_eq!(
        herb_second.primary.as_ref().map(|r| r.item_name.as_str()),
        Some("薄荷")
    );
    assert_eq!(
        herb_second.bonus.as_ref().map(|r| r.item_name.as_str()),
        Some("洛羽仙芝")
    );
}

#[test]
fn tier6_bonus_quest_drops_stay_random_without_flooding_every_swing() {
    let data = source_data();
    let items = ItemCatalogue::load(&data).expect("source items");
    let mut catalogue = SourceGatheringCatalogue::load(&data, &items).expect("gathering");
    let mut rng = rand::rngs::SmallRng::seed_from_u64(42);

    for (interaction, table, q1, q2) in [
        (EntityInteraction::Dig, "六级矿藏", "病之凝魄", "命之丹"),
        (EntityInteraction::Gather, "六级药草", "法之丹", "生之凝魄"),
    ] {
        let mut primary_hits = 0usize;
        let mut q1_hits = 0usize;
        let mut q2_hits = 0usize;
        let mut both_hits = 0usize;
        for _ in 0..1_000 {
            let out = catalogue.roll_with_bonus(interaction, table, &mut rng);
            if let Some(p) = &out.primary {
                primary_hits += 1;
                assert!(
                    p.item_name != q1 && p.item_name != q2,
                    "{table} primary drop must never be quest item {}",
                    p.item_name
                );
            }
            if let Some(b) = &out.bonus {
                if b.item_name == q1 {
                    q1_hits += 1;
                } else if b.item_name == q2 {
                    q2_hits += 1;
                } else {
                    panic!("unexpected bonus item {} on {table}", b.item_name);
                }
                if out.primary.is_some() {
                    both_hits += 1;
                }
            }
        }
        let total_bonus = q1_hits + q2_hits;
        assert!(primary_hits >= 900, "{table} primary_hits={primary_hits}");
        assert!(
            q1_hits >= 100 && q2_hits >= 100,
            "{table} q1={q1_hits} q2={q2_hits}"
        );
        assert!(
            (250..=470).contains(&total_bonus),
            "{table} total_bonus={total_bonus} should be ~36% random, not flooding"
        );
        assert!(both_hits >= 200, "{table} both_hits={both_hits}");
    }
}

#[test]
fn dedicated_quest_nodes_keep_exact_single_roll_behavior() {
    let data = source_data();
    let items = ItemCatalogue::load(&data).expect("source items");
    let mut catalogue = SourceGatheringCatalogue::load(&data, &items).expect("gathering");
    let mut rng = StepRng::new(0, 0);

    for (interaction, table, expected) in [
        (EntityInteraction::Gather, "并蒂莲", "并蒂莲"),
        (EntityInteraction::Gather, "灭寂果", "灭寂果"),
        (EntityInteraction::Gather, "血灵食", "血灵食"),
        (EntityInteraction::Gather, "莲花", "莲花"),
        (EntityInteraction::Dig, "乱葬岗", "人间泪"),
        (EntityInteraction::Dig, "五行灵矿", "五行灵石"),
    ] {
        let out = catalogue.roll_with_bonus(interaction, table, &mut rng);
        assert_eq!(
            out.primary.as_ref().map(|r| r.item_name.as_str()),
            Some(expected)
        );
        assert!(
            out.bonus.is_none(),
            "{table} must not duplicate drops as bonus"
        );
    }
}
