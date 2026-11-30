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
    clear_rewards, enter_trial, kill_stage, pet_share_pct, record_damage, tick, TrialClear,
    TrialPhase,
};
use super::{Grade, TrialCatalogue, MOUNT_SLOT, PET_SLOT};
use crate::dungeon::DungeonSessionEvent;
use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;
use crate::world::World;

pub(crate) const TEST_TRIALS: &str = r#"{
  "format": "xlqy-trials",
  "version": 1,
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
      "difficulties": [
        {"name": "普通", "min_progress": 0, "scale_pct": 100, "reward_pct": 100},
        {"name": "困难", "min_progress": 3, "scale_pct": 160, "reward_pct": 150},
        {"name": "噩梦", "min_progress": 6, "scale_pct": 250, "reward_pct": 200}
      ],
      "waves": [
        {"spot": {"x": 1600, "y": 960}, "radius": 224, "monsters": [{"monster": "小妖", "count": 4}]},
        {"spot": {"x": 1900, "y": 960}, "radius": 224, "monsters": [{"monster": "小妖", "count": 2}]}
      ],
      "boss": {"monster": "兽王", "spot": {"x": 2500, "y": 960}},
      "checkpoints": [],
      "grades": [
        {"grade": "S", "threshold": 60}, {"grade": "A", "threshold": 40},
        {"grade": "B", "threshold": 20}, {"grade": "C", "threshold": 0}
      ],
      "rewards": [
        {"grade": "S", "rewards": [{"kind": "item", "name": "灵泉露", "count": 3}, {"kind": "numen", "amount": 300}]},
        {"grade": "A", "rewards": [{"kind": "item", "name": "灵泉露", "count": 2}]},
        {"grade": "B", "rewards": [{"kind": "item", "name": "灵泉露", "count": 1}]},
        {"grade": "C", "rewards": [{"kind": "item", "name": "宠物经验丹", "count": 1}]}
      ]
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

pub(crate) type Inbox = mpsc::UnboundedReceiver<crate::world::RemoteRecallSessionEvent>;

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
        ..PlayerState::default()
    };
    player.inventory.equip[PET_SLOT] = Some(pet(aptitude));
    player.inventory.equip[MOUNT_SLOT] = Some(mount(tier));
    world.online.insert(name.into(), player);
    let (sender, receiver) = mpsc::unbounded_channel();
    world.remote_recall_senders.insert(name.into(), sender);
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
    let names: Vec<&str> = beast.difficulties.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["普通", "困难", "噩梦"]);
}

#[test]
fn unknown_trial_versions_fields_and_grade_orders_fail_closed() {
    // Arrange
    let future = TEST_TRIALS.replace("\"version\": 1", "\"version\": 2");
    let extra = TEST_TRIALS.replace("\"version\": 1,", "\"version\": 1, \"surprise\": 1,");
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
fn harder_beast_valley_difficulties_are_gated_by_pet_aptitude() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 3, 0);

    // Act
    let nightmare = refusal(&mut world, "甲", Trial::BeastValley, 2);
    let player = world.online["甲"].clone();
    let hard = enter_trial(
        &mut world,
        &player,
        Trial::BeastValley,
        1,
        DAY,
        Instant::now(),
    );

    // Assert
    assert_eq!(nightmare, "灵兽谷噩梦需要宠物资质达到6级");
    assert!(hard.is_ok());
}

#[test]
fn wind_terrace_needs_a_ridden_mount_of_the_difficulty_tier() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 0, 3);
    world.online.get_mut("甲").unwrap().mount_active = false;
    let _other = join(&mut world, "乙", 0, 3);

    // Act
    let walking = refusal(&mut world, "甲", Trial::WindTerrace, 0);
    let nightmare = refusal(&mut world, "乙", Trial::WindTerrace, 2);

    // Assert
    assert_eq!(walking, "御风台需要骑乘坐骑才能进入");
    assert_eq!(nightmare, "御风台噩梦需要坐骑达到6阶");
}

#[test]
fn entry_is_refused_after_the_daily_reward_runs() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 0, 0);
    let player = world.online.get_mut("甲").unwrap();
    player.trials.record_run(Trial::BeastValley, DAY);
    player.trials.record_run(Trial::BeastValley, DAY);

    // Act
    let reason = refusal(&mut world, "甲", Trial::BeastValley, 0);

    // Assert
    assert_eq!(reason, "今日灵兽谷奖励次数已用完（每天2次）");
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
fn difficulty_scales_the_monsters() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 3, 0);

    // Act
    let key = enter(&mut world, "甲", Trial::BeastValley, 1, Instant::now());

    // Assert
    assert!(world.maps[&key]
        .npcs
        .iter()
        .all(|npc| npc.template.life_max == 1_600 && npc.template.exp_reward == 0));
}

