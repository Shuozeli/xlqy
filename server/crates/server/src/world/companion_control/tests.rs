use super::Order;
use crate::{passability::PassabilityMap, world::World};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use xlqy3_shared::models::{
    EntityInteraction, EntityKind, EntityState, MotionPlanSource, NpcTemplate, PlayerState, S2cMsg,
};

pub(crate) fn scene() -> (World, PlayerState, String) {
    let player = PlayerState {
        name: "owner".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "test".into(),
            x: 160,
            y: 80,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut terrain = PassabilityMap::new();
    terrain.insert_test_map("test", 64, 64, vec![0; 4096]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        terrain,
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().npc_templates.insert(
        "enemy".into(),
        NpcTemplate {
            template_id: "enemy".into(),
            name: "enemy".into(),
            entity_kind: EntityKind::Enemy,
            interaction: EntityInteraction::PassiveAttack,
            source_action: 1,
            life_max: 100,
            speed: 2,
            ..Default::default()
        }
        .into(),
    );
    world.spawn_map("test", &[("enemy".into(), 1, 352, 80)]);
    let map = world.maps.get_mut("test").unwrap();
    let target = map.npcs[0].id.clone();
    for (id, kind, owner, life, state) in [
        ("pet", EntityKind::Pet, "owner", 100, EntityState::Stand),
        (
            "summon",
            EntityKind::Summon,
            "owner",
            100,
            EntityState::Stand,
        ),
        (
            "other-pet",
            EntityKind::Pet,
            "other",
            100,
            EntityState::Stand,
        ),
        ("dead-pet", EntityKind::Pet, "owner", 0, EntityState::Stand),
        (
            "dying-pet",
            EntityKind::Pet,
            "owner",
            100,
            EntityState::Dead,
        ),
    ] {
        let mut npc = map.npcs[0].clone();
        npc.id = id.into();
        npc.entity_kind = kind;
        npc.owner_name = owner.into();
        npc.hp = life;
        npc.state = state;
        npc.x = 160;
        npc.y = 80;
        npc.owned_target_id = "old-target".into();
        map.npcs.push(npc);
    }
    (world, player, target)
}

#[test]
fn shift_attack_selects_both_living_owned_slots_without_movement_or_damage() {
    // Arrange
    let (mut world, player, target) = scene();
    let before = world.maps["test"].npcs.clone();
    // Act
    let changed = world.control_companions(&player, "test", Order::Attack(&target));
    // Assert
    assert_eq!(changed, Ok(2));
    for (before, after) in before.iter().zip(&world.maps["test"].npcs) {
        assert_eq!(
            (before.hp, before.x, before.y, before.state),
            (after.hp, after.x, after.y, after.state)
        );
        assert_eq!(
            after.owned_target_id,
            if ["pet", "summon"].contains(&after.id.as_str()) {
                target.clone()
            } else {
                before.owned_target_id.clone()
            }
        );
    }
    assert_eq!(
        (player.location.x, player.location.y, player.pools.life),
        (160, 80, 100)
    );
}

#[test]
fn ground_command_publishes_manual_routes_without_teleporting_any_actor() {
    // Arrange
    let (mut world, player, _) = scene();
    let mut events = world.maps["test"].observe();
    // Act
    let changed = world.control_companions(&player, "test", Order::Move(224, 80));
    // Assert
    assert_eq!(changed, Ok(2));
    for id in ["pet", "summon"] {
        let npc = world.maps["test"].find_npc(id).unwrap();
        assert_eq!((npc.x, npc.y, npc.state), (160, 80, EntityState::Run));
        assert!(npc.owned_target_id.is_empty());
        assert!(matches!(events.try_recv(), Ok(S2cMsg::NpcChanged { npc }) if npc.id == id));
        assert!(
            matches!(events.try_recv(), Ok(S2cMsg::ActorMotionPlan { plan })
            if plan.actor_id == id && plan.source == MotionPlanSource::Manual
            && plan.from.x == 160 && plan.waypoints.last().is_some_and(|p| (p.x,p.y)==(224,80)))
        );
    }
    assert!(events.try_recv().is_err());
    assert_eq!(
        world.maps["test"].find_npc("other-pet").unwrap().state,
        EntityState::Stand
    );
}

#[test]
fn commanded_route_moves_on_real_source_clock_and_finishes() {
    // Arrange
    let (mut world, player, _) = scene();
    world
        .control_companions(&player, "test", Order::Move(224, 80))
        .unwrap();
    let map = world.maps.get_mut("test").unwrap();
    let epoch = map.motion_clock;
    // Act
    map.advance_npc_routes(
        epoch + Duration::from_millis(680),
        680,
        &world.data.passability,
        &HashSet::from([player.name.clone()]),
    );
    // Assert
    for id in ["pet", "summon"] {
        let npc = map.find_npc(id).unwrap();
        assert_eq!((npc.x, npc.y, npc.state), (224, 80, EntityState::Stand));
        assert!(map.npc_motion_plan(id).is_none());
    }
    assert_eq!((player.location.x, player.location.y), (160, 80));
}

#[test]
fn invalid_owner_map_or_target_preserves_the_current_companions() {
    for case in 0..7 {
        // Arrange
        let (mut world, mut player, target) = scene();
        let mut map = "test";
        let mut target_id = target.as_str();
        match case {
            0 => player.actor.dead = true,
            1 => player.pools.life = 0,
            2 => map = "stale-map",
            3 => target_id = "unknown",
            4 => world.maps.get_mut("test").unwrap().npcs[0].hp = 0,
            5 => world.maps.get_mut("test").unwrap().npcs[0].interaction = EntityInteraction::Dig,
            _ => target_id = "pet",
        }
        // Act
        let result = world.control_companions(&player, map, Order::Attack(target_id));
        // Assert
        assert!(result.is_err());
        assert_eq!(
            world.maps["test"].find_npc("pet").unwrap().owned_target_id,
            "old-target"
        );
    }
}

#[test]
fn other_player_selection_is_allowed_but_never_injects_pvp_damage() {
    // Arrange
    let (mut world, player, _) = scene();
    let mut other = player.clone();
    other.name = "other".into();
    world.online.insert("other".into(), other);
    let target = crate::world::player_entity_id("other");
    // Act
    let result = world.control_companions(&player, "test", Order::Attack(&target));
    // Assert: existing AI/IsCanPk-equivalent remains the damage gate.
    assert_eq!(result, Ok(2));
    assert_eq!(world.online["other"].pools.life, 100);
    assert_eq!(
        world.maps["test"].find_npc("pet").unwrap().owned_target_id,
        target
    );
}

#[test]
fn invalid_grid_center_is_rejected_without_clearing_target() {
    // Arrange
    let (mut world, player, _) = scene();
    // Act
    let result = world.control_companions(&player, "test", Order::Move(200, 100));
    // Assert
    assert!(result.is_err());
    assert_eq!(
        world.maps["test"].find_npc("pet").unwrap().owned_target_id,
        "old-target"
    );
}
