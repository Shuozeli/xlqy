//! Close follow: an idle owned pet or summon stays beside its owner.
use super::{follow_slot, FollowOwner, FOLLOW_SETTLE_X, FOLLOW_SETTLE_Y};
use crate::passability::PassabilityMap;
use crate::world::npc_navigation::RouteWish;
use crate::world::{MapInstance, OwnedSummonAttack};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use xlqy3_shared::models::{
    EntityInteraction, EntityKind, EntityState, NpcInstance, NpcTemplate, S2cMsg,
};

const MAP: &str = "follow";
const OWNER: &str = "owner";
const PET: &str = "pet";

fn open_terrain() -> PassabilityMap {
    let mut terrain = PassabilityMap::new();
    terrain.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    terrain
}

fn actor(id: &str, kind: EntityKind, owner: &str, x: u16, y: u16, speed: u8) -> NpcInstance {
    let template = NpcTemplate {
        template_id: format!("template/{id}"),
        name: id.into(),
        entity_kind: kind,
        interaction: EntityInteraction::PassiveAttack,
        source_action: 1,
        life_max: 100,
        speed,
        ..Default::default()
    };
    let mut npc = crate::world::source_instance(
        template,
        &format!("spawn/{id}"),
        kind,
        "",
        0,
        EntityInteraction::PassiveAttack,
        1,
        0,
        0,
        false,
        x,
        y,
        Default::default(),
    );
    npc.id = id.into();
    npc.owner_name = owner.into();
    npc.hp = 100;
    npc
}

fn owner_at(x: u16, y: u16, speed: u8) -> FollowOwner {
    FollowOwner {
        x,
        y,
        direction: 6,
        dest: None,
        speed,
    }
}

/// One 40 ms movement frame, in the world frame's order.
fn frame(map: &mut MapInstance, owner: FollowOwner, terrain: &PassabilityMap) {
    let clock = map.motion_clock + Duration::from_millis(40);
    let ms = map.motion_time_ms + 40;
    map.advance_npc_routes(clock, ms, terrain, &HashSet::from([OWNER.to_string()]));
    map.follow_owners(&HashMap::from([(OWNER, owner)]), terrain);
}

fn pet(map: &MapInstance) -> &NpcInstance {
    map.find_npc(PET).expect("owned pet")
}

struct Walk {
    /// Largest pet-to-owner distance seen on any frame.
    gap: (u16, u16),
    /// Frames on which the pet stood while its owner ran.
    stood: usize,
}

/// Run the owner east from (1_000, 1_000) for `frames` frames at `speed`.
/// As in play, the server has the run's destination at once and the owner's
/// position only at each 64 px waypoint, here up to three frames late.
fn walk_east(map: &mut MapInstance, terrain: &PassabilityMap, speed: u8, frames: u16) -> Walk {
    let step = u16::from(speed) * 2;
    let mut reported = owner_at(1_000, 1_000, speed);
    reported.dest = Some((1_000 + frames * step, 1_000));
    let mut walk = Walk {
        gap: (0, 0),
        stood: 0,
    };
    let mut true_x = 1_000;
    for _ in 1..=frames {
        // `OnRun` stops at each waypoint, so the last step of a cell is short.
        let waypoint_x = 1_000 + (true_x - 1_000) / 64 * 64 + 64;
        true_x = (true_x + step).min(waypoint_x);
        let waypoint = (reported.x - 1_000) / 64;
        let late = [0, 3, 1, 2][usize::from(waypoint % 4)] * step;
        if true_x >= reported.x + 64 + late {
            reported.x += 64;
        }
        frame(map, reported, terrain);
        let pet = pet(map);
        walk.gap.0 = walk.gap.0.max(pet.x.abs_diff(true_x));
        walk.gap.1 = walk.gap.1.max(pet.y.abs_diff(1_000));
        walk.stood += usize::from(pet.state != EntityState::Run);
    }
    walk
}

fn settled_map(speed: u8) -> (MapInstance, PassabilityMap) {
    let terrain = open_terrain();
    let mut map = MapInstance::new(MAP.into());
    let slot = follow_slot(MAP, 1_000, 1_000, 6, false, &terrain).expect("open slot");
    map.npcs
        .push(actor(PET, EntityKind::Pet, OWNER, slot.0, slot.1, speed));
    frame(&mut map, owner_at(1_000, 1_000, 4), &terrain);
    (map, terrain)
}

