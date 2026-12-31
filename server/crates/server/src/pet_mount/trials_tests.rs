//! 灵兽谷 / 御风台: declaration, entry gating, stages, grading, timeouts,
//! daily reward runs.
#![cfg(test)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use xlqy3_shared::models::{EntityInteraction, EntityKind, ItemSlot, NpcTemplate, PlayerState};
use xlqy3_shared::pet_mount::Trial;

use super::trials::{
    enter_trial, kill_stage, settle_clear, tick, todays_floor, TrialClear, TrialPhase,
};
use super::{Grade, TrialCatalogue, MOUNT_SLOT, PET_SLOT};
use crate::dungeon::DungeonSessionEvent;
use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;
use crate::world::World;

pub(crate) const TEST_TRIALS: &str = r#"{
  "format": "xlqy-trials",
  "version": 2,
  "provenance": "test",
  "time_limit_secs": 600,
  "finish_grace_secs": 15,
  "daily_reward_runs": 2,
  "party_max": 5,
  "boss_hp_bonus_pct_per_extra_member": 50,
  "trials": [
    {
      "id": "beast_valley", "name": "灵兽谷", "base_map": "天乾",
      "entry": {"x": 640, "y": 960},
      "floors": {
        "scale_pct_per_floor": 10, "reward_pct_per_floor": 10, "reward_pct_max": 200,
        "start_below_best": 1, "lower_choices": [3, 10],
        "first_floor_by_aptitude": [{"min_aptitude": 6, "floor": 17}, {"min_aptitude": 3, "floor": 9}],
        "daily_rewards": [{"kind": "item", "name": "灵泉露", "count": 3}, {"kind": "numen", "amount": 300}],
        "first_clear_rewards": [{"kind": "item", "name": "兽魂石", "count": 1}],
        "milestone_every": 5,
        "milestone_rewards": [{"kind": "item", "name": "兽魂石", "count": 3}]
      },
      "waves": [
        {"spot": {"x": 1600, "y": 960}, "radius": 224, "monsters": [{"monster": "小妖", "count": 4}]},
        {"spot": {"x": 1900, "y": 960}, "radius": 224, "monsters": [{"monster": "小妖", "count": 2}]}
      ],
      "boss": {"monster": "兽王", "spot": {"x": 2500, "y": 960}},
      "checkpoints": []
    },
    {
      "id": "wind_terrace", "name": "御风台", "base_map": "地兑",
      "entry": {"x": 640, "y": 960},
      "difficulties": [
        {"name": "普通", "min_progress": 0, "scale_pct": 100, "reward_pct": 100},
        {"name": "困难", "min_progress": 3, "scale_pct": 160, "reward_pct": 150},
        {"name": "噩梦", "min_progress": 6, "scale_pct": 250, "reward_pct": 200}
      ],
      "waves": [], "boss": null,
      "checkpoints": [
        {"spot": {"x": 1750, "y": 480}, "radius": 288, "monsters": [{"monster": "小妖", "count": 2}]},
        {"spot": {"x": 2900, "y": 960}, "radius": 288, "monsters": [{"monster": "小妖", "count": 1}]}
      ],
      "grades": [
        {"grade": "S", "threshold": 240}, {"grade": "A", "threshold": 360},
        {"grade": "B", "threshold": 480}, {"grade": "C", "threshold": 600}
      ],
      "rewards": [
        {"grade": "S", "rewards": [{"kind": "item", "name": "坐骑灵羽", "count": 4}, {"kind": "gold", "amount": 50000}]},
        {"grade": "A", "rewards": [{"kind": "item", "name": "坐骑灵羽", "count": 3}]},
        {"grade": "B", "rewards": [{"kind": "item", "name": "坐骑灵羽", "count": 2}]},
        {"grade": "C", "rewards": [{"kind": "item", "name": "坐骑灵羽", "count": 1}]}
      ]
    }
  ]
}"#;

const DAY: i32 = 20_776;

