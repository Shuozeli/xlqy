use super::*;

fn placed(motion: (SkillVisualPoint, SkillVisualMotion), now_ms: u64) -> SkillVisualPlacement {
    placed_with(motion, now_ms, no_actor)
}

fn placed_with(
    (origin, motion): (SkillVisualPoint, SkillVisualMotion),
    now_ms: u64,
    actor: impl Fn(&str) -> Option<SkillVisualPoint>,
) -> SkillVisualPlacement {
    let mut instance = SkillVfxMachine::default();
    instance.apply(&event(SkillPresentationKind::ActorEffect), &projectile(), 0);
    let mut visual = instance.active()[0].clone();
    visual.origin = origin;
    visual.motion = motion;
    visual.placement_at(now_ms, actor)
}

fn at(x: i32, y: i32, lift: i32) -> SkillVisualPlacement {
    SkillVisualPlacement { x, y, lift }
}

#[test]
fn fixed_region_send_is_drawn_at_the_destination_without_ground_offset() {
    // Arrange: KmMagic::OnFixed draws m_DestX/m_DestY (KmMagic.cpp:301-302).
    let declaration = source_move(16, true);

    // Act
    let actual = placed(
        source_send_motion(&declaration, &event(SkillPresentationKind::Released)),
        0,
    );

    // Assert
    assert_eq!(actual, at(300, 200, 0));
}

#[test]
fn locked_send_follows_the_victim_plus_ground_offset() {
    // Arrange: OnLock draws m_Victim->m_Y + m_Pos (KmMagic.cpp:439-440).
    let declaration = source_move(12, true);
    let motion = source_send_motion(&declaration, &event(SkillPresentationKind::Released));

    // Act
    let live = placed_with(motion.clone(), 0, |id| {
        (id == "enemy/one").then_some(point(310, 190))
    });
    let fallback = placed(motion, 0);

    // Assert
    assert_eq!(live, at(310, 206, 0));
    assert_eq!(fallback, at(300, 216, 0));
}

#[test]
fn locked_send_without_a_victim_stays_on_the_destination() {
    // Arrange
    let declaration = source_move(12, true);
    let mut released = event(SkillPresentationKind::Released);
    released.target_id.clear();

    // Act
    let actual = placed(source_send_motion(&declaration, &released), 0);

    // Assert
    assert_eq!(actual, at(300, 200, 0));
}

#[test]
fn firewall_send_is_drawn_at_the_destination_plus_ground_offset() {
    // Arrange: OnLineWall (KmMagic.cpp:478-479).
    let declaration = source_move(27, true);

    // Act
    let actual = placed(
        source_send_motion(&declaration, &event(SkillPresentationKind::Released)),
        0,
    );

    // Assert
    assert_eq!(actual, at(300, 216, 0));
}

#[test]
fn owner_send_uses_the_selected_victim_else_the_caster() {
    // Arrange: OnFixedAttack (KmMagic.cpp:164-175); MOVE_REGION_OWNER passes
    // no victim (KmMagicList.cpp:106).
    let released = event(SkillPresentationKind::Released);
    let mut unselected = released.clone();
    unselected.target_id.clear();
    let lookup = |id: &str| match id {
        "enemy/one" => Some(point(320, 180)),
        "player/one" => Some(point(110, 210)),
        _ => None,
    };

    // Act
    let victim = placed_with(
        source_send_motion(&source_move(0, false), &released),
        0,
        lookup,
    );
    let caster = placed_with(
        source_send_motion(&source_move(0, false), &unselected),
        0,
        lookup,
    );
    let region = placed_with(
        source_send_motion(&source_move(17, true), &released),
        0,
        lookup,
    );

    // Assert
    assert_eq!(victim, at(320, 196, 0));
    assert_eq!(caster, at(110, 226, 0));
    assert_eq!(region, at(110, 226, 0));
}

#[test]
fn projectile_send_and_flight_start_ahead_of_the_caster() {
    // Arrange: OnMove SEND CheckObst(2, 4) ends at Org + (4 * speed - 1);
    // ChangeState(MAGIC_MOVE) draws the fly image there, and each later
    // activation CheckObst(a, a + 1) advances one speed.
    let declaration = projectile();
    let released = event(SkillPresentationKind::Released);

    // Act
    let send = placed(source_send_motion(&declaration, &released), 1_000);
    let first = placed(source_move_motion(&declaration, &released).unwrap(), 0);
    let second = placed(source_move_motion(&declaration, &released).unwrap(), 40);

    // Assert
    assert_eq!(send, at(179, 200, 0));
    assert_eq!(first, at(179, 200, 0));
    assert_eq!(second, at(199, 200, 0));
}