#[test]
fn the_idle_pet_walks_beside_its_walking_owner_and_is_never_left_behind() {
    // Arrange: a settled pet slower than its owner.
    let (mut map, terrain) = settled_map(2);
    // Act: the owner walks 1_280 px east at speed 4.
    let walk = walk_east(&mut map, &terrain, 4, 160);
    // Assert: within a cell of the owner's true position on every frame, and
    // running all the way (no stop and start at the owner's waypoints).
    assert!(walk.gap.0 <= 64 && walk.gap.1 <= 32, "{:?}", walk.gap);
    assert_eq!(walk.stood, 0);
}

#[test]
fn the_pet_settles_in_its_slot_when_the_owner_stops_and_then_stays_still() {
    // Arrange
    let (mut map, terrain) = settled_map(4);
    walk_east(&mut map, &terrain, 4, 64);
    let stopped = owner_at(1_512, 1_000, 4);
    // Act: the owner stands; give the pet two seconds.
    for _ in 0..50 {
        frame(&mut map, stopped, &terrain);
    }
    let mut events = map.observe();
    for _ in 0..50 {
        frame(&mut map, stopped, &terrain);
    }
    // Assert: on the slot beside the owner, standing, and silent.
    let slot = follow_slot(MAP, 1_512, 1_000, 6, false, &terrain).unwrap();
    let pet = pet(&map);
    assert_eq!(
        (pet.x, pet.y, pet.state),
        (slot.0, slot.1, EntityState::Stand)
    );
    assert!(events.try_recv().is_err(), "a settled pet sends nothing");
}

#[test]
fn a_pet_already_beside_a_still_owner_does_not_move() {
    // Arrange: within the settle tolerance of the slot.
    let terrain = open_terrain();
    let mut map = MapInstance::new(MAP.into());
    let slot = follow_slot(MAP, 1_000, 1_000, 6, false, &terrain).unwrap();
    map.npcs.push(actor(
        PET,
        EntityKind::Pet,
        OWNER,
        slot.0 + FOLLOW_SETTLE_X,
        slot.1 - FOLLOW_SETTLE_Y,
        4,
    ));
    let mut events = map.observe();
    // Act
    for _ in 0..25 {
        frame(&mut map, owner_at(1_000, 1_000, 4), &terrain);
    }
    // Assert
    assert_eq!(pet(&map).state, EntityState::Stand);
    assert!(events.try_recv().is_err());
}

#[test]
fn a_mounted_owner_is_matched_at_its_speed() {
    // Arrange
    let (mut map, terrain) = settled_map(4);
    let mut plans = map.observe();
    // Act: a mounted owner at speed 7.
    let walk = walk_east(&mut map, &terrain, 7, 80);
    // Assert: the pet's runs carry the owner's speed and it keeps up.
    let mut speeds = Vec::new();
    while let Ok(message) = plans.try_recv() {
        if let S2cMsg::ActorMotionPlan { plan } = message {
            speeds.push(plan.speed);
        }
    }
    assert!(!speeds.is_empty());
    assert!(speeds.iter().all(|speed| *speed == 7), "{speeds:?}");
    assert!(walk.gap.0 <= 64, "{:?}", walk.gap);
    assert_eq!(walk.stood, 0);
}

#[test]
fn following_sends_at_most_one_plan_per_owner_waypoint() {
    // Arrange
    let (mut map, terrain) = settled_map(4);
    let mut events = map.observe();
    // Act: 160 frames at speed 4 is 20 owner waypoints of 64 px.
    walk_east(&mut map, &terrain, 4, 160);
    // Assert
    let mut plans = 0;
    while let Ok(message) = events.try_recv() {
        plans += usize::from(matches!(message, S2cMsg::ActorMotionPlan { .. }));
    }
    assert!((1..=20).contains(&plans), "{plans} plans");
}

#[test]
fn a_far_idle_pet_lands_beside_its_owner_after_a_teleport() {
    // Arrange
    let (mut map, terrain) = settled_map(4);
    // Act: the owner jumps 1_500 px within the map.
    frame(&mut map, owner_at(2_500, 1_000, 4), &terrain);
    // Assert: one frame later the pet stands on a slot beside the owner.
    let pet = pet(&map);
    assert!(pet.x.abs_diff(2_500) <= 96 && pet.y.abs_diff(1_000) <= 48);
    assert_eq!(pet.state, EntityState::Stand);
}

#[test]
fn a_pet_left_behind_by_a_turn_catches_up() {
    // Arrange: the pet starts four cells away from its running owner.
    let (mut map, terrain) = settled_map(4);
    let start = pet(&map).x;
    map.npcs[0].x = start - 256;
    // Act
    walk_east(&mut map, &terrain, 4, 160);
    // Assert: the gap closed while the owner kept running.
    assert!(pet(&map).x.abs_diff(1_000 + 160 * 8) <= 64);
}