fn enemy(name: &str) -> NpcTemplate {
    NpcTemplate {
        template_id: crate::world::template_id_for_name(name),
        name: name.into(),
        entity_kind: EntityKind::Enemy,
        interaction: EntityInteraction::ActiveAttack,
        source_action: 2,
        chr_file: "/char/test.chr".into(),
        level: 60,
        life_max: 1_000,
        phys_atk: 100,
        phys_def: 100,
        exp_reward: 500,
        respawn_secs: 30,
        ..NpcTemplate::default()
    }
}

fn templates() -> HashMap<String, Arc<NpcTemplate>> {
    ["小妖", "兽王"]
        .into_iter()
        .map(|name| {
            let template = enemy(name);
            (template.template_id.clone(), Arc::new(template))
        })
        .collect()
}

pub(crate) fn catalogue() -> TrialCatalogue {
    TrialCatalogue::parse(TEST_TRIALS, &templates(), &ItemCatalogue::default())
        .expect("test trials")
}

pub(crate) fn world() -> World {
    let mut world = World::new(
        templates()
            .into_iter()
            .map(|(id, template)| (id, template.as_ref().clone()))
            .collect(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    for map in ["天乾", "地兑", "杭州城"] {
        world
            .maps
            .insert(map.into(), crate::world::MapInstance::new(map.into()));
    }
    world.dungeons.trials = Some(catalogue());
    world
}

pub(crate) type Inbox = mpsc::Receiver<crate::world::RemoteRecallSessionEvent>;

fn pet(aptitude: u8) -> ItemSlot {
    ItemSlot {
        name: "雪刃虎".into(),
        quantity: 1,
        kind: super::PET_KIND,
        pet_level: 30,
        pet_life: 500,
        pet_aptitude: aptitude,
        ..ItemSlot::default()
    }
}

fn mount(tier: u8) -> ItemSlot {
    ItemSlot {
        name: "灵风".into(),
        quantity: 1,
        kind: super::MOUNT_KIND,
        mount_tier: tier,
        ..ItemSlot::default()
    }
}

/// A character in 杭州城 with a pet (资质 `aptitude`) and a ridden mount
/// (阶 `tier`).
pub(crate) fn join(world: &mut World, name: &str, aptitude: u8, tier: u8) -> Inbox {
    let mut player = PlayerState {
        name: name.into(),
        map: "杭州城".into(),
        x: 1_300,
        y: 1_400,
        level: 60,
        life: 100,
        life_max: 100,
        mount_active: true,
        mount_id: 6,
        gold: 1_000_000,
        ..PlayerState::default()
    };
    player.inventory.equip[PET_SLOT] = Some(pet(aptitude));
    player.inventory.equip[MOUNT_SLOT] = Some(mount(tier));
    world.online.insert(name.into(), player);
    let (sender, receiver) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world.mailboxes.remote_recall.attach(name.into(), sender);
    receiver
}

fn drain(inbox: &mut Inbox) -> Vec<DungeonSessionEvent> {
    let mut events = Vec::new();
    while let Ok(event) = inbox.try_recv() {
        if let crate::world::RemoteRecallSessionEvent::Dungeon(event) = event {
            events.push(event);
        }
    }
    events
}

fn place(world: &mut World, name: &str, key: &str, x: u16, y: u16) {
    let player = world.online.get_mut(name).expect("online");
    player.map = key.into();
    player.x = x;
    player.y = y;
}

fn enter(world: &mut World, name: &str, trial: Trial, difficulty: usize, now: Instant) -> String {
    let player = world.online[name].clone();
    let entry = enter_trial(world, &player, trial, difficulty, DAY, now).expect("entry");
    place(world, name, &entry.key, 640, 960);
    entry.key
}

fn refusal(world: &mut World, name: &str, trial: Trial, difficulty: usize) -> String {
    let player = world.online[name].clone();
    enter_trial(world, &player, trial, difficulty, DAY, Instant::now()).expect_err("refused")
}

fn run(world: &World, key: &str) -> super::trials::TrialRun {
    world.dungeons.instances[key]
        .trial
        .clone()
        .expect("trial run")
}

fn clears(events: &[DungeonSessionEvent]) -> Vec<TrialClear> {
    events
        .iter()
        .filter_map(|event| match event {
            DungeonSessionEvent::TrialCleared(clear) => Some(clear.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_production_trial_declaration_validates_against_source_data() {
    // Arrange
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates: HashMap<String, Arc<NpcTemplate>> = crate::world::load_npc_templates(&data)
        .expect("templates")
        .into_iter()
        .map(|(id, template)| (id, Arc::new(template)))
        .collect();

    // Act
    let catalogue = TrialCatalogue::load(&data, &templates, super::test_items()).expect("trials");

    // Assert
    let beast = catalogue.trial(Trial::BeastValley).unwrap();
    let wind = catalogue.trial(Trial::WindTerrace).unwrap();
    assert_eq!(
        (beast.base_map.as_str(), wind.base_map.as_str()),
        ("天乾", "地兑")
    );
    assert_eq!(catalogue.time_limit_secs, 600);
    assert_eq!(catalogue.daily_reward_runs, 2);
    let names: Vec<&str> = wind.difficulties.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["普通", "困难", "噩梦"]);
    let floors = beast.floors.as_ref().unwrap();
    // The old 普通/困难/噩梦 (100/160/250%) live on as floors 1, 9 and 17.
    assert_eq!(
        [1, 9, 17].map(|floor| floors.scale_pct(floor)),
        [100, 159, 254]
    );
    assert_eq!(
        [0, 3, 6].map(|aptitude| floors.first_floor(aptitude)),
        [1, 9, 17]
    );
}

#[test]
fn the_beast_valley_daily_reward_has_the_auto_revive_scroll() {
    // Arrange
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates: HashMap<String, Arc<NpcTemplate>> = crate::world::load_npc_templates(&data)
        .expect("templates")
        .into_iter()
        .map(|(id, template)| (id, Arc::new(template)))
        .collect();
    let catalogue = TrialCatalogue::load(&data, &templates, super::test_items()).expect("trials");

    // Act
    let rewards = catalogue
        .trial(Trial::BeastValley)
        .unwrap()
        .preview_rewards(1);

    // Assert
    assert!(rewards.contains(&crate::reward_grant::RewardEntry::Item {
        name: crate::pets::services::AUTO_REVIVE_SCROLL.into(),
        count: 1,
    }));
}

#[test]
fn a_lucky_run_on_a_high_beast_valley_floor_also_gives_a_beast_token() {
    // Arrange
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates: HashMap<String, Arc<NpcTemplate>> = crate::world::load_npc_templates(&data)
        .expect("templates")
        .into_iter()
        .map(|(id, template)| (id, Arc::new(template)))
        .collect();
    let catalogue = TrialCatalogue::load(&data, &templates, super::test_items()).expect("trials");
    let beast = catalogue.trial(Trial::BeastValley).unwrap();
    let floors = beast.floors.as_ref().unwrap();
    let token = crate::reward_grant::RewardEntry::Item {
        name: "天兽令".into(),
        count: 1,
    };

    // Act
    let given = [(9, 0.0), (10, 0.24), (10, 0.25), (40, 0.24)]
        .map(|(floor, luck)| floors.rewards_of_a_run(floor, luck).contains(&token));

    // Assert
    assert_eq!(given, [false, true, false, true]);
}

#[test]
fn unknown_trial_versions_fields_and_grade_orders_fail_closed() {
    // Arrange
    let future = TEST_TRIALS.replace("\"version\": 2", "\"version\": 3");
    let extra = TEST_TRIALS.replace("\"version\": 2,", "\"version\": 2, \"surprise\": 1,");
    let reversed = TEST_TRIALS.replace(
        "{\"grade\": \"S\", \"threshold\": 240}",
        "{\"grade\": \"S\", \"threshold\": 400}",
    );
    let unknown_monster = TEST_TRIALS.replace("\"monster\": \"兽王\"", "\"monster\": \"不存在\"");

    // Act
    let results: Vec<bool> = [future, extra, reversed, unknown_monster]
        .iter()
        .map(|raw| TrialCatalogue::parse(raw, &templates(), &ItemCatalogue::default()).is_err())
        .collect();

    // Assert
    assert_eq!(results, [true, true, true, true]);
}

#[test]
fn beast_valley_needs_a_live_pet() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 0, 0);
    world.online.get_mut("甲").unwrap().inventory.equip[PET_SLOT] = None;
    let _other = join(&mut world, "乙", 0, 0);
    world.online.get_mut("乙").unwrap().inventory.equip[PET_SLOT]
        .as_mut()
        .unwrap()
        .pet_life = 0;

    // Act
    let reasons = [
        refusal(&mut world, "甲", Trial::BeastValley, 0),
        refusal(&mut world, "乙", Trial::BeastValley, 0),
    ];

    // Assert
    assert_eq!(reasons[0], "需要装备一只宠物才能进入灵兽谷");
    assert_eq!(reasons[1], "出战宠物已经阵亡，请先复活");
}

#[test]
fn every_floor_is_stronger_than_the_one_below_and_never_overflows() {
    // Arrange
    let catalogue = catalogue();
    let floors = catalogue
        .trial(Trial::BeastValley)
        .unwrap()
        .floors
        .clone()
        .unwrap();

    // Act
    let scales: Vec<u32> = (1..=90).map(|floor| floors.scale_pct(floor)).collect();
    let last = floors.scale_pct(xlqy3_shared::pet_mount::VALLEY_FLOOR_MAX);

    // Assert
    assert_eq!((scales[0], scales[1]), (100, 110));
    assert!(scales.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(last, 1_000_000);
}

#[test]
fn yesterdays_best_floor_decides_todays_and_the_easier_choices() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 0, 0);
    let trials = &mut world.online.get_mut("甲").unwrap().trials;
    trials.day = DAY - 1;
    trials.beast_valley_best = 12;
    trials.beast_valley_next = 13;

    // Act
    let mut opened = Vec::new();
    for choice in 0..3 {
        let key = enter(&mut world, "甲", Trial::BeastValley, choice, Instant::now());
        opened.push(run(&world, &key).floor);
        world.online.get_mut("甲").unwrap().map = "杭州城".into();
        crate::dungeon::remove_instance(&mut world, &key);
    }
    let fourth = refusal(&mut world, "甲", Trial::BeastValley, 3);

    // Assert
    assert_eq!(opened, [11, 8, 1]);
    assert_eq!(fourth, "没有这个难度");
}

#[test]
fn wind_terrace_needs_an_equipped_mount_of_the_difficulty_tier_ridden_or_not() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 0, 3);
    world.online.get_mut("甲").unwrap().mount_active = false;
    let _other = join(&mut world, "乙", 0, 3);
    let _none = join(&mut world, "丙", 0, 3);
    world.online.get_mut("丙").unwrap().inventory.equip[MOUNT_SLOT] = None;

    // Act
    let walking = {
        let player = world.online["甲"].clone();
        enter_trial(
            &mut world,
            &player,
            Trial::WindTerrace,
            0,
            DAY,
            Instant::now(),
        )
        .map(|entry| entry.transfer.notice)
    };
    let nightmare = refusal(&mut world, "乙", Trial::WindTerrace, 2);
    let without = refusal(&mut world, "丙", Trial::WindTerrace, 0);

    // Assert: on foot is fine (2026-11-30 owner request); the notice names
    // the first checkpoint's direction.
    assert_eq!(
        walking.as_deref(),
        Ok("进入御风台（普通），限时10分钟。依次击败2个检查点的守卫，第1个在东北方")
    );
    assert_eq!(nightmare, "御风台噩梦需要坐骑达到6阶");
    assert_eq!(without, "需要装备坐骑才能进入御风台");
}

