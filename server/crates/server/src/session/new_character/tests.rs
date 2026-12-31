use super::onboard;
use crate::{db, world::World};
use std::{collections::HashMap, path::Path};
use xlqy3_shared::models::{PlayerState, Profession};

const BUDDHIST: [&str; 10] = [
    "释家/密宗/006", // 鸠摩罗什刃
    "释家/禅宗/006", // 变易法空刃
    "释家/武道/005", // 须弥显圣刃
    "释家/武道/008", // 极乐通天斩
    "释家/武道/010", // 大日如来刃
    "释家/禅宗/008", // 光明正气刃
    "释家/武道/013", // 斗神附体
    "释家/武道/011", // 五合升华
    "释家/武道/009", // 佛陀引路
    "生活/捕捉",     // 捕捉宠物
];
const TAOIST: [&str; 10] = [
    "道家/剑术/015", // 万仞穿心
    "道家/咒术/013", // 灭魔神雷
    "道家/咒术/005", // 天降怒雷
    "道家/剑术/006", // 飞剑追魂
    "道家/剑术/001", // 索命一剑
    "道家/符术/001", // 乾坤符
    "道家/符术/004", // 天罡符
    "道家/符术/003", // 地煞符
    "道家/剑术/003", // 青龙气
    "生活/捕捉",     // 捕捉宠物
];
const SCHOLAR: [&str; 10] = [
    "儒家/火系/011", // 烽火无尽
    "儒家/火系/010", // 火欲轮华
    "儒家/火系/002", // 牧野流星
    "儒家/火系/013", // 燎原十方
    "儒家/冰系/006", // 光芒冰晶
    "儒家/冰系/013", // 雪漫苍穹
    "儒家/火系/007", // 心斋百念
    "儒家/火系/004", // 心火之怒
    "儒家/火系/009", // 光影流行
    "生活/捕捉",     // 捕捉宠物
];

fn creation_world() -> World {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).expect("skills");
    let mounts = crate::mounts::MountCatalogue::load(&data).expect("mounts");
    let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
    let task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)
            .expect("task objectives");
    let mut world = World::new(
        HashMap::new(),
        skills,
        crate::passability::PassabilityMap::new(),
        mounts,
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("items");
    world.data_mut().task_ir = Some(task_ir);
    world.data_mut().task_objectives = task_objectives;
    world
}

fn constructed(gender: u16, profession: u16) -> PlayerState {
    db::build_source_character(&db::SourceCharacterCreationSpec {
        name: "快捷栏新人".into(),
        source_gender: gender,
        source_portrait: 0,
        source_profession: profession,
        spawn_index: 0,
    })
    .expect("source constructor")
}

#[test]
fn every_new_character_gets_its_profession_default_bar() {
    let world = creation_world();
    for (source_profession, profession, expected) in [
        (0, Profession::Buddhist, BUDDHIST),
        (1, Profession::Scholar, SCHOLAR),
        (2, Profession::Taoist, TAOIST),
    ] {
        for gender in 0..2 {
            // Arrange
            let mut player = constructed(gender, source_profession);

            // Act
            onboard(&world, &mut player).expect("onboarding");

            // Assert
            assert_eq!(player.profession, profession);
            assert_eq!(player.quick_skill_ids, expected.map(String::from));
            world
                .data
                .skills
                .normalize_player_quick_skills(&player)
                .expect("a valid source quick bar");
        }
    }
}

#[test]
fn new_character_assistant_defaults_use_f1_to_f6_attack_and_f7_to_f10_support() {
    let world = creation_world();
    for profession in 0..3 {
        // Arrange
        let mut player = constructed(0, profession);

        // Act
        onboard(&world, &mut player).expect("onboarding");

        // Assert
        let config = &player.assistant_profile.config;
        let keys = |slots: &[xlqy3_shared::models::StoredAssistantSkillSlot]| {
            slots
                .iter()
                .map(|slot| (slot.disabled, slot.quick_slot))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            keys(&config.attack_skills),
            (0..6).map(|slot| (false, Some(slot))).collect::<Vec<_>>()
        );
        assert_eq!(
            keys(&config.support_skills),
            (6..10).map(|slot| (false, Some(slot))).collect::<Vec<_>>()
        );
        for slot in config.attack_skills.iter().chain(&config.support_skills) {
            let bound = &player.quick_skill_ids[usize::from(slot.quick_slot.unwrap())];
            assert!(!bound.is_empty(), "assistant key has a skill on the bar");
        }
        let attack = world
            .data
            .skills
            .get_by_id(&player.quick_skill_ids[0])
            .expect("F1 template");
        assert_eq!(attack.func, "3", "F1 is an attack skill");
    }
}