#[test]
fn the_slot_is_never_behind_a_wall() {
    // Arrange: a wall along the row north of an east-facing owner.
    let mut cells = vec![0; 64 * 64];
    let wall_row = 1_000 / 32 - 1;
    cells[wall_row * 64..(wall_row + 1) * 64].fill(crate::passability::MAP_OBST);
    let mut terrain = PassabilityMap::new();
    terrain.insert_test_map(MAP, 64, 64, cells);
    let mut map = MapInstance::new(MAP.into());
    map.npcs
        .push(actor(PET, EntityKind::Pet, OWNER, 1_056, 1_008, 4));
    // Act
    walk_east(&mut map, &terrain, 4, 80);
    // Assert: it ran along on the owner's side.
    let pet = pet(&map);
    assert!(usize::from(pet.y) / 32 > wall_row, "{:?}", (pet.x, pet.y));
    assert!(pet.x.abs_diff(1_640) <= 128, "{:?}", (pet.x, pet.y));
}

#[test]
fn a_stunned_pet_comes_back_once_it_recovers() {
    // Arrange: stunned in the middle of a follow run.
    let (mut map, terrain) = settled_map(4);
    let away = owner_at(1_256, 1_000, 4);
    for _ in 0..5 {
        frame(&mut map, away, &terrain);
    }
    map.npcs[0].effects.timers[crate::effects::TIMER_FAINT] = 3;
    for _ in 0..25 {
        frame(&mut map, away, &terrain);
    }
    assert_eq!(pet(&map).state, EntityState::Stand);
    // Act
    map.npcs[0].effects.timers[crate::effects::TIMER_FAINT] = 0;
    for _ in 0..50 {
        frame(&mut map, away, &terrain);
    }
    // Assert
    let slot = follow_slot(MAP, 1_256, 1_000, 6, false, &terrain).unwrap();
    assert_eq!((pet(&map).x, pet(&map).y), slot);
}

#[test]
fn a_fighting_pet_attacks_and_then_returns_to_its_slot() {
    // Arrange: a monster attacking the owner, three cells from the pet.
    let (mut map, terrain) = settled_map(4);
    let mut monster = actor("monster", EntityKind::Enemy, "", 1_200, 1_000, 2);
    monster.owner_name.clear();
    monster.target_player = OWNER.into();
    map.npcs.push(monster);
    let players = HashMap::from([(
        OWNER.to_string(),
        crate::world::NpcPlayerSnapshot {
            name: OWNER.into(),
            map: MAP.into(),
            x: 1_000,
            y: 1_000,
            direction: 6,
            basic_attack_target: String::new(),
            life: 100,
            life_max: 100,
            dead: false,
            hidden: false,
        },
    )]);
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);
    let mut attacks: Vec<OwnedSummonAttack> = Vec::new();
    // Act: one-second passes with their 25 frames, until it attacks.
    for _ in 0..5 {
        attacks.extend(map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng));
        for _ in 0..25 {
            frame(&mut map, owner_at(1_000, 1_000, 4), &terrain);
        }
        if !attacks.is_empty() {
            break;
        }
    }
    assert_eq!(attacks.len(), 1, "the pet attacked the owner's attacker");
    assert_eq!(pet(&map).owned_target_id, "monster");
    // The monster dies; the next pass drops it and the pet walks back.
    let monster = map.npcs.iter_mut().find(|npc| npc.id == "monster").unwrap();
    monster.hp = 0;
    monster.state = EntityState::Dead;
    map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
    for _ in 0..50 {
        frame(&mut map, owner_at(1_000, 1_000, 4), &terrain);
    }
    // Assert
    let slot = follow_slot(MAP, 1_000, 1_000, 6, false, &terrain).unwrap();
    let pet = pet(&map);
    assert!(pet.owned_target_id.is_empty());
    assert_eq!(
        (pet.x, pet.y, pet.state),
        (slot.0, slot.1, EntityState::Stand)
    );
}

