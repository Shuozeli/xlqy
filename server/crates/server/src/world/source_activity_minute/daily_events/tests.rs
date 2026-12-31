use super::*;
use crate::death_scripts::{
    SourceDeathScriptCatalogue, SourceScriptClock, SourceScriptEnvironment,
};
use crate::world::{MapInstance, SourceMapNpcCatalogue};
use chrono::{TimeZone, Timelike};
use rand::SeedableRng;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use xlqy3_shared::models::{AscClass, PlayerState, S2cMsg};

const MAPS: [&str; 6] = [
    HANG_ZHOU,
    WAN_XIE_MAP,
    WU_XING_MAP,
    "仙霞岭",
    "天目山",
    "天台山",
];

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn time(hour: u32, minute: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hour, minute, 0).expect("valid fixture time")
}

/// Production templates, death scripts and items on empty maps; only
/// passability is a fully open synthetic grid.
fn event_world() -> World {
    let data = data_dir();
    let mut passability = crate::passability::PassabilityMap::new();
    for map in MAPS {
        passability.insert_test_map(map, 200, 500, vec![0; 200 * 500]);
    }
    let mut world = World::new(
        crate::world::load_npc_templates(&data).expect("source NPC templates"),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::load(&data).expect("source mounts"),
    );
    world.data_mut().source_map_npcs =
        SourceMapNpcCatalogue::load(&data).expect("source populations");
    world.source_death_scripts =
        SourceDeathScriptCatalogue::load(&data).expect("source death scripts");
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("source items");
    for map in MAPS {
        world.maps.insert(map.into(), MapInstance::new(map.into()));
    }
    world
}

fn count(world: &World, map: &str, name: &str) -> usize {
    world.maps[map]
        .npcs
        .iter()
        .filter(|npc| npc.template.name == name)
        .count()
}

fn total(world: &World) -> usize {
    world.maps.values().map(|map| map.npcs.len()).sum()
}

fn chat(events: &mut tokio::sync::broadcast::Receiver<S2cMsg>) -> Vec<String> {
    let mut messages = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } = event {
            messages.push(text);
        }
    }
    messages
}

fn remove_all(world: &mut World, map: &str, name: &str) {
    world
        .maps
        .get_mut(map)
        .expect("fixture map")
        .npcs
        .retain(|npc| npc.template.name != name);
}

fn subscribe(world: &World) -> tokio::sync::broadcast::Receiver<S2cMsg> {
    world.maps[HANG_ZHOU].observe()
}

// ── ChuXie ───────────────────────────────────────────────────────────────────

#[test]
fn chu_xie_opening_spawns_the_wan_xie_population_once() {
    // Arrange
    let mut world = event_world();
    let mut events = subscribe(&world);

    // Act
    world.run_source_chu_xie_minute(time(20, 0));
    world.run_source_chu_xie_minute(time(20, 1));

    // Assert
    for (name, expected) in CHU_XIE_ROWS {
        assert_eq!(
            count(&world, WAN_XIE_MAP, name),
            *expected as usize,
            "{name}"
        );
    }
    assert_eq!(total(&world), 19);
    assert!(world.maps[WAN_XIE_MAP]
        .npcs
        .iter()
        .all(|npc| npc.template.source_type == 1));
    assert_eq!(world.source_script_var("除邪"), 1);
    assert_eq!(
        chat(&mut events),
        ["邪灵瘟王惊现万邪岭！", "20点至22点的万邪岭除邪活动开始了！"]
    );
}

#[test]
fn chu_xie_outside_its_opening_window_spawns_nothing() {
    // Arrange
    let mut world = event_world();

    // Act
    for (hour, minute) in [(19, 59), (20, 15), (21, 0), (8, 0)] {
        world.run_source_chu_xie_minute(time(hour, minute));
    }

    // Assert
    assert_eq!(total(&world), 0);
    assert_eq!(world.source_script_var("除邪"), 0);
}

#[test]
fn chu_xie_rearm_window_clears_the_guard_without_removing_the_boss() {
    // Arrange
    let mut world = event_world();
    world.run_source_chu_xie_minute(time(20, 0));

    // Act
    world.run_source_chu_xie_minute(time(20, 16));

    // Assert
    assert_eq!(world.source_script_var("除邪"), 0);
    assert_eq!(count(&world, WAN_XIE_MAP, "邪灵瘟王"), 1);
}

