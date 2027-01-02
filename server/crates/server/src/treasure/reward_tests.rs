#![cfg(test)]
use super::{
    policy::Target,
    reward::{stage, Catalogues},
};
use crate::{
    items::ItemCatalogue,
    loot::SourceDropCatalogue,
    skills::SkillCatalogue,
    task_ir::{TaskDialogueSession, TaskIrCatalogue},
    task_objectives::TaskObjectiveCatalogue,
};
use rand::{rngs::StdRng, SeedableRng};
use std::{path::Path, sync::OnceLock};
use xlqy3_shared::models::{EntityInteraction, EntityKind, EntityState, PlayerState};

struct Fixture {
    items: ItemCatalogue,
    skills: SkillCatalogue,
    objectives: TaskObjectiveCatalogue,
    scripts: TaskIrCatalogue,
    drops: SourceDropCatalogue,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        Fixture {
            items: ItemCatalogue::load(&data).unwrap(),
            skills: SkillCatalogue::load_required(&data).unwrap(),
            objectives: TaskObjectiveCatalogue::load(&data).unwrap(),
            scripts: TaskIrCatalogue::load(&data).unwrap(),
            drops: SourceDropCatalogue::load(&data).unwrap(),
        }
    })
}

impl Fixture {
    fn catalogues(&self) -> Catalogues<'_> {
        Catalogues {
            items: &self.items,
            skills: &self.skills,
            objectives: &self.objectives,
            scripts: &self.scripts,
            drops: &self.drops,
        }
    }
    fn player(&self, name: &str) -> PlayerState {
        let mut player = PlayerState {
            name: "开箱测试".into(),
            map: "试炼幻境".into(),
            x: 1024,
            y: 1024,
            ..Default::default()
        };
        player.inventory.bag[0] = Some(self.items.new_slot(&format!("{name}钥匙"), 2).unwrap());
        player.inventory.normalize_source_item_order();
        player
    }
}

fn target(name: &str) -> Target<'_> {
    Target {
        map: "试炼幻境",
        name,
        kind: EntityKind::TaskObject,
        interaction: EntityInteraction::Item,
        source_action: 3,
        source_class: 0,
        state: EntityState::Stand,
        x: 1024,
        y: 1024,
        ready_seconds: 5,
    }
}