#[test]
fn a_shift_moved_pet_stays_parked_until_the_owner_moves() {
    // Arrange: the owner's Shift order sends it 4 cells away.
    let (mut world, player, _) = crate::world::companion_control::test_scene();
    world.online.insert(player.name.clone(), player.clone());
    let map = world.maps.get_mut("test").unwrap();
    map.npcs
        .retain(|npc| npc.id != "summon" && npc.owner_name != "other");
    for npc in &mut map.npcs {
        npc.owned_target_id.clear();
    }
    world
        .control_companions(
            &player,
            "test",
            crate::world::companion_control::Order::Move(416, 80),
        )
        .unwrap();
    let terrain = &world.data.passability;
    let owner = owner_at(player.x, player.y, 4);
    let map = world.maps.get_mut("test").unwrap();
    // Act
    for _ in 0..75 {
        let clock = map.motion_clock + Duration::from_millis(40);
        let ms = map.motion_time_ms + 40;
        map.advance_npc_routes(clock, ms, terrain, &HashSet::from([player.name.clone()]));
        map.follow_owners(&HashMap::from([(player.name.as_str(), owner)]), terrain);
    }
    // Assert: it went where it was told and stays there.
    let pet = map.find_npc("pet").unwrap();
    assert_eq!((pet.x, pet.y, pet.state), (416, 80, EntityState::Stand));
    // The owner moves one cell: the pet comes back beside it.
    let moved = owner_at(player.x + 64, player.y, 4);
    for _ in 0..75 {
        let clock = map.motion_clock + Duration::from_millis(40);
        let ms = map.motion_time_ms + 40;
        map.advance_npc_routes(clock, ms, terrain, &HashSet::from([player.name.clone()]));
        map.follow_owners(&HashMap::from([(player.name.as_str(), moved)]), terrain);
    }
    let pet = map.find_npc("pet").unwrap();
    assert!(pet.x.abs_diff(moved.x) <= 96 && pet.y.abs_diff(moved.y) <= 48);
}

#[test]
fn a_summon_lands_beside_its_owner_on_the_new_map() {
    // Arrange: the summon is close to where the owner lands, by coordinates,
    // but on the old map.
    let (mut world, _, _) = crate::world::companion_control::test_scene();
    world
        .data_mut()
        .passability
        .insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    let old = world.maps.get_mut("test").unwrap();
    old.npcs.retain(|npc| npc.id != "summon");
    old.npcs.push(actor(
        "summon",
        EntityKind::Summon,
        "traveller",
        1_300,
        1_200,
        4,
    ));
    // Act
    world.transition_owned_summon("traveller", MAP, 1_000, 1_000, 6);
    // Assert: on the side cell, settled for the follow pass.
    let slot = follow_slot(MAP, 1_000, 1_000, 6, false, &world.data.passability).unwrap();
    let summon = world.maps[MAP].find_npc("summon").unwrap();
    assert_eq!(
        (summon.x, summon.y, summon.state),
        (slot.0, slot.1, EntityState::Stand)
    );
}

#[test]
fn the_world_frame_sends_an_idle_pet_after_its_owner() {
    // Arrange
    let (mut world, mut player, _) = crate::world::companion_control::test_scene();
    let map = world.maps.get_mut("test").unwrap();
    map.npcs
        .retain(|npc| npc.id == "pet" || npc.owner_name.is_empty());
    map.npcs
        .iter_mut()
        .for_each(|npc| npc.owned_target_id.clear());
    player.speed = 5;
    world.online.insert(player.name.clone(), player.clone());
    // Act
    crate::world::tick_npc_movement_in(&mut world);
    // Assert: one frame starts a run at the owner's speed toward its side.
    let pet = world.maps["test"].find_npc("pet").unwrap();
    assert_eq!(pet.state, EntityState::Run);
    assert_eq!(pet.template.speed, 5);
}

#[test]
fn quiet_maps_without_players_do_no_follow_work() {
    // Arrange: the owner is on another map.
    let (mut world, mut player, _) = crate::world::companion_control::test_scene();
    player.map = "elsewhere".into();
    player.x = 800;
    world.online.insert(player.name.clone(), player);
    let before: Vec<_> = world.maps["test"]
        .npcs
        .iter()
        .map(|npc| (npc.x, npc.state))
        .collect();
    // Act
    crate::world::tick_npc_movement_in(&mut world);
    // Assert
    let after: Vec<_> = world.maps["test"]
        .npcs
        .iter()
        .map(|npc| (npc.x, npc.state))
        .collect();
    assert_eq!(before, after);
    assert!(world.maps["test"].owned_follow.is_empty());
}

#[test]
fn a_fight_that_replaces_an_order_ends_the_wait_for_its_route() {
    // Arrange: told to go somewhere; no worker has answered yet.
    let (mut map, terrain) = settled_map(4);
    map.order_waits_for_route(PET);
    frame(&mut map, owner_at(1_000, 1_000, 4), &terrain);
    assert!(map.owned_follow[PET].parked);

    // Act: it sets out for a monster instead, and the owner stands still.
    let chase = RouteWish::start(pet(&map), (1_300, 1_000)).unwrap();
    map.want_routes(vec![chase], &terrain);
    for _ in 0..100 {
        frame(&mut map, owner_at(1_000, 1_000, 4), &terrain);
    }

    // Assert: well before the order's 10 s are over it is back.
    let slot = follow_slot(MAP, 1_000, 1_000, 6, false, &terrain).unwrap();
    assert_eq!((pet(&map).x, pet(&map).y), slot);
}