#[test]
fn waves_lead_to_the_beast_king_and_the_grade_follows_the_pet_share() {
    // Arrange
    let mut world = world();
    let mut inbox = join(&mut world, "甲", 0, 0);
    let now = Instant::now();
    let key = enter(&mut world, "甲", Trial::BeastValley, 0, now);
    record_damage(&mut world, &key, 700, true);
    record_damage(&mut world, &key, 300, false);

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
    assert_eq!(pet_share_pct(&run), 70);
    let cleared = clears(&drain(&mut inbox));
    assert_eq!(cleared.len(), 1);
    assert_eq!(
        (cleared[0].trial, cleared[0].grade, cleared[0].value),
        (Trial::BeastValley, Grade::S, 70)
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
fn damage_after_the_run_or_outside_instances_is_not_counted() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", 0, 0);
    let key = enter(&mut world, "甲", Trial::BeastValley, 0, Instant::now());
    world
        .dungeons
        .instances
        .get_mut(&key)
        .unwrap()
        .trial
        .as_mut()
        .unwrap()
        .phase = TrialPhase::Finished;

    // Act
    record_damage(&mut world, &key, 500, true);
    record_damage(&mut world, "天乾", 500, true);

    // Assert
    assert_eq!(run(&world, &key).total_damage, 0);
}

#[test]
fn wind_terrace_checkpoints_need_a_mounted_rider_at_the_spot() {
    // Arrange
    let mut world = world();
    let mut inbox = join(&mut world, "甲", 0, 0);
    let now = Instant::now();
    let key = enter(&mut world, "甲", Trial::WindTerrace, 0, now);
    kill_stage(&mut world, &key);

    // Act: guards dead, but the rider is still at the entry.
    tick(&mut world, now + Duration::from_secs(1));
    let waiting = run(&world, &key).stage;
    // Walking (not riding) to the spot does not count either.
    place(&mut world, "甲", &key, 1_750, 480);
    world.online.get_mut("甲").unwrap().mount_active = false;
    tick(&mut world, now + Duration::from_secs(2));
    let walking = run(&world, &key).stage;
    world.online.get_mut("甲").unwrap().mount_active = true;
    tick(&mut world, now + Duration::from_secs(3));
    let riding = run(&world, &key).stage;
    kill_stage(&mut world, &key);
    place(&mut world, "甲", &key, 2_900, 960);
    tick(&mut world, now + Duration::from_secs(200));

    // Assert
    assert_eq!((waiting, walking, riding), (0, 0, 1));
    let cleared = clears(&drain(&mut inbox));
    assert_eq!(cleared.len(), 1);
    assert_eq!((cleared[0].grade, cleared[0].value), (Grade::S, 200));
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
fn beast_valley_grades_by_pet_damage_share() {
    // Arrange
    let catalogue = catalogue();
    let beast = catalogue.trial(Trial::BeastValley).unwrap();

    // Act
    let grades: Vec<Grade> = [100, 60, 59, 40, 20, 19, 0]
        .map(|share| beast.grade_for(share))
        .to_vec();

    // Assert
    assert_eq!(
        grades,
        [
            Grade::S,
            Grade::S,
            Grade::A,
            Grade::A,
            Grade::B,
            Grade::C,
            Grade::C
        ]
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
fn a_party_leader_brings_members_who_meet_the_gate() {
    // Arrange
    let mut world = world();
    let mut leader = join(&mut world, "甲", 3, 0);
    let mut ready = join(&mut world, "乙", 3, 0);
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
        Trial::BeastValley,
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

#[test]
fn rewards_scale_with_difficulty_and_stop_after_the_daily_runs() {
    // Arrange
    let catalogue = catalogue();
    let mut player = PlayerState::default();
    let clear = |difficulty| TrialClear {
        key: "天乾@beast_valley:1".into(),
        trial: Trial::BeastValley,
        difficulty,
        grade: Grade::S,
        value: 80,
    };

    // Act
    let normal = clear_rewards(&catalogue, &player, &clear(0), DAY).unwrap();
    let nightmare = clear_rewards(&catalogue, &player, &clear(2), DAY).unwrap();
    player.trials.record_run(Trial::BeastValley, DAY);
    player.trials.record_run(Trial::BeastValley, DAY);
    let exhausted = clear_rewards(&catalogue, &player, &clear(0), DAY);

    // Assert
    assert_eq!(
        normal,
        [
            RewardEntry::Item {
                name: "灵泉露".into(),
                count: 3
            },
            RewardEntry::Numen { amount: 300 }
        ]
    );
    assert_eq!(
        nightmare,
        [
            RewardEntry::Item {
                name: "灵泉露".into(),
                count: 6
            },
            RewardEntry::Numen { amount: 600 }
        ]
    );
    assert!(exhausted.unwrap_err().contains("奖励次数已用完"));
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