// ── WuXing ───────────────────────────────────────────────────────────────────

#[test]
fn wu_xing_noon_opening_spawns_the_king_and_guards_once() {
    // Arrange
    let mut world = event_world();
    let mut events = subscribe(&world);

    // Act
    world.run_source_town_activity_minute(time(12, 3));
    world.run_source_town_activity_minute(time(12, 4));

    // Assert
    assert_eq!(count(&world, WU_XING_MAP, "五行妖王"), 1);
    assert_eq!(count(&world, WU_XING_MAP, "涅火刀将"), 4);
    assert_eq!(count(&world, WU_XING_MAP, "幂海幻女"), 2);
    assert_eq!(world.source_script_var("五行"), 1);
    assert_eq!(
        chat(&mut events),
        [
            "五行妖王惊现五行山山洞三层！",
            "12点至13点的五行山山洞三层经验双倍时间开始了！"
        ]
    );
}

#[test]
fn wu_xing_rearm_lets_the_evening_window_spawn_with_its_own_text() {
    // Arrange
    let mut world = event_world();
    world.run_source_town_activity_minute(time(12, 0));
    world.run_source_town_activity_minute(time(12, 15));
    remove_all(&mut world, WU_XING_MAP, "五行妖王");
    let mut events = subscribe(&world);

    // Act
    world.run_source_town_activity_minute(time(20, 14));

    // Assert
    assert_eq!(count(&world, WU_XING_MAP, "五行妖王"), 1);
    assert_eq!(count(&world, WU_XING_MAP, "涅火刀将"), 8);
    assert!(
        chat(&mut events).contains(&"20点至21点的五行山山洞三层经验双倍时间开始了！".to_string())
    );
}

#[test]
fn wu_xing_outside_its_windows_spawns_nothing() {
    // Arrange
    let mut world = event_world();

    // Act
    for (hour, minute) in [(11, 59), (12, 21), (19, 59), (20, 21)] {
        world.run_source_town_activity_minute(time(hour, minute));
    }

    // Assert
    assert_eq!(count(&world, WU_XING_MAP, "五行妖王"), 0);
}

// ── WuDuChongWang / DWFG ─────────────────────────────────────────────────────

#[test]
fn wu_du_first_minute_releases_five_kings_on_each_mountain() {
    // Arrange
    let mut world = event_world();
    let mut events = subscribe(&world);

    // Act
    world.run_source_trailing_activity_minute(time(11, 0));

    // Assert
    for map in WU_DU_MAPS {
        assert_eq!(count(&world, map, "五毒虫王"), 5, "{map}");
    }
    assert_eq!(world.source_script_var("端午放怪"), 3);
    assert_eq!(
        chat(&mut events),
        [
            "五毒虫王正在仙霞岭残害人畜！",
            "五毒虫王正在天目山残害人畜！",
            "五毒虫王正在天台山残害人畜！"
        ]
    );
}

#[test]
fn wu_du_refills_only_cleared_maps_until_five_batches() {
    // Arrange
    let mut world = event_world();
    world.run_source_trailing_activity_minute(time(19, 0));
    for map in WU_DU_MAPS {
        remove_all(&mut world, map, "五毒虫王");
    }

    // Act
    world.run_source_trailing_activity_minute(time(19, 1));

    // Assert: batches 4 and 5 go to 仙霞岭 and 天目山; 天台山 stays empty.
    assert_eq!(world.source_script_var("端午放怪"), 5);
    assert_eq!(count(&world, "仙霞岭", "五毒虫王"), 5);
    assert_eq!(count(&world, "天目山", "五毒虫王"), 5);
    assert_eq!(count(&world, "天台山", "五毒虫王"), 0);
}

#[test]
fn wu_du_does_not_stack_on_a_map_with_living_kings() {
    // Arrange
    let mut world = event_world();
    world.run_source_trailing_activity_minute(time(11, 0));

    // Act
    world.run_source_trailing_activity_minute(time(11, 30));

    // Assert
    assert_eq!(count(&world, "仙霞岭", "五毒虫王"), 5);
    assert_eq!(world.source_script_var("端午放怪"), 3);
}

#[test]
fn wu_du_reset_window_clears_the_batch_counter_and_spawns_nothing() {
    // Arrange
    let mut world = event_world();
    world.set_source_script_var("端午放怪", 5);

    // Act
    world.run_source_trailing_activity_minute(time(11, 56));

    // Assert
    assert_eq!(world.source_script_var("端午放怪"), 0);
    assert_eq!(total(&world), 0);
}