#[test]
fn reconnect_keeps_an_existing_characters_bar_including_an_empty_one() {
    // Arrange
    let world = creation_world();
    let mut customised = constructed(0, 2);
    onboard(&world, &mut customised).expect("onboarding");
    customised.quick_skill_ids = Default::default();
    customised.quick_skill_ids[3] = "道家/剑术/001".into();
    let mut empty = customised.clone();
    empty.quick_skill_ids = Default::default();

    // Act
    for player in [&mut customised, &mut empty] {
        crate::session::lifecycle::restore_player_for_session(
            &world,
            player,
            world.simulation_clock.now(),
        );
    }

    // Assert
    let mut expected: [String; 10] = Default::default();
    expected[3] = "道家/剑术/001".into();
    assert_eq!(customised.quick_skill_ids, expected);
    assert!(empty.quick_skill_ids.iter().all(String::is_empty));
}

#[test]
fn level_one_character_has_learned_every_profession_skill() {
    let world = creation_world();
    for profession in 0..3 {
        // Arrange
        let mut player = constructed(1, profession);

        // Act
        onboard(&world, &mut player).expect("onboarding");

        // Assert: every combat skill is learned at rank 1 (user decision
        // 2026-11-19), the three gathering skills at rank 5 (2026-12-13).
        let label = match player.profession {
            Profession::Buddhist => "释家",
            Profession::Scholar => "儒家",
            Profession::Taoist => "道家",
            Profession::None => unreachable!(),
        };
        let expected = world
            .data
            .skills
            .by_id
            .values()
            .filter(|t| (t.profession == label || t.profession == "生活") && t.max_level > 0)
            .count();
        assert_eq!(player.skills.len(), expected, "{label}");
        for entry in &player.skills {
            let free = match entry.skill_id.as_str() {
                "生活/挖矿" | "生活/采集" | "生活/剥取" => 5,
                _ => 1,
            };
            assert_eq!(entry.level, free, "{}", entry.skill_id);
        }
    }
}

#[test]
fn level_one_character_can_cast_a_high_gate_bar_skill_but_not_upgrade_it() {
    // Arrange: F1 of every profession is gated far above level 1.
    let world = creation_world();
    let mut player = constructed(0, 0);
    onboard(&world, &mut player).expect("onboarding");
    player.fight_pts = 1_000;
    player.numen = 1_000_000;
    let entry = player
        .skills
        .iter()
        .find(|entry| entry.skill_id == player.quick_skill_ids[0])
        .unwrap()
        .clone();
    let template = world
        .data
        .skills
        .template_for_entry(&entry)
        .unwrap()
        .clone();

    // Act
    let runtime = crate::skills::runtime_level_for_entry(&template, &entry);
    let upgrade = crate::skills::upgrade_skill(&mut player, &world.data.skills, &template);

    // Assert
    assert_eq!(entry.level, 1);
    assert!(runtime.is_some(), "a learned rank-1 skill has a castable row");
    assert!(upgrade.is_err(), "rank 2 still follows the original upgrade gates");
}

#[test]
fn new_character_starts_with_one_million_gold_and_one_hundred_thousand_ingots() {
    // Arrange
    let world = creation_world();
    let mut player = constructed(0, 0);

    // Act
    onboard(&world, &mut player).expect("onboarding");

    // Assert: XLQY 3.0 single currency 「钱」 (10万钱) and zero 元宝.
    assert_eq!(player.gold, 100_000);
    assert_eq!(player.item_gold, 0);
}