#[test]
fn circle_flights_halve_the_vertical_step() {
    // Arrange: OnFlyCircle ray 0 is (iCos[0], iSin[0]) = (0, -1024) and
    // m_Circle halves Dt on the Y axis (KmMagic.cpp:622-625).
    let mut declaration = projectile();
    declaration.move_code = 4;

    // Act
    let send = placed(
        source_send_motion(&declaration, &event(SkillPresentationKind::Released)),
        0,
    );

    // Assert: (79 / 2) * -1024 / 1024.
    assert_eq!(send, at(100, 161, 0));
}

#[test]
fn eight_direction_single_flight_follows_the_owner_facing_with_circle_halving() {
    // Arrange: OnFlySingleLine FlyDir[0] = 16 -> (iCos[16], iSin[16]) = (0, 1024).
    let mut declaration = projectile();
    declaration.move_code = 1;
    declaration.source_directions = 8;

    // Act
    let flight = placed(
        source_move_motion(&declaration, &event(SkillPresentationKind::Released)).unwrap(),
        0,
    );

    // Assert: (79 / 2) * 1024 / 1024.
    assert_eq!(flight, at(100, 239, 0));
}

#[test]
fn eight_direction_single_flight_retires_on_its_first_animation_wrap() {
    // Arrange: KmMagic.cpp:344-353 deletes an eight-direction MOVE object
    // when NextFrame() wraps to frame 0; a 4-frame fly clip wraps at
    // activation 4 + 3, before the 15-activation cap.
    let mut declaration = projectile();
    declaration.move_code = 1;
    declaration.source_directions = 8;

    // Act
    let last = placed(
        source_move_motion(&declaration, &event(SkillPresentationKind::Released)).unwrap(),
        10_000,
    );

    // Assert: 3 steps past the entry, (79 + 3 * 20) / 2 south.
    assert_eq!(last, at(100, 269, 0));
}

#[test]
fn eight_direction_single_flight_with_a_long_clip_keeps_the_15_activation_cap() {
    // Arrange: a 16-frame clip wraps after activation 19, past the cap.
    let mut declaration = projectile();
    declaration.move_code = 1;
    declaration.source_directions = 8;
    declaration.fly = clip(16);

    // Act
    let last = placed(
        source_move_motion(&declaration, &event(SkillPresentationKind::Released)).unwrap(),
        10_000,
    );

    // Assert: 11 steps past the entry, (79 + 11 * 20) / 2 south.
    assert_eq!(last, at(100, 349, 0));
}

#[test]
fn parallel_line_flights_spread_their_origins_across_the_ray() {
    // Arrange: OnFlyParallelLine (KmMagicList.cpp:246-247) starts object
    // i = phase - 3 at (X + i * 32 * CosY / 1024, Y - i * 16 * CosX / 1024);
    // this ray points due east, so the seven lines stack 16 px apart in Y.
    let declaration = source_move(2, true);
    let phase = |geometry_phase| SkillPresentation {
        geometry_phase,
        ..event(SkillPresentationKind::Released)
    };

    // Act
    let [first, centre, last] = [0, 3, 6].map(|geometry_phase| {
        placed(
            source_move_motion(&declaration, &phase(geometry_phase)).unwrap(),
            0,
        )
    });

    // Assert
    assert_eq!(centre, at(179, 200, 0));
    assert_eq!(first, at(179, 248, 0));
    assert_eq!(last, at(179, 152, 0));
}

#[test]
fn flight_stops_advancing_at_the_source_distance_limit() {
    // Arrange: 距离 200 / 速度 20 deletes after m_Action 10.
    let mut declaration = projectile();
    declaration.max_distance = 200;

    // Act
    let last = placed(
        source_move_motion(&declaration, &event(SkillPresentationKind::Released)).unwrap(),
        10_000,
    );

    // Assert
    assert_eq!(last, at(299, 200, 0));
}