#[test]
fn only_the_wind_terrace_closes_after_the_daily_reward_runs() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 0, 0);
    let player = world.online.get_mut("甲").unwrap();
    for trial in Trial::ALL {
        player.trials.record_run(trial, DAY);
        player.trials.record_run(trial, DAY);
    }

    // Act
    let reason = refusal(&mut world, "甲", Trial::WindTerrace, 0);
    let player = world.online["甲"].clone();
    let valley = enter_trial(
        &mut world,
        &player,
        Trial::BeastValley,
        0,
        DAY,
        Instant::now(),
    );

    // Assert
    assert_eq!(reason, "今日御风台奖励次数已用完（每天2次）");
    assert!(valley.is_ok(), "new floors still count");
}

#[test]
fn entering_creates_a_private_copy_of_the_base_map_with_the_first_wave() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 0, 0);

    // Act
    let key = enter(&mut world, "甲", Trial::BeastValley, 0, Instant::now());

    // Assert
    assert_eq!(xlqy3_shared::map_key::base_map_name(&key), "天乾");
    assert_eq!(world.maps[&key].npcs.len(), 4);
    assert!(world.maps["天乾"].npcs.is_empty());
    let run = run(&world, &key);
    assert_eq!(
        (run.stage, run.alive.len(), run.phase),
        (0, 4, TrialPhase::Fighting)
    );
}