#[test]
fn wu_du_outside_its_windows_spawns_nothing() {
    // Arrange
    let mut world = event_world();

    // Act
    for (hour, minute) in [(10, 59), (12, 1), (18, 59), (20, 1)] {
        world.run_source_trailing_activity_minute(time(hour, minute));
    }

    // Assert
    assert_eq!(total(&world), 0);
}

// ── KaoYan ───────────────────────────────────────────────────────────────────

#[test]
fn kao_yan_opening_spawns_three_hundred_oxen_once() {
    // Arrange
    let mut world = event_world();
    let mut events = subscribe(&world);

    // Act
    world.run_source_kao_yan_minute(time(20, 0));
    world.run_source_kao_yan_minute(time(20, 5));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "青牛"), 300);
    assert_eq!(world.source_script_var("青牛刷怪"), 1);
    assert_eq!(
        chat(&mut events),
        ["神魔大考验已经开始了，请大家到杭州城附近寻找青牛接受考验！"]
    );
}

#[test]
fn kao_yan_close_removes_every_ox() {
    // Arrange
    let mut world = event_world();
    world.run_source_town_activity_minute(time(20, 0));
    let mut events = subscribe(&world);

    // Act
    world.run_source_town_activity_minute(time(22, 0));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "青牛"), 0);
    assert_eq!(world.source_script_var("青牛刷怪"), 0);
    assert_eq!(
        chat(&mut events),
        ["神魔大考验已经结束了，没有杀完牛精的玩家在结束后杀死仍能获得奖励！"]
    );
}

#[test]
fn kao_yan_outside_its_windows_spawns_nothing() {
    // Arrange
    let mut world = event_world();

    // Act
    for (hour, minute) in [(19, 59), (20, 11), (21, 30)] {
        world.run_source_town_activity_minute(time(hour, minute));
    }

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "青牛"), 0);
}

// ── NianShou ─────────────────────────────────────────────────────────────────

#[test]
fn nian_shou_half_hour_wave_replaces_the_first_fifty() {
    // Arrange
    let mut world = event_world();
    world.run_source_town_activity_minute(time(16, 0));
    let first: Vec<String> = world.maps[HANG_ZHOU]
        .npcs
        .iter()
        .filter(|npc| npc.template.name == "年兽")
        .map(|npc| npc.id.clone())
        .collect();

    // Act
    world.run_source_town_activity_minute(time(16, 30));

    // Assert
    assert_eq!(first.len(), 50);
    assert_eq!(count(&world, HANG_ZHOU, "年兽"), 50);
    assert!(world.maps[HANG_ZHOU]
        .npcs
        .iter()
        .all(|npc| !first.contains(&npc.id)));
}

#[test]
fn nian_shou_between_waves_spawns_nothing() {
    // Arrange
    let mut world = event_world();

    // Act
    world.run_source_town_activity_minute(time(16, 15));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "年兽"), 0);
}

#[test]
fn nian_shou_seventeen_hundred_removes_the_beasts() {
    // Arrange
    let mut world = event_world();
    world.run_source_town_activity_minute(time(16, 30));

    // Act: 17:00:30 is outside Main's 16:00-17:00 gate; the removal still runs.
    world
        .run_source_town_activity_minute(NaiveTime::from_hms_opt(17, 0, 30).expect("fixture time"));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "年兽"), 0);
}

// ── JinZhu ───────────────────────────────────────────────────────────────────

#[test]
fn jin_zhu_hour_and_half_hour_waves_spawn_pigs_then_rats_without_chests() {
    // Arrange
    let mut world = event_world();
    let mut events = subscribe(&world);

    // Act
    world.run_source_town_activity_minute(time(8, 0));
    world.run_source_town_activity_minute(time(8, 30));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "小金猪"), 300);
    assert_eq!(count(&world, HANG_ZHOU, "灵鼠"), 300);
    assert_eq!(count(&world, HANG_ZHOU, "财神的宝箱"), 0);
    assert_eq!(
        chat(&mut events),
        ["小金猪出现在杭州城外！", "灵鼠出现在杭州城外！"]
    );
}