#[test]
fn falls_start_350_above_the_offset_landing_and_slope_falls_shift_x() {
    // Arrange: OnVerticalFall/OnSlopFall (KmMagic.cpp:382-417).
    let released = event(SkillPresentationKind::Released);

    // Act: on the SEND->MOVE transition tick (elapsed=0), m_Z is still 350;
    // the first FallDown() step occurs 1 tick (40 ms) later.
    let vertical_send = placed(source_send_motion(&source_move(20, true), &released), 0);
    let vertical_entry = placed(
        source_move_motion(&source_move(20, true), &released).unwrap(),
        0,
    );
    let vertical_first = placed(
        source_move_motion(&source_move(20, true), &released).unwrap(),
        40,
    );
    let slope_first = placed(
        source_move_motion(&source_move(21, true), &released).unwrap(),
        40,
    );

    // Assert
    assert_eq!(vertical_send, at(300, 216, 350));
    assert_eq!(vertical_entry, at(300, 216, 350));
    assert_eq!(vertical_first, at(300, 216, 330));
    assert_eq!(slope_first, at(630, 216, 330));
}

#[test]
fn fall_blow_keeps_the_overshot_height() {
    // Arrange
    let speeds = [20, 7, 350];

    // Act
    let heights = speeds.map(source_fall_blow_height);

    // Assert: 350 - 18 * 20, 350 - 50 * 7, 350 - 350.
    assert_eq!(heights, [-10, 0, 0]);
}

#[test]
fn eight_direction_owner_and_sector_blows_use_the_source_offsets() {
    // Arrange: KmMagic.cpp:231-232 and 274-275.
    let mut owner = source_move(0, false);
    owner.source_directions = 8;
    let mut sector = source_move(29, false);
    sector.source_directions = 8;
    let mut facing_west = event(SkillPresentationKind::Released);
    facing_west.direction = 2;

    // Act
    let owner_south = placed(
        source_release_blow_motion(&owner, &event(SkillPresentationKind::Released)),
        0,
    );
    let owner_west = placed(source_release_blow_motion(&owner, &facing_west), 0);
    let sector_east = placed(
        source_release_blow_motion(&sector, &event(SkillPresentationKind::Released)),
        0,
    );

    // Assert
    assert_eq!(owner_south, at(100, 216, 0));
    assert_eq!(owner_west, at(90, 200, 0));
    assert_eq!(sector_east, at(132, 200, 0));
}

#[test]
fn retired_fall_explosion_keeps_the_negative_height() {
    // Arrange
    let declaration = source_move(21, true);

    // Act
    let actual = placed(
        source_retire_blow_motion(&declaration, &event(SkillPresentationKind::Retired)),
        0,
    );

    // Assert
    assert_eq!(actual, at(290, 205, -10));
}

#[test]
fn trace_flight_tracks_moving_target_and_updates_16_dir_vector() {
    // Arrange: move_code 10 (MOVE_FLY_SINGLE_TRACE) initially aimed east (+X),
    // then the target moves south (+Y) of the cast origin (100, 200).
    let declaration = projectile();
    let released = event(SkillPresentationKind::Released);
    let mut machine = SkillVfxMachine::default();
    machine.apply(&released, &declaration, 0);
    let fly = machine
        .active()
        .iter()
        .find(|visual| visual.stage == SkillVisualStage::Fly)
        .expect("trace fly stage");

    let south_target = |id: &str| (id == "enemy/one").then_some(point(100, 400));
    let moved = fly.placement_at(fly.started_at_ms + 40, south_target);
    let direction = fly.direction_vector_at(south_target);

    // Assert: ray re-aims straight south (0, 1024) from origin (100, 200).
    assert_eq!(direction, (0, 1024));
    assert_eq!(moved, at(100, 299, 0));
}

#[test]
fn trace_flight_falls_back_to_initial_ray_when_target_is_missing() {
    let declaration = projectile();
    let released = event(SkillPresentationKind::Released);
    let mut machine = SkillVfxMachine::default();
    machine.apply(&released, &declaration, 0);
    let fly = machine
        .active()
        .iter()
        .find(|visual| visual.stage == SkillVisualStage::Fly)
        .expect("trace fly stage");

    assert_eq!(fly.direction_vector_at(no_actor), (1024, 0));
    assert_eq!(fly.placement_at(fly.started_at_ms + 40, no_actor), at(199, 200, 0));
}