#[test]
fn the_floor_scales_the_monsters() {
    // Arrange: 资质 3 starts on floor 9 (1.1^8 = 214%).
    let mut world = world();
    let _inbox = join(&mut world, "甲", 3, 0);

    // Act
    let key = enter(&mut world, "甲", Trial::BeastValley, 0, Instant::now());

    // Assert
    assert!(world.maps[&key]
        .npcs
        .iter()
        .all(|npc| npc.template.life_max == 2_140 && npc.template.exp_reward == 0));
}

#[test]
fn waves_lead_to_the_beast_king_and_clear_the_floor_without_a_grade() {
    // Arrange
    let mut world = world();
    let mut inbox = join(&mut world, "甲", 0, 0);
    let now = Instant::now();
    let key = enter(&mut world, "甲", Trial::BeastValley, 0, now);

    // Act
    kill_stage(&mut world, &key);
    tick(&mut world, now + Duration::from_secs(1));
    let second_wave = run(&world, &key).alive.len();
    kill_stage(&mut world, &key);
    tick(&mut world, now + Duration::from_secs(2));
    let boss_stage = run(&world, &key).stage;
    kill_stage(&mut world, &key);
    tick(&mut world, now + Duration::from_secs(3));

    // Assert
    assert_eq!((second_wave, boss_stage), (2, 2));
    let run = run(&world, &key);
    assert_eq!(run.phase, TrialPhase::Finished);
    let cleared = clears(&drain(&mut inbox));
    assert_eq!(cleared.len(), 1);
    assert_eq!(
        (
            cleared[0].trial,
            cleared[0].floor,
            cleared[0].grade,
            cleared[0].secs
        ),
        (Trial::BeastValley, 1, None, 3)
    );
}