#[test]
fn first_tier_chest_keeps_source_sex_and_profession_rewards_even_for_level_eighty() {
    let f = fixture();
    let expected = [
        [
            "虎影刀",
            "天罡战甲",
            "蓝隐头盔",
            "缠绕护腕",
            "无影靴",
            "好运当头",
            "玛瑙戒指",
        ],
        [
            "雷鸣刀",
            "灰铁软甲",
            "丝缕巾",
            "黛玉手镯",
            "羞月靴",
            "珍珠项链",
            "翠绿戒指",
        ],
        [
            "腾龙杖",
            "天机法袍",
            "天鼎冠",
            "蓝蛇护腕",
            "仙履靴",
            "好运当头",
            "玛瑙戒指",
        ],
        [
            "翔羽杖",
            "魔法战裙",
            "独钓钗",
            "结缘镯",
            "金丝束霞靴",
            "珍珠项链",
            "翠绿戒指",
        ],
        [
            "玄铁剑",
            "神风道袍",
            "福禄冕",
            "金魔护腕",
            "七宝靴",
            "好运当头",
            "玛瑙戒指",
        ],
        [
            "金风剑",
            "天音之裙",
            "朽木笄",
            "庇佑镯",
            "金绣革履",
            "珍珠项链",
            "翠绿戒指",
        ],
    ];
    for (index, names) in expected.iter().enumerate() {
        // Arrange: actual source profession/sex numbering; no synthetic gear names.
        let mut player =
            crate::db::build_source_character(&crate::db::SourceCharacterCreationSpec {
                name: "宝箱角色".into(),
                source_gender: (index % 2) as u16,
                source_profession: (index / 2) as u16,
                source_portrait: 0,
                spawn_index: 0,
            })
            .unwrap();
        player.map = "试炼幻境".into();
        player.x = 1024;
        player.y = 1024;
        player.level = 80;
        player.inventory = f.player("一级宝箱").inventory;
        let before = player.inventory.clone();
        // Act
        let opened = stage(
            &player,
            &target("一级宝箱"),
            1,
            1,
            f.catalogues(),
            20000,
            &mut StdRng::seed_from_u64(index as u64),
        )
        .unwrap();
        // Assert: one key, one source-class gear, optional source 天兽令.
        assert_eq!(
            serde_json::to_value(&player.inventory).unwrap(),
            serde_json::to_value(&before).unwrap(),
            "staging must not publish/consume"
        );
        let bag = &opened.player.inventory.bag;
        assert_eq!(bag[0].as_ref().unwrap().quantity, 1);
        let gear = bag
            .iter()
            .flatten()
            .filter(|i| names.contains(&i.name.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(gear.len(), 1, "{index}: {bag:?}");
        assert_eq!(
            (
                gear[0].item_class,
                gear[0].quality,
                gear[0].appearance_flags,
                gear[0].quantity
            ),
            (2, 0, 15, 1)
        );
        assert!(bag
            .iter()
            .flatten()
            .all(|i| names.contains(&i.name.as_str())
                || i.name == "一级宝箱钥匙"
                || i.name == "天兽令"));
        assert!(!opened.player.task_vars.contains_key("一级宝箱"));
        assert!(opened.advance.complete);
        assert!(opened
            .floor_items
            .iter()
            .all(|i| f.items.new_slot(&i.name, 1).is_ok()));
    }
}

#[test]
fn ordinary_script_execution_cannot_forge_the_transient_opening_bit() {
    // Arrange
    let f = fixture();
    let mut player = f.player("一级宝箱");
    let before = player.inventory.clone();
    let script = f.scripts.script("task\\宝箱\\一级宝箱.txt").unwrap();
    let mut dialogue =
        TaskDialogueSession::new_detached_script(script, "test/no-opening".into(), &player)
            .unwrap();
    // Act
    let advance = dialogue
        .start_with_runtime(&mut player, &f.objectives, &f.items, &f.skills, &f.scripts)
        .unwrap();
    // Assert
    assert_eq!(
        serde_json::to_value(&player.inventory).unwrap(),
        serde_json::to_value(&before).unwrap()
    );
    assert_eq!(advance.effects.system_messages, ["没有打开宝箱"]);
}

#[test]
fn earth_chest_grants_source_currency_and_celebration_instead_of_invented_items() {
    // Arrange
    let f = fixture();
    let mut player = f.player("土宝箱");
    player.level = 80;
    player.asc_class = xlqy3_shared::models::AscClass::Third;
    let before = (player.exp, player.numen, player.gold);
    // Act
    let opened = stage(
        &player,
        &target("土宝箱"),
        1,
        1,
        f.catalogues(),
        20000,
        &mut StdRng::seed_from_u64(0),
    )
    .unwrap();
    // Assert
    assert_eq!(
        (
            opened.player.exp - before.0,
            opened.player.numen - before.1,
            opened.player.gold - before.2
        ),
        (600_000, 60_000, 60_000)
    );
    assert_eq!(opened.player.inventory.bag[0].as_ref().unwrap().quantity, 1);
    assert_eq!(opened.advance.world_actions.len(), 2);
    assert!(opened
        .advance
        .world_actions
        .iter()
        .any(|a| matches!(a, crate::task_ir::TaskWorldAction::ActorEffect(_))));
}

#[test]
fn missing_item_catalogue_leaves_key_and_source_drop_order_unchanged() {
    // Arrange
    let f = fixture();
    let player = f.player("一级宝箱");
    let before = player.inventory.clone();
    let rows = f.drops.player_row_names("一级宝箱");
    let missing = ItemCatalogue::default();
    let mut catalogues = f.catalogues();
    catalogues.items = &missing;
    // Act
    let result = stage(
        &player,
        &target("一级宝箱"),
        1,
        1,
        catalogues,
        20000,
        &mut StdRng::seed_from_u64(0),
    );
    // Assert
    assert!(result.is_err());
    assert_eq!(
        serde_json::to_value(&player.inventory).unwrap(),
        serde_json::to_value(&before).unwrap()
    );
    assert_eq!(f.drops.player_row_names("一级宝箱"), rows);
}

#[test]
fn chest_scan_never_rolls_common_or_task_drops() {
    // Arrange: every row is guaranteed, so a wrong generic combat call cannot pass by luck.
    let mut drops = SourceDropCatalogue::from_json(r#"{"schema_version":1,
      "drop_sections":[{"name":"一级宝箱","rows":[{"item_name":"专属","denominator":1}]},
        {"name":"Common","rows":[{"item_name":"通用","denominator":1}]}],
      "task_sections":[{"name":"一级宝箱","rows":[{"task_name":"测试任务","item_name":"任务","denominator":1}]}],
      "task_completion":[{"task_name":"测试任务","completion":10}]}"#).unwrap();
    let mut rewards = Vec::new();
    // Act
    drops.roll_treasure_with(
        "一级宝箱",
        1,
        1,
        &mut StdRng::seed_from_u64(0),
        |drop, _| rewards.push(drop.item_name),
    );
    // Assert
    assert_eq!(rewards, ["专属"]);
    assert_eq!(drops.player_row_names("Common"), ["通用"]);
}

#[test]
fn lost_chest_all_reward_items_exist_in_catalogue_and_none_are_removed_shards() {
    let f = fixture();
    for name in super::lost_chest::all_static_reward_names() {
        assert!(
            f.items.definition(name).is_some(),
            "lost chest item '{name}' missing from ItemCatalogue"
        );
        assert!(
            f.items.new_slot(name, 1).is_ok(),
            "lost chest item '{name}' cannot construct ItemSlot"
        );
        assert!(
            !crate::task_ir::REMOVED_V3_SHARD_ITEMS.contains(&name),
            "lost chest item '{name}' must not be in REMOVED_V3_SHARD_ITEMS"
        );
    }
    let inlay = crate::equipment_progression::inlay::InlayRules::embedded();
    assert_eq!(inlay.stats.len(), 19);
    for rule in &inlay.stats {
        assert!(
            f.items.new_slot(&rule.gem, 1).is_ok(),
            "inlay gem '{}' missing from ItemCatalogue",
            rule.gem
        );
    }
}

#[test]
fn lost_chest_reward_tiers_match_exact_basis_points_and_quantities() {
    use super::lost_chest::{roll_reward, roll_reward_at_bp, LostChestTier};

    let mut rng = StdRng::seed_from_u64(20270102);

    // Exact boundary basis-point verification
    assert_eq!(roll_reward_at_bp(0, &mut rng).tier, LostChestTier::HighMaterial);
    assert_eq!(roll_reward_at_bp(5_549, &mut rng).tier, LostChestTier::HighMaterial);
    assert_eq!(roll_reward_at_bp(5_550, &mut rng).tier, LostChestTier::SpiritRealmMaterial);
    assert_eq!(roll_reward_at_bp(8_549, &mut rng).tier, LostChestTier::SpiritRealmMaterial);
    assert_eq!(roll_reward_at_bp(8_550, &mut rng).tier, LostChestTier::RareGrowth);
    assert_eq!(roll_reward_at_bp(9_949, &mut rng).tier, LostChestTier::RareGrowth);
    let top = roll_reward_at_bp(9_950, &mut rng);
    assert_eq!(top.tier, LostChestTier::TopTreasure);
    assert!(top.world_broadcast);
    assert_eq!(top.quantity, 1);
    assert_eq!(roll_reward_at_bp(9_999, &mut rng).tier, LostChestTier::TopTreasure);

    // Empirical frequency check across 50,000 rolls
    let mut counts = [0u32; 4];
    let total = 50_000u32;
    for _ in 0..total {
        let r = roll_reward(&mut rng);
        match r.tier {
            LostChestTier::HighMaterial => {
                counts[0] += 1;
                assert!((2..=4).contains(&r.quantity));
                assert!(!r.world_broadcast);
            }
            LostChestTier::SpiritRealmMaterial => {
                counts[1] += 1;
                assert!((1..=2).contains(&r.quantity));
                assert!(!r.world_broadcast);
            }
            LostChestTier::RareGrowth => {
                counts[2] += 1;
                assert!((1..=3).contains(&r.quantity));
                assert!(!r.world_broadcast);
            }
            LostChestTier::TopTreasure => {
                counts[3] += 1;
                assert_eq!(r.quantity, 1);
                assert!(r.world_broadcast);
            }
        }
    }
    let pct = |c: u32| (f64::from(c) * 100.0) / f64::from(total);
    assert!((pct(counts[0]) - 55.5).abs() < 1.0, "high mat pct={}", pct(counts[0]));
    assert!((pct(counts[1]) - 30.0).abs() < 1.0, "t8 pct={}", pct(counts[1]));
    assert!((pct(counts[2]) - 14.0).abs() < 1.0, "rare pct={}", pct(counts[2]));
    assert!((pct(counts[3]) - 0.5).abs() < 0.2, "top pct={}", pct(counts[3]));
}

#[test]
fn lost_chest_stage_grants_item_system_message_and_top_tier_world_broadcast() {
    let f = fixture();
    let player = f.player("遗落宝箱");
    let before_exp = player.exp;

    let mut saw_normal = false;
    let mut saw_broadcast = false;
    for seed in 0_u64..4_000 {
        let opened = stage(
            &player,
            &target("遗落宝箱"),
            2,
            2,
            f.catalogues(),
            20000,
            &mut StdRng::seed_from_u64(seed),
        )
        .unwrap();
        assert_eq!(opened.player.exp, before_exp, "legacy 20k exp must not be granted");
        assert_eq!(opened.player.inventory.bag[0].as_ref().unwrap().quantity, 1);
        assert!(opened.floor_items.is_empty());
        assert_eq!(opened.advance.effects.system_messages.len(), 1);
        let msg = &opened.advance.effects.system_messages[0];
        assert!(msg.starts_with("开启遗落宝箱，获得【"), "unexpected msg: {msg}");
        if opened.advance.world_actions.is_empty() {
            saw_normal = true;
        } else {
            saw_broadcast = true;
            assert!(opened.advance.world_actions.iter().any(|a| matches!(
                a,
                crate::task_ir::TaskWorldAction::WorldMessage {
                    text,
                    kind: xlqy3_shared::models::SystemLineKind::Celebration,
                } if text.starts_with("恭喜『开箱测试』开启遗落宝箱，竟获得顶级天材地宝【")
            )));
        }
        if saw_normal && saw_broadcast {
            break;
        }
    }
    assert!(saw_normal && saw_broadcast, "expected both normal and 0.5% broadcast rolls");
}

#[test]
fn lost_chest_full_bag_rejects_without_consuming_key() {
    let f = fixture();
    let mut player = f.player("遗落宝箱");
    let filler = f.items.new_slot("金创药", 1).unwrap();
    for slot in 1..player.inventory.bag.len() {
        player.inventory.bag[slot] = Some(filler.clone());
    }
    let before = player.inventory.clone();

    let err = stage(
        &player,
        &target("遗落宝箱"),
        2,
        2,
        f.catalogues(),
        20000,
        &mut StdRng::seed_from_u64(1),
    )
    .err()
    .expect("full bag must reject opening 遗落宝箱");
    assert!(err.to_string().contains("背包已满"), "unexpected err: {err}");
    assert_eq!(
        serde_json::to_value(&player.inventory).unwrap(),
        serde_json::to_value(&before).unwrap(),
        "key must not be consumed on full bag"
    );
}

#[test]
fn baodong_death_scripts_have_lowered_lost_key_drop_rates() {
    let f = fixture();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut death_scripts = crate::death_scripts::SourceDeathScriptCatalogue::load(&data).unwrap();
    let mut rng = StdRng::seed_from_u64(99);
    let env = crate::death_scripts::SourceScriptEnvironment {
        time_windows_always_open: true,
        ..Default::default()
    };

    for (script_path, mob_name, expected_pct, lo_pct, hi_pct) in [
        (r"\task\宝洞\绿怪死亡脚本.txt", "荆刺猪王", 1.0, 0.2, 2.5),
        (r"\task\宝洞\蓝怪死亡脚本.txt", "罗刹鬼", 3.0, 1.5, 5.0),
        (r"\task\宝洞\紫怪死亡脚本.txt", "九尾冥狐", 8.0, 5.5, 11.0),
    ] {
        let mut drops = 0u32;
        let trials = 2_000u32;
        for _ in 0..trials {
            let mut players = std::collections::HashMap::new();
            players.insert(
                "宝洞测试".into(),
                PlayerState {
                    name: "宝洞测试".into(),
                    map: "花雨洞二层".into(),
                    ..PlayerState::default()
                },
            );
            let outcome = death_scripts.execute(
                script_path,
                mob_name,
                "宝洞测试",
                &mut players,
                &env,
                &f.items,
                20_000,
                &mut rng,
            );
            assert!(
                outcome.runtime_errors.is_empty(),
                "{script_path} errors: {:?}",
                outcome.runtime_errors
            );
            let got_key = outcome
                .operations
                .get("宝洞测试")
                .is_some_and(|ops| {
                    ops.iter().any(|op| {
                        matches!(
                            op,
                            crate::death_scripts::SourcePlayerOperation::GiveItem(item)
                                if item.name == "遗落宝箱钥匙"
                        )
                    })
                });
            if got_key {
                drops += 1;
            }
        }
        let pct = (f64::from(drops) * 100.0) / f64::from(trials);
        assert!(
            (lo_pct..=hi_pct).contains(&pct),
            "{script_path} expected ~{expected_pct}%, got {pct:.2}% ({drops}/{trials})"
        );
    }

    // Verify compiled world_tables.fbs reflects 遗落宝箱 respawn_secs == 1200.
    let templates = crate::world::load_npc_templates(&data).unwrap();
    assert_eq!(
        templates["npc-template/npc-list/遗落宝箱"].respawn_secs,
        1200
    );
}