#[test]
fn jin_zhu_late_morning_does_not_repeat_the_source_every_minute_pig_wave() {
    // Arrange
    let mut world = event_world();

    // Act
    for minute in [31, 45, 59] {
        world.run_source_town_activity_minute(time(11, minute));
    }

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "小金猪"), 0);
}

#[test]
fn jin_zhu_noon_removes_pigs_and_rats() {
    // Arrange
    let mut world = event_world();
    world.run_source_town_activity_minute(time(11, 0));
    world.run_source_town_activity_minute(time(11, 30));

    // Act
    world
        .run_source_town_activity_minute(NaiveTime::from_hms_opt(12, 0, 40).expect("fixture time"));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "小金猪"), 0);
    assert_eq!(count(&world, HANG_ZHOU, "灵鼠"), 0);
}

#[test]
fn jin_zhu_before_eight_spawns_nothing() {
    // Arrange
    let mut world = event_world();

    // Act
    world.run_source_town_activity_minute(time(7, 59));

    // Assert
    assert_eq!(total(&world), 0);
}

// ── Refill events: ChuCao, GuaiRen, SongLi, WuYi ────────────────────────────

#[test]
fn chu_cao_refills_fifty_fields_only_when_none_is_listed() {
    // Arrange
    let mut world = event_world();
    let mut events = subscribe(&world);

    // Act
    world.run_source_town_activity_minute(time(16, 1));
    world.run_source_town_activity_minute(time(16, 2));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "未锄草的田地"), 50);
    let field_messages = chat(&mut events)
        .into_iter()
        .filter(|text| text == "杭州城外有未锄草的田地，大家带上寻宝锄快去帮忙锄草吧！")
        .count();
    assert_eq!(field_messages, 1);
}

#[test]
fn chu_cao_after_all_fields_are_hoed_refills_again() {
    // Arrange
    let mut world = event_world();
    world.run_source_town_activity_minute(time(16, 1));
    remove_all(&mut world, HANG_ZHOU, "未锄草的田地");

    // Act
    world.run_source_town_activity_minute(time(16, 40));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "未锄草的田地"), 50);
}

#[test]
fn guai_ren_refills_fifty_disguised_men_in_its_hour() {
    // Arrange
    let mut world = event_world();
    let mut events = subscribe(&world);

    // Act
    world.run_source_town_activity_minute(time(15, 0));
    world.run_source_town_activity_minute(time(15, 30));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "杭州城怪人"), 50);
    assert!(chat(&mut events).contains(&"杭州城出现大批乔装的鬼王兵团，大家快去找啊！".to_string()));
}

#[test]
fn guai_ren_after_the_hour_clears_the_new_year_counters_without_spawning() {
    // Arrange
    let mut world = event_world();
    for name in GUAI_REN_COUNTERS {
        world.set_source_script_var(name, 7);
    }

    // Act
    world.run_source_town_activity_minute(time(16, 5));

    // Assert
    for name in GUAI_REN_COUNTERS {
        assert_eq!(world.source_script_var(name), 0, "{name}");
    }
    assert_eq!(count(&world, HANG_ZHOU, "杭州城怪人"), 0);
}

#[test]
fn song_li_refills_fifty_residents_in_its_hour() {
    // Arrange
    let mut world = event_world();

    // Act
    world.run_source_town_activity_minute(time(17, 0));
    world.run_source_town_activity_minute(time(17, 1));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "杭州城居民"), 50);
}

#[test]
fn wu_yi_adds_fifty_fields_once_instead_of_every_minute() {
    // Arrange
    let mut world = event_world();
    let mut events = subscribe(&world);

    // Act
    for minute in 0..5 {
        world.run_source_trailing_activity_minute(time(17, minute));
    }

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "荒废的农田"), 50);
    assert_eq!(
        chat(&mut events),
        ["农田保卫战现在开始了,大量的农田等着你来保护！"]
    );
}

#[test]
fn refill_events_outside_their_hours_spawn_nothing() {
    // Arrange
    let mut world = event_world();

    // Act
    for (hour, minute) in [(14, 59), (16, 1), (18, 1), (13, 0)] {
        let at = NaiveTime::from_hms_opt(hour, minute, 0).expect("fixture time");
        if hour == 16 {
            // 16:01 is inside ChuCao; check the 怪人 window alone.
            world.run_source_guai_ren_minute(at);
            continue;
        }
        world.run_source_town_activity_minute(at);
        world.run_source_trailing_activity_minute(at);
    }

    // Assert
    for name in ["未锄草的田地", "杭州城怪人", "杭州城居民", "荒废的农田"] {
        assert_eq!(count(&world, HANG_ZHOU, name), 0, "{name}");
    }
}