#[test]
fn a_finished_run_sends_everyone_home_after_the_grace_period() {
    // Arrange
    let mut world = world();
    let mut inbox = join(&mut world, "甲", 0, 0);
    let now = Instant::now();
    let key = enter(&mut world, "甲", Trial::BeastValley, 0, now);
    for second in 1..=3 {
        kill_stage(&mut world, &key);
        tick(&mut world, now + Duration::from_secs(second));
    }
    drain(&mut inbox);

    // Act
    tick(&mut world, now + Duration::from_secs(10));
    let early = drain(&mut inbox).len();
    tick(&mut world, now + Duration::from_secs(20));

    // Assert
    assert_eq!(early, 0);
    let events = drain(&mut inbox);
    assert!(matches!(
        events.as_slice(),
        [DungeonSessionEvent::Transfer(transfer)] if transfer.map == "杭州城"
    ));
    assert!(world.dungeons.instances[&key].closing);
}

#[test]
fn wind_terrace_checkpoints_pass_when_their_guards_fall_ridden_or_not() {
    // Arrange: knocked off the mount and still at the entry when the last
    // guard falls (the owner's 2026-11-30 report: the run never advanced).
    let mut world = world();
    let mut inbox = join(&mut world, "甲", 0, 0);
    let now = Instant::now();
    let key = enter(&mut world, "甲", Trial::WindTerrace, 0, now);
    world.online.get_mut("甲").unwrap().mount_active = false;
    let before = run(&world, &key).stage;
    kill_stage(&mut world, &key);

    // Act
    tick(&mut world, now + Duration::from_secs(1));
    let after = run(&world, &key);
    kill_stage(&mut world, &key);
    tick(&mut world, now + Duration::from_secs(200));

    // Assert
    assert_eq!((before, after.stage), (0, 1));
    assert!(
        !after.alive.is_empty(),
        "the next checkpoint's guards appeared"
    );
    let cleared = clears(&drain(&mut inbox));
    assert_eq!(cleared.len(), 1);
    assert_eq!((cleared[0].grade, cleared[0].secs), (Some(Grade::S), 200));
}

