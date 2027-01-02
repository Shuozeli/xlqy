#![cfg(test)]

use super::*;
use std::path::Path;
use xlqy3_shared::models::{
    EntityState, PlayerState, StoredAssistantActivityConfig, StoredAssistantActivityKind,
    StoredAssistantConfig, StoredAssistantTargetFilter,
};

fn chest_world() -> crate::world::World {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates = crate::world::load_npc_templates(&data).unwrap();
    let mut world = crate::world::World::new(
        templates,
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
    world.spawn_map(
        "灵材秘境",
        &[
            ("npc-template/npc-list/遗落宝箱".into(), 1, 1200, 1000),
            ("npc-template/npc-list/金宝箱".into(), 1, 1250, 1000),
        ],
    );
    world
}

fn player_with_keys(world: &crate::world::World, keys: &[(&str, u16, i32)]) -> PlayerState {
    let mut player = PlayerState {
        name: "自动开箱测试".into(),
        map: "灵材秘境".into(),
        x: 1180,
        y: 1000,
        life: 1000,
        life_max: 1000,
        ..Default::default()
    };
    for (idx, &(key_name, qty, expires_at_day)) in keys.iter().enumerate() {
        let mut slot = world.data.items.new_slot(key_name, qty).unwrap();
        slot.expires_at_day = expires_at_day;
        player.inventory.bag[idx] = Some(slot);
    }
    player.inventory.normalize_source_item_order();
    player
}

#[test]
fn observe_world_exposes_only_keyed_live_chests_when_auto_open_treasure_is_on() {
    let mut world = chest_world();
    let today = crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms());

    // Off: no chests observed even with keys.
    let mut player = player_with_keys(
        &world,
        &[("遗落宝箱钥匙", 1, 0), ("金宝箱钥匙", 1, 0)],
    );
    player.assistant_profile.config.auto_open_treasure = false;
    let obs_off = observe_world(&player, &world, None);
    assert!(obs_off
        .targets
        .iter()
        .all(|t| t.capability != TargetCapability::TreasureChest));

    // On with both keys: both 遗落宝箱 and 金宝箱 exposed as TreasureChest.
    player.assistant_profile.config.auto_open_treasure = true;
    let obs_both = observe_world(&player, &world, None);
    let chest_names: Vec<_> = obs_both
        .targets
        .iter()
        .filter(|t| t.capability == TargetCapability::TreasureChest)
        .map(|t| t.display_name.as_str())
        .collect();
    assert_eq!(chest_names, ["遗落宝箱", "金宝箱"]);

    // On with only 金宝箱钥匙 (and expired 遗落宝箱钥匙): only 金宝箱 exposed.
    let mut player_one = player_with_keys(
        &world,
        &[("遗落宝箱钥匙", 1, today - 1), ("金宝箱钥匙", 1, 0)],
    );
    player_one.assistant_profile.config.auto_open_treasure = true;
    let obs_one = observe_world(&player_one, &world, None);
    let chest_names: Vec<_> = obs_one
        .targets
        .iter()
        .filter(|t| t.capability == TargetCapability::TreasureChest)
        .map(|t| t.display_name.as_str())
        .collect();
    assert_eq!(chest_names, ["金宝箱"]);

    // Full bag skips 遗落宝箱 (prevents futile loop) while still exposing 金宝箱.
    let mut player_full = player_with_keys(
        &world,
        &[("遗落宝箱钥匙", 1, 0), ("金宝箱钥匙", 1, 0)],
    );
    player_full.assistant_profile.config.auto_open_treasure = true;
    let filler = world.data.items.new_slot("金创药", 1).unwrap();
    for slot in 2..player_full.inventory.bag.len() {
        player_full.inventory.bag[slot] = Some(filler.clone());
    }
    let obs_full = observe_world(&player_full, &world, None);
    let chest_names: Vec<_> = obs_full
        .targets
        .iter()
        .filter(|t| t.capability == TargetCapability::TreasureChest)
        .map(|t| t.display_name.as_str())
        .collect();
    assert_eq!(chest_names, ["金宝箱"]);

    // Dead chest is never exposed.
    world.maps.get_mut("灵材秘境").unwrap().npcs[0].state = EntityState::Dead;
    let obs_dead = observe_world(&player, &world, None);
    let chest_names: Vec<_> = obs_dead
        .targets
        .iter()
        .filter(|t| t.capability == TargetCapability::TreasureChest)
        .map(|t| t.display_name.as_str())
        .collect();
    assert_eq!(chest_names, ["金宝箱"]);
}

fn base_player(x: u16, y: u16) -> PlayerObservation {
    PlayerObservation {
        experience: 0,
        numen: 0,
        occupied_bag_slots: 1,
        package_to_open: None,
        efficiency: Default::default(),
        random_charm: None,
        protection: Default::default(),
        capture: Default::default(),
        quick_skill_ids: Default::default(),
        basic_attack_target: String::new(),
        has_living_companions: false,
        pet_is_dead: false,
        entity_id: "player:tester".into(),
        map_id: "灵材秘境".into(),
        x,
        y,
        dead: false,
        mounted: false,
        cast_prepared: true,
        casting_or_gathering: false,
        pending_resource_target_presence: None,
        exclusive_activity: false,
        life: 1000,
        life_max: 1000,
        mana: 500,
        mana_max: 500,
        thew: 500,
        thew_max: 500,
        active_buffs: Vec::new(),
    }
}

