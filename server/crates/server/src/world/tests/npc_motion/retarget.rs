use super::*;

fn request(map: &mut MapInstance, terrain: &PassabilityMap, target: (u16, u16)) {
    let id = map.npcs[0].id.clone();
    let motion = map.npc_routes.get_mut(&id);
    if let Some(route) = chase_npc_to_position(
        &mut map.npcs[0],
        "测试地图",
        target.0,
        target.1,
        terrain,
        0,
        0,
        motion,
    ) {
        map.install_npc_route(id, route);
    }
}

#[test]
fn actual_ai_target_updates_do_not_replace_an_inflight_segment() {
    for kind in [EntityKind::Pet, EntityKind::Summon, EntityKind::Enemy] {
        // Arrange
        let (mut map, terrain) = scene();
        map.npcs[0].entity_kind = kind;
        if kind == EntityKind::Enemy {
            let npc = &mut map.npcs[0];
            npc.owner_name.clear();
            npc.target_player = "主人".into();
            npc.active_ai = true;
            npc.target_kind = NpcTargetKind::Player;
            npc.ai_timer = 1;
            npc.template_mut().attack_interval_secs = 2;
            npc.template_mut().magic_count = 0;
        }
        let epoch = map.motion_clock;
        start(&mut map, &terrain, (864, 80));
        advance(&mut map, &terrain, epoch, 40);
        let before = map.npc_motion_plan(&map.npcs[0].id).unwrap();
        let pose = (map.npcs[0].x, map.npcs[0].y, map.npcs[0].direction);
        let owner = owner(700, 160);
        let players = HashMap::from([(owner.name.clone(), owner)]);
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        let mut events = map.subscribe();
        // Act
        if kind == EntityKind::Enemy {
            assert!(map
                .process_active_npcs(&players, &terrain, &mut rng)
                .is_empty());
        } else {
            assert!(map
                .process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng)
                .is_empty());
        }
        // Assert
        assert_eq!(
            xlqy3_shared::encode::encode_s2c(&map.npc_motion_plan(&map.npcs[0].id).unwrap()),
            xlqy3_shared::encode::encode_s2c(&before),
            "destination update must preserve the current plan until its waypoint: {kind:?}"
        );
        assert_eq!((map.npcs[0].x, map.npcs[0].y, map.npcs[0].direction), pose);
        assert!(events.try_recv().is_err(), "no premature stop or turn");
    }
}

#[test]
fn waypoint_replan_publishes_correlated_stop_run_and_new_plan_without_resetting_clock() {
    // Arrange
    let (mut map, terrain) = scene();
    let epoch = map.motion_clock;
    start(&mut map, &terrain, (416, 80));
    let old_id = map.next_npc_motion_id;
    advance(&mut map, &terrain, epoch, 40);
    request(&mut map, &terrain, (224, 176));
    advance(&mut map, &terrain, epoch, 640);
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (224, 80));
    let mut events = map.subscribe();
    // Act
    advance(&mut map, &terrain, epoch, 680);
    // Assert
    assert!(matches!(events.try_recv(), Ok(S2cMsg::ActorMotionStopped {
        movement_id, position, direction: 6, server_time_ms: 10_680,
        reason: MotionStopReason::Replanned, ..
    }) if movement_id == old_id && position.x == 224 && position.y == 80));
    assert!(matches!(events.try_recv(), Ok(S2cMsg::NpcChanged { npc })
        if (npc.x, npc.y, npc.direction, npc.state) == (224, 82, 0, EntityState::Run)));
    let S2cMsg::ActorMotionPlan { plan } = events.try_recv().unwrap() else {
        panic!("a Run projection must be followed by its new plan");
    };
    assert!(plan.movement_id > old_id);
    assert_eq!(plan.server_started_at_ms, 10_640);
    assert_eq!((plan.from.x, plan.from.y, plan.direction), (224, 80, 0));
    assert_eq!(plan.waypoints.last().map(|p| (p.x, p.y)), Some((224, 176)));
    assert!(events.try_recv().is_err());
    advance(&mut map, &terrain, epoch, 719);
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (224, 82));
    advance(&mut map, &terrain, epoch, 720);
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (224, 84));
    let Some(S2cMsg::ActorMotionPlan { plan: replay }) = map.npc_motion_plan(&map.npcs[0].id)
    else {
        panic!("late observer must receive the new route");
    };
    assert_eq!(
        replay, plan,
        "late introduction must not reset the route origin or clock"
    );
}

#[test]
fn terminal_or_failed_retarget_emits_only_old_stop_and_standing_projection() {
    for (initial, target, reason) in [
        ((224, 80), (352, 176), MotionStopReason::Arrived),
        ((416, 80), (65535, 65535), MotionStopReason::Blocked),
    ] {
        // Arrange
        let (mut map, terrain) = scene();
        let epoch = map.motion_clock;
        start(&mut map, &terrain, initial);
        let old_id = map.next_npc_motion_id;
        request(&mut map, &terrain, target);
        advance(&mut map, &terrain, epoch, 640);
        let mut events = map.subscribe();
        // Act
        advance(&mut map, &terrain, epoch, 680);
        // Assert
        assert!(matches!(events.try_recv(), Ok(S2cMsg::ActorMotionStopped {
            movement_id, position, reason: actual_reason, ..
        }) if movement_id == old_id && actual_reason == reason && (position.x,position.y)==(224,80)));
        assert!(matches!(events.try_recv(), Ok(S2cMsg::NpcChanged { npc })
            if (npc.x,npc.y,npc.state)==(224,80,EntityState::Stand)));
        assert!(events.try_recv().is_err());
        assert!(map.npc_routes.is_empty());
        assert_eq!(map.next_npc_motion_id, old_id);
    }
}

#[test]
fn owned_combat_target_update_also_defers_instead_of_turning_mid_segment() {
    for kind in [EntityKind::Pet, EntityKind::Summon] {
        // Arrange
        let (mut map, terrain) = scene();
        let epoch = map.motion_clock;
        map.npcs[0].entity_kind = kind;
        let mut target = instance("追击目标", "npc-spawn/motion/target");
        target.x = 352;
        target.y = 144;
        target.source_action = 1;
        let mut owner = owner(160, 80);
        owner.basic_attack_target = target.id.clone();
        map.npcs[0].owned_target_id = target.id.clone();
        map.npcs.push(target);
        start(&mut map, &terrain, (416, 80));
        advance(&mut map, &terrain, epoch, 40);
        let old_id = map.next_npc_motion_id;
        let pose = (map.npcs[0].x, map.npcs[0].y, map.npcs[0].direction);
        let players = HashMap::from([(owner.name.clone(), owner)]);
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        // Act
        let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
        // Assert
        assert!(attacks.is_empty());
        assert_eq!(map.next_npc_motion_id, old_id);
        assert_eq!((map.npcs[0].x, map.npcs[0].y, map.npcs[0].direction), pose);
        assert!(map.npc_motion_plan(&map.npcs[0].id).is_some());
    }
}