#[test]
fn every_cleared_checkpoint_and_the_finish_send_fireworks_to_the_instance() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 0, 0);
    let now = Instant::now();
    let key = enter(&mut world, "甲", Trial::WindTerrace, 0, now);
    let mut events = world.maps[&key].observe();

    // Act
    kill_stage(&mut world, &key);
    tick(&mut world, now + Duration::from_secs(1));
    kill_stage(&mut world, &key);
    tick(&mut world, now + Duration::from_secs(2));

    // Assert
    let mut fireworks = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let xlqy3_shared::models::S2cMsg::StageCleared {
            activity,
            stage,
            stages,
            finished,
            title,
        } = event
        {
            fireworks.push((activity, stage, stages, finished, title));
        }
    }
    let wind = xlqy3_shared::stage_clear::WIND_TERRACE;
    assert_eq!(
        fireworks,
        [
            (wind, 1, 2, false, "通过第1个检查点（1/2）".to_owned()),
            (wind, 2, 2, true, "御风台通关！评分S".to_owned()),
        ]
    );
}

#[test]
fn checkpoint_directions_follow_the_map_compass() {
    // Arrange
    let p = |x, y| crate::dungeon::Point { x, y };
    let from = p(1_000, 1_000);

    // Act
    let words: Vec<&str> = [
        p(2_000, 1_000),
        p(1_000, 600),
        p(1_600, 700),
        p(400, 1_300),
        p(1_000, 1_400),
    ]
    .into_iter()
    .map(|to| super::trials::compass_word(from, to))
    .collect();

    // Assert
    assert_eq!(words, ["东", "北", "东北", "西南", "南"]);
}

#[test]
fn wind_terrace_grades_by_elapsed_time() {
    // Arrange
    let catalogue = catalogue();
    let wind = catalogue.trial(Trial::WindTerrace).unwrap();

    // Act
    let grades: Vec<Grade> = [100, 240, 241, 360, 479, 599]
        .map(|secs| wind.grade_for(secs))
        .to_vec();

    // Assert
    assert_eq!(
        grades,
        [Grade::S, Grade::S, Grade::A, Grade::A, Grade::B, Grade::C]
    );
}

#[test]
fn a_timeout_sends_everyone_home_without_a_clear() {
    // Arrange
    let mut world = world();
    let mut inbox = join(&mut world, "甲", 0, 0);
    let now = Instant::now();
    let key = enter(&mut world, "甲", Trial::BeastValley, 0, now);

    // Act
    tick(&mut world, now + Duration::from_secs(600));

    // Assert
    assert_eq!(run(&world, &key).phase, TrialPhase::Failed);
    let events = drain(&mut inbox);
    assert!(clears(&events).is_empty());
    assert!(matches!(
        events.as_slice(),
        [DungeonSessionEvent::Transfer(transfer)] if transfer.notice.contains("超时")
    ));
}