// ── FangHuo ──────────────────────────────────────────────────────────────────

#[test]
fn fang_huo_opening_spawns_fifty_arsonists_once() {
    // Arrange
    let mut world = event_world();
    let mut events = subscribe(&world);

    // Act
    world.run_source_town_activity_minute(time(14, 0));
    world.run_source_town_activity_minute(time(14, 30));

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "可疑的放火人"), 50);
    assert_eq!(world.source_script_var("元宵"), 1);
    assert_eq!(
        chat(&mut events),
        ["杭州城来了大量可疑的放火人，快带上天女送的天眼灵符辨别!"]
    );
}

/// One admitted connection whose combat-reward channel receives the
/// `GiveItemToAll` grant.
fn connect(
    world: &mut World,
    name: &str,
) -> tokio::sync::mpsc::Receiver<crate::world::CombatSessionEvent> {
    let player = PlayerState {
        name: name.into(),
        map: HANG_ZHOU.into(),
        ..PlayerState::default()
    };
    world.online.insert(name.into(), player);
    world.register_npc_detection_player(name, 0);
    let (sender, receiver) = tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world.mailboxes.combat.attach(name.into(), sender);
    receiver
}

#[test]
fn fang_huo_cleared_city_gives_every_connection_a_bound_guard_gift() {
    // Arrange
    let mut world = event_world();
    let mut rewards = connect(&mut world, "守城者");
    world.run_source_fang_huo_minute(time(14, 0));
    remove_all(&mut world, HANG_ZHOU, "可疑的放火人");
    let mut events = subscribe(&world);

    // Act
    world.run_source_fang_huo_minute(time(15, 0));

    // Assert
    assert_eq!(chat(&mut events), [FANG_HUO_SUCCESS]);
    assert_eq!(world.source_script_var("元宵"), 0);
    let Ok(crate::world::CombatSessionEvent::Reward(reward)) = rewards.try_recv() else {
        panic!("connected player received no 护国礼包");
    };
    assert_eq!(reward.target_player, "守城者");
    assert_eq!(
        reward.script_operations,
        [crate::death_scripts::SourcePlayerOperation::GiveItem(
            crate::death_scripts::SourceScriptItem {
                name: "护国礼包".into(),
                quantity: 1,
                bound: true,
                ib_flag: 0,
                expires_after_days: 0,
            }
        )]
    );
    assert!(rewards.try_recv().is_err());
}

#[test]
fn fang_huo_settlement_with_a_living_centurion_broadcasts_failure_without_gifts() {
    // Arrange
    let mut world = event_world();
    let mut rewards = connect(&mut world, "守城者");
    world.run_source_fang_huo_minute(time(14, 0));
    remove_all(&mut world, HANG_ZHOU, "可疑的放火人");
    world.publish_task_world_actions(super::spawns(HANG_ZHOU, &[("天兵百夫长", 1)]));
    let mut events = subscribe(&world);

    // Act
    world.run_source_fang_huo_minute(time(15, 2));

    // Assert
    assert_eq!(
        chat(&mut events),
        ["活动结束，因为未杀死所有天兵百夫长，无法获得全服奖励！"]
    );
    assert_eq!(world.source_script_var("元宵"), 0);
    assert!(rewards.try_recv().is_err());
}

#[test]
fn fang_huo_settlement_runs_once_per_activity() {
    // Arrange
    let mut world = event_world();
    let mut rewards = connect(&mut world, "守城者");
    world.run_source_town_activity_minute(time(14, 0));
    remove_all(&mut world, HANG_ZHOU, "可疑的放火人");
    world.run_source_town_activity_minute(time(15, 0));
    let _ = rewards.try_recv();

    // Act
    world.run_source_town_activity_minute(time(15, 1));

    // Assert
    assert!(rewards.try_recv().is_err());
}

#[test]
fn fang_huo_reward_item_exists_in_the_catalogue() {
    // Arrange
    let world = event_world();

    // Act
    let definition = world.data.items.definition(FANG_HUO_REWARD);

    // Assert
    assert!(definition.is_some());
}

