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
            location: xlqy3_shared::models::PlayerLocation {
                map: "试炼幻境".into(),
                x: 1024,
                y: 1024,
                ..Default::default()
            },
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
        player.location.map = "试炼幻境".into();
        player.location.x = 1024;
        player.location.y = 1024;
        player.progress.level = 80;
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
        assert!(!opened.player.quests.task_vars.contains_key("一级宝箱"));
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
    player.progress.level = 80;
    player.profile.asc_class = xlqy3_shared::models::AscClass::Third;
    let before = (
        player.progress.exp,
        player.progress.numen,
        player.wallet.gold,
    );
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
            opened.player.progress.exp - before.0,
            opened.player.progress.numen - before.1,
            opened.player.wallet.gold - before.2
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