#[test]
fn a_party_leader_brings_members_who_meet_the_mount_gate() {
    // Arrange
    let mut world = world();
    let mut leader = join(&mut world, "甲", 0, 3);
    let mut ready = join(&mut world, "乙", 0, 3);
    let mut weak = join(&mut world, "丙", 0, 0);
    let (first, second, third) = (
        world.online["甲"].clone(),
        world.online["乙"].clone(),
        world.online["丙"].clone(),
    );
    world.parties.create(&first).expect("party");
    world.parties.accept_invite("甲", &second).expect("join");
    world.parties.accept_invite("甲", &third).expect("join");

    // Act
    let player = world.online["甲"].clone();
    let entry = enter_trial(
        &mut world,
        &player,
        Trial::WindTerrace,
        1,
        DAY,
        Instant::now(),
    )
    .expect("entry");

    // Assert
    assert_eq!(entry.participants, ["甲", "乙"]);
    assert_eq!(run(&world, &entry.key).party_size, 2);
    assert!(
        drain(&mut leader).is_empty()
            && drain(&mut ready).is_empty()
            && drain(&mut weak).is_empty()
    );
}

#[test]
fn members_who_are_offline_do_not_make_the_beast_king_stronger() {
    // Arrange: a full team of six, more than a trial takes, and four are away.
    let mut world = world();
    let names = ["甲", "乙", "丙", "丁", "戊", "己"];
    let _lanes = names.map(|name| join(&mut world, name, 0, 3));
    let first = world.online["甲"].clone();
    world.parties.create(&first).expect("party");
    for name in &names[1..] {
        let member = world.online[*name].clone();
        world.parties.accept_invite("甲", &member).expect("join");
    }
    let too_many = refusal(&mut world, "甲", Trial::BeastValley, 0);
    for name in &names[2..] {
        world.parties.go_offline(name).expect("a member");
        world.online.remove(*name);
    }

    // Act
    let trial = Trial::BeastValley;
    let entry = enter_trial(&mut world, &first, trial, 0, DAY, Instant::now()).expect("entry");

    // Assert
    assert_eq!(too_many, "灵兽谷最多5人组队进入");
    assert_eq!(entry.participants, ["甲", "乙"]);
    assert_eq!(run(&world, &entry.key).party_size, 2);
}

#[test]
fn only_the_party_leader_opens_a_trial() {
    // Arrange
    let mut world = world();
    let _leader = join(&mut world, "甲", 0, 0);
    let _member = join(&mut world, "乙", 0, 0);
    let (first, second) = (world.online["甲"].clone(), world.online["乙"].clone());
    world.parties.create(&first).expect("party");
    world.parties.accept_invite("甲", &second).expect("join");

    // Act
    let reason = refusal(&mut world, "乙", Trial::BeastValley, 0);

    // Assert
    assert_eq!(reason, "只有队长可以开启灵兽谷，队长开启后队员可以进入");
}

fn valley_clear(floor: u16) -> TrialClear {
    TrialClear {
        key: "天乾@beast_valley:1".into(),
        trial: Trial::BeastValley,
        difficulty: 0,
        floor,
        grade: None,
        secs: 80,
    }
}

fn stones(count: u32) -> Vec<RewardEntry> {
    vec![RewardEntry::Item {
        name: "兽魂石".into(),
        count,
    }]
}

#[test]
fn two_floors_a_day_pay_and_every_new_floor_pays_once() {
    // Arrange
    let catalogue = catalogue();
    let beast = catalogue.trial(Trial::BeastValley).unwrap();
    let floors = beast.floors.as_ref().unwrap();
    let mut player = PlayerState::default();
    player.trials.beast_valley_best = 4;

    // Act: 3 and 4 again, then 5 (a milestone) and 6 for the first time.
    let mut results = Vec::new();
    for _ in 0..4 {
        let floor = todays_floor(&player, floors, DAY);
        let rewards = settle_clear(beast, 2, &mut player, &valley_clear(floor), DAY, 0.9);
        results.push((floor, rewards.daily.is_some(), rewards.first_clear));
    }

    // Assert
    assert_eq!(
        results,
        [
            (3, true, vec![]),
            (4, true, vec![]),
            (5, false, stones(3)),
            (6, false, stones(1)),
        ]
    );
    assert_eq!(player.trials.beast_valley_best, 6);
    assert_eq!(todays_floor(&player, floors, DAY + 1), 5);
}