// ── Click and death script paths ─────────────────────────────────────────────

fn local_unix_ms(hour: u32, minute: u32) -> u64 {
    chrono::Local
        .with_ymd_and_hms(2026, 11, 18, hour, minute, 0)
        .single()
        .expect("unambiguous fixture time")
        .timestamp_millis() as u64
}

/// Run one shipped server click script for `actor`, standing on the first
/// listed `npc_name`, through the authoritative task VM; publish its world
/// actions exactly as the session does after a durable commit.
fn click(
    world: &mut World,
    script_id: &str,
    npc_name: &str,
    mut actor: PlayerState,
    at: (u32, u32),
) -> (PlayerState, crate::task_ir::DialogueAdvance) {
    let npc = world.maps[HANG_ZHOU]
        .npcs
        .iter()
        .find(|npc| npc.template.name == npc_name)
        .unwrap_or_else(|| panic!("{npc_name} was not spawned"))
        .clone();
    actor.map = HANG_ZHOU.into();
    actor.x = npc.x;
    actor.y = npc.y;
    world.online.insert(actor.name.clone(), actor.clone());
    world.register_npc_detection_player(&actor.name, 0);
    let ir = world.data_mut().task_ir.take().expect("task IR");
    let script = ir.script(script_id).expect("shipped click script");
    let mut session =
        crate::task_ir::TaskDialogueSession::new(script, npc.id.clone(), &actor).expect("VM");
    session.apply_source_unix_ms(local_unix_ms(at.0, at.1));
    let online = world.source_connection_snapshot();
    let advance = {
        let World {
            data: game_data,
            maps,
            source_drops,
            source_death_scripts,
            ..
        } = &mut *world;
        let crate::world::GameData {
            task_objectives,
            items,
            crafting,
            skills,
            source_portals,
            passability,
            source_flowers,
            ..
        } = &**game_data;
        session
            .start_with_authoritative_world_runtime(
                &mut actor,
                task_objectives,
                items,
                crafting,
                skills,
                &ir,
                &online,
                maps,
                source_portals,
                passability,
                source_drops,
                source_flowers,
                source_death_scripts,
            )
            .expect("click script runs in the selected VM")
    };
    world.data_mut().task_ir = Some(ir);
    world.online.insert(actor.name.clone(), actor.clone());
    world.publish_task_world_actions(advance.world_actions.clone());
    (actor, advance)
}

fn task_world() -> World {
    let mut world = event_world();
    world.data_mut().task_ir =
        Some(crate::task_ir::TaskIrCatalogue::load(&data_dir()).expect("task IR"));
    world
}

fn hidden(world: &World, name: &str) -> usize {
    world.maps[HANG_ZHOU]
        .npcs
        .iter()
        .filter(|npc| {
            npc.template.name == name && npc.state == xlqy3_shared::models::EntityState::Dead
        })
        .count()
}

#[test]
fn arsonist_click_with_a_sky_eye_charm_reveals_one_heavenly_soldier() {
    // Arrange
    let mut world = task_world();
    world.run_source_town_activity_minute(time(14, 0));
    let mut actor = PlayerState {
        name: "辨火者".into(),
        level: 60,
        ..PlayerState::default()
    };
    actor.inventory.bag[0] = Some(
        world
            .data
            .items
            .new_source_slot("天眼灵符", 1)
            .expect("天眼灵符"),
    );

    // Act
    let (actor, advance) = click(
        &mut world,
        "task/活动/可疑的放火人.txt",
        "可疑的放火人",
        actor,
        (14, 10),
    );

    // Assert
    assert!(advance.complete);
    assert_eq!(hidden(&world, "可疑的放火人"), 1);
    let soldiers: usize = ["天兵十夫长", "天兵百夫长", "天兵千夫长", "天庭大将"]
        .into_iter()
        .map(|name| count(&world, HANG_ZHOU, name))
        .sum();
    assert_eq!(soldiers, 1);
    assert!(actor
        .inventory
        .bag
        .iter()
        .flatten()
        .all(|slot| slot.name != "天眼灵符"));
}