fn obs_target(
    id: &str,
    name: &str,
    capability: TargetCapability,
    x: u16,
    y: u16,
    source_dead: bool,
    life: i32,
) -> TargetObservation {
    TargetObservation {
        entity_id: id.into(),
        template_id: format!("tpl/{name}"),
        display_name: name.into(),
        capability,
        level: 0,
        monster_grade: 0,
        boss_kind: 0,
        targets_player: false,
        source_attack_eligible: true,
        blocked_by_escape: false,
        x,
        y,
        source_dead,
        life,
        life_max: life,
        team_damage: 0,
    }
}

#[test]
fn runtime_ranks_pickup_above_open_treasure_above_skin_gather_mine_combat() {
    let mut stored = StoredAssistantConfig {
        auto_open_treasure: true,
        activities: vec![
            StoredAssistantActivityConfig {
                kind: StoredAssistantActivityKind::Pickup,
                enabled: true,
                filter: StoredAssistantTargetFilter::default(),
            },
            StoredAssistantActivityConfig {
                kind: StoredAssistantActivityKind::Skin,
                enabled: true,
                filter: StoredAssistantTargetFilter::default(),
            },
            StoredAssistantActivityConfig {
                kind: StoredAssistantActivityKind::Gather,
                enabled: true,
                filter: StoredAssistantTargetFilter::default(),
            },
            StoredAssistantActivityConfig {
                kind: StoredAssistantActivityKind::Mine,
                enabled: true,
                filter: StoredAssistantTargetFilter::default(),
            },
            StoredAssistantActivityConfig {
                kind: StoredAssistantActivityKind::Combat,
                enabled: true,
                filter: StoredAssistantTargetFilter::default(),
            },
        ],
        ..Default::default()
    };
    let config = Config::try_from(&stored).unwrap();
    let mut runtime = Runtime::default();
    runtime.start(1, 0, config).unwrap();

    let player = base_player(1000, 1000);
    let chest = obs_target("chest-1", "遗落宝箱", TargetCapability::TreasureChest, 1040, 1000, false, 0);
    let gather = obs_target("herb-1", "八级药草", TargetCapability::GatherNode, 1020, 1000, false, 3);
    let corpse = obs_target("beast-1", "灵境雪麟", TargetCapability::SkinnableCorpse, 1010, 1000, true, 0);
    let drop = obs_target("drop-1", "玄天陨铁", TargetCapability::PickupItem, 1060, 1000, false, 1);

    // Pickup beats OpenTreasure
    let intents = runtime.tick(1_000, &player, &[corpse.clone(), gather.clone(), chest.clone(), drop], &[]);
    assert!(matches!(
        intents.as_slice(),
        [Intent::PickupItem { drop_id, .. }] if drop_id == "drop-1"
    ));

    // Without Pickup, OpenTreasure beats Skin, Gather, Mine, Combat
    let mut rt2 = Runtime::default();
    stored.activities[0].enabled = false;
    rt2.start(1, 0, Config::try_from(&stored).unwrap()).unwrap();
    let intents = rt2.tick(1_000, &player, &[corpse, gather, chest], &[]);
    assert!(matches!(
        intents.as_slice(),
        [Intent::ResourceAction { activity: ActivityKind::OpenTreasure, target_entity_id, .. }]
            if target_entity_id == "chest-1"
    ));
}

#[test]
fn runtime_approaches_distant_chest_and_cleanly_resumes_gather_if_stolen_mid_approach() {
    let stored = StoredAssistantConfig {
        auto_open_treasure: true,
        activities: vec![StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Gather,
            enabled: true,
            filter: StoredAssistantTargetFilter::default(),
        }],
        ..Default::default()
    };
    let mut runtime = Runtime::default();
    runtime.start(1, 0, Config::try_from(&stored).unwrap()).unwrap();

    let player = base_player(1000, 1000);
    let distant_chest = obs_target("chest-far", "遗落宝箱", TargetCapability::TreasureChest, 1400, 1000, false, 0);
    let gather = obs_target("herb-1", "八级药草", TargetCapability::GatherNode, 1020, 1000, false, 3);

    // Tick 1: starts approaching distant chest
    let intents = runtime.tick(1_000, &player, &[gather.clone(), distant_chest], &[]);
    let nav_id = match intents.as_slice() {
        [Intent::NavigateToEntity {
            navigation_id,
            activity: ActivityKind::OpenTreasure,
            target_entity_id,
            ..
        }] if target_entity_id == "chest-far" => *navigation_id,
        other => panic!("expected NavigateToEntity(OpenTreasure), got {other:?}"),
    };
    runtime.navigation_stopped(nav_id);

    // Tick 2: chest was stolen/dead (no longer observed as TreasureChest); must drop target & gather!
    let intents = runtime.tick(2_000, &player, &[gather], &[]);
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::ResourceAction {
                activity: ActivityKind::Gather,
                target_entity_id,
                ..
            }] if target_entity_id == "herb-1"
        ),
        "expected clean fallback to Gather after chest stolen mid-approach, got {intents:?}"
    );
}