#[test]
fn daily_rewards_grow_with_the_floor_up_to_double() {
    // Arrange
    let catalogue = catalogue();
    let floors = catalogue
        .trial(Trial::BeastValley)
        .unwrap()
        .floors
        .clone()
        .unwrap();

    // Act
    let numen: Vec<RewardEntry> = [1, 6, 11, 500]
        .iter()
        .map(|floor| floors.daily_rewards_on(*floor)[1].clone())
        .collect();

    // Assert
    assert_eq!(
        numen,
        [300, 450, 600, 600].map(|amount| RewardEntry::Numen { amount })
    );
}

#[test]
fn a_death_inside_a_trial_names_the_trial() {
    // Arrange
    let mut world = world();
    let mut inbox = join(&mut world, "甲", 0, 0);
    let now = Instant::now();
    let _key = enter(&mut world, "甲", Trial::BeastValley, 0, now);
    world.online.get_mut("甲").unwrap().dead = true;

    // Act
    crate::dungeon::tick(&mut world, now + Duration::from_secs(1));

    // Assert
    let events = drain(&mut inbox);
    assert!(matches!(
        events.as_slice(),
        [DungeonSessionEvent::Transfer(transfer)]
            if transfer.revive && transfer.notice == "你在灵兽谷中阵亡，被送回杭州城"
    ));
}

#[test]
fn a_member_without_reward_runs_may_still_join_the_open_run() {
    // Arrange
    let mut world = world();
    let _leader = join(&mut world, "甲", 0, 0);
    let _member = join(&mut world, "乙", 0, 0);
    let (first, second) = (world.online["甲"].clone(), world.online["乙"].clone());
    world.parties.create(&first).expect("party");
    world.parties.accept_invite("甲", &second).expect("join");
    let opened = enter_trial(
        &mut world,
        &first,
        Trial::BeastValley,
        0,
        DAY,
        Instant::now(),
    )
    .expect("opened");
    let member = world.online.get_mut("乙").unwrap();
    member.trials.record_run(Trial::BeastValley, DAY);
    member.trials.record_run(Trial::BeastValley, DAY);
    let member = member.clone();

    // Act
    let joined = enter_trial(
        &mut world,
        &member,
        Trial::BeastValley,
        0,
        DAY,
        Instant::now(),
    );

    // Assert
    assert_eq!(joined.expect("joined").key, opened.key);
}

#[test]
fn opening_a_run_needs_the_fee_and_joining_one_is_free() {
    // Arrange
    let mut world = world();
    let _leader = join(&mut world, "甲", 0, 0);
    let _member = join(&mut world, "乙", 0, 0);
    let first = world.online["甲"].clone();
    let mut second = world.online["乙"].clone();
    second.gold = 0;
    world.online.insert("乙".into(), second.clone());
    let mut poor = first.clone();
    poor.gold = crate::v3_rules::dungeon_fee(Trial::BeastValley.id()) - 1;
    world.parties.create(&first).expect("party");
    world.parties.accept_invite("甲", &second).expect("join");
    let mut enter = |player: &PlayerState| {
        enter_trial(
            &mut world,
            player,
            Trial::BeastValley,
            0,
            DAY,
            Instant::now(),
        )
    };

    // Act
    let refused = enter(&poor);
    let opened = enter(&first).expect("opened");
    let joined = enter(&second).expect("joined");

    // Assert
    assert_eq!(
        refused.expect_err("too poor"),
        "钱不够：开启这个副本需要40000钱"
    );
    assert!(opened.opened);
    assert!(!joined.opened);
    assert_eq!(world.dungeons.instances.len(), 1);
}