#[test]
fn arsonist_click_without_a_charm_reveals_nothing() {
    // Arrange
    let mut world = task_world();
    world.run_source_town_activity_minute(time(14, 0));
    let actor = PlayerState {
        name: "路人".into(),
        ..PlayerState::default()
    };

    // Act
    click(
        &mut world,
        "task/活动/可疑的放火人.txt",
        "可疑的放火人",
        actor,
        (14, 10),
    );

    // Assert
    assert_eq!(hidden(&world, "可疑的放火人"), 0);
    assert_eq!(count(&world, HANG_ZHOU, "天兵十夫长"), 0);
}

#[test]
fn disguised_man_click_in_its_hour_reveals_a_ghost_king_guard() {
    // Arrange
    let mut world = task_world();
    world.run_source_town_activity_minute(time(15, 0));
    let actor = PlayerState {
        name: "识破者".into(),
        level: 50,
        ..PlayerState::default()
    };

    // Act
    click(
        &mut world,
        "task/活动/元旦怪人放怪.txt",
        "杭州城怪人",
        actor,
        (15, 10),
    );

    // Assert
    assert_eq!(hidden(&world, "杭州城怪人"), 1);
    let revealed: usize = ["鬼王近卫", "鬼王近卫精锐", "鬼王近卫头目"]
        .into_iter()
        .map(|name| count(&world, HANG_ZHOU, name))
        .sum();
    assert_eq!(revealed, 1);
}

#[test]
fn abandoned_field_click_with_a_reveal_charm_reveals_one_field_monster() {
    // Arrange
    let mut world = task_world();
    world.run_source_trailing_activity_minute(time(17, 0));
    let mut actor = PlayerState {
        name: "护田者".into(),
        ..PlayerState::default()
    };
    actor.inventory.bag[0] = Some(
        world
            .data
            .items
            .new_source_slot("五行显形符", 1)
            .expect("五行显形符"),
    );

    // Act
    click(
        &mut world,
        "task/活动/护田出怪.txt",
        "荒废的农田",
        actor,
        (17, 10),
    );

    // Assert
    assert_eq!(hidden(&world, "荒废的农田"), 1);
    let revealed: usize = ["贲牛怪", "百眼蛇妖", "毒仙姑", "赤郎君", "黄风怪"]
        .into_iter()
        .map(|name| count(&world, HANG_ZHOU, name))
        .sum();
    assert_eq!(revealed, 1);
}

#[test]
fn resident_gift_click_with_a_gift_box_hides_the_resident_and_rewards() {
    // Arrange
    let mut world = task_world();
    world.run_source_town_activity_minute(time(17, 0));
    let mut actor = PlayerState {
        name: "送礼者".into(),
        ..PlayerState::default()
    };
    actor.inventory.bag[0] = Some(
        world
            .data
            .items
            .new_source_slot("圣诞节礼盒", 1)
            .expect("圣诞节礼盒"),
    );

    // Act
    let (actor, advance) = click(
        &mut world,
        "task/活动/圣诞送礼奖励脚本.txt",
        "杭州城居民",
        actor,
        (17, 10),
    );

    // Assert
    assert!(advance.mutated);
    assert_eq!(hidden(&world, "杭州城居民"), 1);
    assert!(actor
        .inventory
        .bag
        .iter()
        .flatten()
        .all(|slot| slot.name != "圣诞节礼盒"));
}

#[test]
fn green_ox_click_in_the_evening_summons_the_class_ox_spirit() {
    // Arrange
    let mut world = task_world();
    world.run_source_town_activity_minute(time(20, 0));
    let actor = PlayerState {
        name: "应考者".into(),
        level: 60,
        asc_class: AscClass::First,
        ..PlayerState::default()
    };

    // Act
    click(
        &mut world,
        "task/活动/青牛出怪脚本.txt",
        "青牛",
        actor,
        (20, 30),
    );

    // Assert
    assert_eq!(count(&world, HANG_ZHOU, "铁牛精"), 1);
    assert_eq!(count(&world, HANG_ZHOU, "青牛"), 300);
}

/// Kill one spawned NPC through its real template death script.
fn kill_solo(
    world: &mut World,
    map: &str,
    npc: &str,
    at: NaiveTime,
) -> crate::death_scripts::SourceDeathOutcome {
    let template = world.maps[map]
        .npcs
        .iter()
        .find(|candidate| candidate.template.name == npc)
        .map(|candidate| candidate.template.clone())
        .unwrap_or_else(|| panic!("{npc} was not spawned in {map}"));
    let player = PlayerState {
        name: "活动测试者".into(),
        map: map.into(),
        level: 90,
        asc_class: AscClass::Third,
        ..PlayerState::default()
    };
    let mut players = HashMap::from([(player.name.clone(), player)]);
    let environment = SourceScriptEnvironment {
        online_names: vec!["活动测试者".into()],
        clock: Some(SourceScriptClock {
            weekday: 3,
            seconds_since_midnight: at.num_seconds_from_midnight(),
        }),
        ..SourceScriptEnvironment::default()
    };
    let mut rng = rand::rngs::SmallRng::seed_from_u64(5);
    let outcome = world.source_death_scripts.execute(
        &template.death_script,
        &template.name,
        "活动测试者",
        &mut players,
        &environment,
        &world.data.items,
        20_000,
        &mut rng,
    );
    assert!(
        outcome.runtime_errors.is_empty(),
        "{:?}",
        outcome.runtime_errors
    );
    outcome
}

fn granted_exp(outcome: &crate::death_scripts::SourceDeathOutcome) -> i64 {
    outcome
        .operations
        .get("活动测试者")
        .into_iter()
        .flatten()
        .filter_map(|operation| match operation {
            crate::death_scripts::SourcePlayerOperation::AddExp(value) => Some(*value),
            _ => None,
        })
        .sum()
}

#[test]
fn spawned_event_bosses_resolve_rewarding_death_scripts() {
    // Arrange
    let mut world = event_world();
    world.run_source_chu_xie_minute(time(20, 0));
    world.run_source_town_activity_minute(time(20, 0));
    world.run_source_trailing_activity_minute(time(19, 0));

    // Act
    let outcomes = [
        (WAN_XIE_MAP, "邪灵瘟王"),
        (WU_XING_MAP, "五行妖王"),
        ("仙霞岭", "五毒虫王"),
    ]
    .map(|(map, npc)| (npc, kill_solo(&mut world, map, npc, time(20, 30))));

    // Assert
    for (npc, outcome) in &outcomes {
        assert!(
            granted_exp(outcome) > 0,
            "{npc} death script granted no EXP"
        );
    }
    assert_eq!(
        outcomes[2]
            .1
            .spawns
            .iter()
            .filter(|spawn| spawn.npc_name == "五毒虫")
            .count(),
        5
    );
}

/// An unpopulated map as production starts it, with its event monsters.
fn wu_xing_event_on_an_unloaded_map() -> World {
    let mut world = event_world();
    world.maps.get_mut(WU_XING_MAP).expect("map").populated = false;
    world.run_source_wu_xing_minute(time(12, 0));
    world
}

#[test]
fn the_first_visitor_does_not_wipe_the_event_monsters() {
    // Arrange
    let mut world = wu_xing_event_on_an_unloaded_map();

    // Act
    let loaded = world.ensure_map_populated(WU_XING_MAP);

    // Assert
    assert!(loaded);
    assert_eq!(count(&world, WU_XING_MAP, "五行妖王"), 1);
    assert_eq!(count(&world, WU_XING_MAP, "涅火刀将"), 4);
    assert!(world.maps[WU_XING_MAP].npcs.len() > 7, "its own monsters are there too");
}

#[test]
fn an_idle_map_unloads_its_own_monsters_and_keeps_the_events() {
    // Arrange
    let mut world = wu_xing_event_on_an_unloaded_map();
    world.ensure_map_populated(WU_XING_MAP);
    let start = std::time::Instant::now();
    world.evict_idle_public_maps(start);

    // Act
    let idle = std::time::Duration::from_secs(crate::world::PUBLIC_MAP_IDLE_EVICT_SECS + 1);
    world.evict_idle_public_maps(start + idle);

    // Assert
    assert!(!world.maps[WU_XING_MAP].populated);
    assert_eq!(world.maps[WU_XING_MAP].npcs.len(), 7);
    assert_eq!(count(&world, WU_XING_MAP, "五行妖王"), 1);
}

#[test]
fn event_monsters_on_an_unloaded_map_still_expire() {
    // Arrange
    let mut world = wu_xing_event_on_an_unloaded_map();
    let data = std::sync::Arc::clone(&world.data);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(3);

    // Act
    let map = world.maps.get_mut(WU_XING_MAP).expect("map");
    map.process_source_npc_lifecycle(24 * 3_600, &data.passability, &mut rng);

    // Assert
    assert!(world.maps[WU_XING_MAP].npcs.is_empty());
}
