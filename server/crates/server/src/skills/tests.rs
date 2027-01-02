use super::*;

fn make_attack_skill() -> SkillTemplate {
    SkillTemplate {
        id: "test/001".into(),
        name: "烈火术".into(),
        description: "".into(),
        profession: "释家".into(),
        school: "密宗".into(),
        func: "3".into(),
        func_name: "ATTACK".into(),
        kind: 1,
        target: "ENEMY".into(),
        target_code: "1".into(),
        wu_xing: "FIRE".into(),
        req_profession: "".into(),
        max_level: 3,
        damage_cap: 1,
        damage_hits: 1,
        attack_range: 100,
        move_code: 10,
        move_type: "SINGLE_TRACE".into(),
        direction: 1,
        position: 0,
        follow: 0,
        cast_action: 0,
        appendable: 0,
        unlock: SkillUnlock {
            req_level: 1,
            ..Default::default()
        },
        runtime_base: SkillLevel::default(),
        levels: vec![
            SkillLevel {
                req_level: 1,
                fight_point_cost: 0,
                req_numen: 0,
                req_skill: String::new(),
                req_skill_level: 0,
                req_item: String::new(),
                percent: 0,
                wu_xing_code: 0,
                summon: 0,
                appendable: 0,
                costs: SkillCosts {
                    mana: 10,
                    ..Default::default()
                },
                attack: Some(SkillAttack {
                    phys: 0,
                    magic: -50,
                    fire: 20,
                    ..Default::default()
                }),
                defend: None,
                stat_bonus: SkillStatBonus::default(),
                timing: SkillTiming {
                    cooldown: 25,
                    ..Default::default()
                },
                effects: HashMap::new(),
            },
            SkillLevel {
                req_level: 10,
                fight_point_cost: 0,
                req_numen: 0,
                req_skill: String::new(),
                req_skill_level: 0,
                req_item: String::new(),
                percent: 0,
                wu_xing_code: 0,
                summon: 0,
                appendable: 0,
                costs: SkillCosts {
                    mana: 20,
                    ..Default::default()
                },
                attack: Some(SkillAttack {
                    phys: 0,
                    magic: -100,
                    fire: 40,
                    ..Default::default()
                }),
                defend: None,
                stat_bonus: SkillStatBonus::default(),
                timing: SkillTiming {
                    cooldown: 20,
                    ..Default::default()
                },
                effects: HashMap::new(),
            },
            SkillLevel {
                req_level: 20,
                fight_point_cost: 0,
                req_numen: 0,
                req_skill: String::new(),
                req_skill_level: 0,
                req_item: String::new(),
                percent: 0,
                wu_xing_code: 0,
                summon: 0,
                appendable: 0,
                costs: SkillCosts {
                    mana: 30,
                    ..Default::default()
                },
                attack: Some(SkillAttack {
                    phys: 0,
                    magic: -150,
                    fire: 60,
                    ..Default::default()
                }),
                defend: None,
                stat_bonus: SkillStatBonus::default(),
                timing: SkillTiming {
                    cooldown: 15,
                    ..Default::default()
                },
                effects: HashMap::new(),
            },
        ],
        anim_timing: SkillAnimationTiming::default(),
        semantic: SkillSemantic::default(),
    }
}

fn make_player() -> PlayerState {
    let mut p = PlayerState::default();
    p.profession = xlqy3_shared::models::Profession::Buddhist;
    p.level = 5;
    p.fight_pts = 10;
    p.mana = 100;
    p.mana_max = 100;
    p.phys_atk = 20;
    p.accuracy = 10;
    p
}

fn catalogue_with(template: &SkillTemplate) -> SkillCatalogue {
    let mut catalogue = SkillCatalogue::default();
    catalogue
        .by_id
        .insert(template.id.clone(), template.clone());
    catalogue
}

fn learn_first_level(player: &mut PlayerState, template: &SkillTemplate) {
    learn_skill(player, template).expect("learn level-zero skill");
    upgrade_skill(player, &catalogue_with(template), template).expect("buy first skill level");
}

#[test]
fn a_target_clear_of_the_step_is_ruled_out_only_when_no_unit_reaches_it() {
    // Arrange: every ray of 移动 4, a few steps and a grid of targets
    let (actor_x, actor_y, speed, range) = (500_u16, 400_u16, 16, 40);
    let mut hits = 0;
    for ray in 0..32_u16 {
        for step in [2_u16, 5, 20] {
            let vector =
                source_projectile_step_vector(4, ray, actor_x, actor_y, 600, 400).unwrap();
            for (dx, dy) in (0..900)
                .step_by(37)
                .flat_map(|x| (0..800).step_by(29).map(move |y| (x, y)))
            {
                // Act
                let hit = source_projectile_step_hit_point(
                    4,
                    ray,
                    step,
                    step + 2,
                    actor_x,
                    actor_y,
                    600,
                    400,
                    speed,
                    range,
                    dx,
                    dy,
                );

                // Assert
                let every_unit =
                    (i32::from(step) * speed..i32::from(step + 2) * speed).any(|unit| {
                        let (x, y) = source_projectile_position(vector, unit);
                        source_area_rect_contains(x, y, dx, dy, range)
                    });
                assert_eq!(
                    hit.is_some(),
                    every_unit,
                    "ray {ray} step {step} at {dx},{dy}"
                );
                hits += usize::from(hit.is_some());
            }
        }
    }
    assert!(hits > 100, "{hits}");
}

#[test]
fn learn_adds_skill() {
    let mut p = make_player();
    let t = make_attack_skill();
    assert!(learn_skill(&mut p, &t).is_ok());
    assert_eq!(p.skills.len(), 1);
    assert_eq!(p.skills[0].skill_id, "test/001");
    assert_eq!(p.skills[0].name, "烈火术");
    assert_eq!(p.skills[0].level, 0);
    assert_eq!(p.fight_pts, 10);
}

#[test]
fn learn_duplicate_fails() {
    let mut p = make_player();
    let t = make_attack_skill();
    learn_skill(&mut p, &t).unwrap();
    assert!(learn_skill(&mut p, &t).is_err());
}

#[test]
fn passive_skill_dropped_on_the_quick_bar_uses_the_quick_bar_reason() {
    // Arrange
    let mut player = make_player();
    let mut passive = make_attack_skill();
    passive.func = "0".into();
    let catalogue = catalogue_with(&passive);
    learn_skill(&mut player, &passive).expect("learn passive skill");
    player.skills[0].level = 1;

    // Act
    let outcome = assign_quick_skill(&mut player, &catalogue, &passive.id, 0);

    // Assert: GameClient Status.cpp:474-477.
    assert_eq!(outcome, Err("Passive skill cannot enter quick bar".into()));
    assert!(player.quick_skill_ids[0].is_empty());
}

#[test]
fn quick_skill_assignment_reproduces_move_replace_and_pick_semantics() {
    let mut player = make_player();
    let first = make_attack_skill();
    let mut second = make_attack_skill();
    second.id = "test/002".into();
    second.name = "寒冰术".into();
    let mut catalogue = catalogue_with(&first);
    catalogue.by_id.insert(second.id.clone(), second.clone());
    learn_skill(&mut player, &first).expect("learn first active skill");
    learn_skill(&mut player, &second).expect("learn second active skill");
    player.skills[0].level = 1;
    player.skills[1].level = 1;

    assert_eq!(
        assign_quick_skill(&mut player, &catalogue, &first.id, 0),
        Ok(None),
    );
    assert_eq!(player.quick_skill_ids[0], first.id);
    assert_eq!(
        assign_quick_skill(&mut player, &catalogue, &first.id, 4),
        Ok(None),
    );
    assert!(player.quick_skill_ids[0].is_empty());
    assert_eq!(player.quick_skill_ids[4], first.id);

    assign_quick_skill(&mut player, &catalogue, &second.id, 7)
        .expect("assign second active skill");
    assert_eq!(
        assign_quick_skill(&mut player, &catalogue, &first.id, 7),
        Ok(Some(second.id.clone())),
    );
    assert!(player.quick_skill_ids[4].is_empty());
    assert_eq!(player.quick_skill_ids[7], first.id);

    assert!(clear_quick_skill(&mut player, &first.id).unwrap());
    assert!(player.quick_skill_ids.iter().all(String::is_empty));
    assert!(!clear_quick_skill(&mut player, &first.id).unwrap());
    assert!(clear_quick_skill(&mut player, "").is_err());
}

#[test]
fn quick_skill_validation_rejects_invalid_cells_without_repairing_saves() {
    let mut player = make_player();
    let active = make_attack_skill();
    let mut passive = make_attack_skill();
    passive.id = "test/passive".into();
    passive.name = "被动心法".into();
    passive.func = "0".into();
    passive.func_name = "PASSIVE".into();
    let mut life = make_attack_skill();
    life.id = "test/life".into();
    life.name = "制药".into();
    life.profession = "生活".into();
    life.func = "20".into();
    life.func_name = "LIFE".into();
    let mut catalogue = catalogue_with(&active);
    catalogue.by_id.insert(passive.id.clone(), passive.clone());
    catalogue.by_id.insert(life.id.clone(), life.clone());

    learn_skill(&mut player, &active).expect("install level-zero active skill");
    assert!(assign_quick_skill(&mut player, &catalogue, &active.id, 0).is_err());
    assert!(assign_quick_skill(&mut player, &catalogue, &active.id, 10).is_err());
    assert!(assign_quick_skill(&mut player, &catalogue, "missing", 0).is_err());

    player.quick_skill_ids[0] = active.id.clone();
    catalogue
        .normalize_player_quick_skills(&player)
        .expect("a reset may retain a level-zero active quick skill");
    player.quick_skill_ids[1] = active.id.clone();
    assert!(catalogue.normalize_player_quick_skills(&player).is_err());
    player.quick_skill_ids[1].clear();

    player.skills.push(SkillEntry {
        skill_id: passive.id.clone(),
        name: passive.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    });
    player.quick_skill_ids[0] = passive.id.clone();
    assert!(catalogue.normalize_player_quick_skills(&player).is_err());
    assert!(assign_quick_skill(&mut player, &catalogue, &passive.id, 0).is_err());

    player.skills.push(SkillEntry {
        skill_id: life.id.clone(),
        name: life.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    });
    assert!(assign_quick_skill(&mut player, &catalogue, &life.id, 0).is_err());
}

#[test]
fn source_cast_cost_gate_and_no_expend_keep_the_windows_order() {
    let mut player = make_player();
    player.life = 7;
    player.life_max = 20;
    player.thew = 6;
    player.thew_max = 20;
    player.dander = 5;
    player.dander_max = 20;
    let level = SkillLevel {
        costs: SkillCosts {
            mana: 10,
            thew: 6,
            life: 7,
            dander: 5,
            numen: 999,
        },
        ..Default::default()
    };

    assert!(source_cast_resources_available(&player, &level));
    consume_source_cast_resources(&mut player, &level);
    assert_eq!(
        (player.life, player.thew, player.mana, player.dander),
        (0, 0, 90, 0),
    );
    assert!(!player.dead, "cast costs do not invent a death transition");

    player.life = 7;
    player.thew = 6;
    player.mana = 100;
    player.dander = 5;
    player.effects.timers[crate::effects::TIMER_NO_EXPEND] = 1;
    assert!(source_cast_resources_available(&player, &level));
    consume_source_cast_resources(&mut player, &level);
    assert_eq!(
        (player.life, player.thew, player.mana, player.dander),
        (7, 6, 100, 5),
    );

    for (pools, shortage) in [
        ([10, 5, 7, 5], CastShortage::Thew),
        ([10, 6, 6, 5], CastShortage::Life),
        ([10, 6, 7, 4], CastShortage::Dander),
        ([9, 6, 7, 5], CastShortage::Mana),
    ] {
        [player.mana, player.thew, player.life, player.dander] = pools;
        assert_eq!(source_cast_shortage(&player, &level), Some(shortage));
    }
    assert!(
        !source_cast_resources_available(&player, &level),
        "no-expenditure still requires the pre-cast pools",
    );
}

#[test]
fn source_cast_costs_preserve_resources_above_the_raw_equipment_checkpoint() {
    let mut player = make_player();
    player.life = 150;
    player.life_max = 100;
    player.thew = 140;
    player.thew_max = 100;
    player.mana = 180;
    player.mana_max = 100;
    player.dander = 160;
    player.dander_max = 100;
    let level = SkillLevel {
        costs: SkillCosts {
            life: 10,
            thew: 11,
            mana: 12,
            dander: 13,
            ..SkillCosts::default()
        },
        ..SkillLevel::default()
    };

    consume_source_cast_resources_with_maxima(&mut player, &level, [300, 300, 300, 300]);
    assert_eq!(
        (player.life, player.thew, player.mana, player.dander),
        (140, 129, 168, 147),
        "negative cast costs must not clamp a passive-extended pool back to raw maxima",
    );
    assert_eq!(
        (
            player.life_max,
            player.thew_max,
            player.mana_max,
            player.dander_max,
        ),
        (100, 100, 100, 100),
    );
}

#[test]
fn source_skill_geometry_keeps_every_inclusive_windows_boundary() {
    assert!(source_magic_target_in_range(1_000, 1_000, 1_400, 1_300));
    assert!(!source_magic_target_in_range(1_000, 1_000, 1_401, 1_300));
    assert!(!source_magic_target_in_range(1_000, 1_000, 1_400, 1_301));

    assert!(source_magic_destination_contains(
        1_000, 1_000, 1_260, 1_160,
    ));
    assert!(!source_magic_destination_contains(
        1_000, 1_000, 1_261, 1_160,
    ));
    assert!(!source_magic_destination_contains(
        1_000, 1_000, 1_260, 1_161,
    ));

    assert!(source_teleport_in_range(1_000, 1_000, 1_640, 1_480));
    assert!(!source_teleport_in_range(1_000, 1_000, 1_641, 1_480));
    assert!(!source_teleport_in_range(1_000, 1_000, 1_640, 1_481));

    assert!(source_lock_region_in_range(1_000, 1_000, 1_000, 1_064));
    assert!(!source_lock_region_in_range(1_000, 1_000, 1_000, 1_065,));
    assert!(source_lock_region_in_range(1_000, 1_000, 1_128, 1_000));
    assert!(!source_lock_region_in_range(1_000, 1_000, 1_129, 1_000,));
}

#[test]
fn source_projectile_deadline_uses_25_hz_speed_and_distance() {
    let level = SkillLevel {
        timing: SkillTiming {
            max_distance: 800,
            projectile_speed: 16,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        source_projectile_delay(&level, 1_000, 1_000, 1_096, 1_000),
        Duration::from_millis(240),
    );

    let source_default = SkillLevel {
        timing: SkillTiming {
            projectile_speed: 8,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        source_projectile_delay(&source_default, 1_000, 1_000, 3_000, 1_000),
        Duration::from_secs(3),
        "zero source distance deletes the object after 75 frames",
    );
}

/// 天默人间: 运动 4, 速度 16, 距离 400, imageless SEND (3 activations).
fn circle_fly_schedule() -> Vec<SourceImpactScheduleEntry> {
    let level = SkillLevel {
        timing: SkillTiming {
            max_distance: 400,
            projectile_speed: 16,
            ..Default::default()
        },
        ..Default::default()
    };
    source_impact_schedule(
        4,
        1,
        &level,
        &SkillAnimationTiming::default(),
        1_000,
        1_000,
        1_000,
        1_000,
    )
}

#[test]
fn circle_ray_hits_a_target_at_distance_d_at_the_source_activation() {
    // Arrange: ray 24 is due east (iCos 1024, iSin 0); a target 170 px
    // away is first inside the 8 px rect at Dt = 162, in action
    // a = 162 / 16 = 10, i.e. activation send (3) + a - 3 = 10 -> 400 ms.
    let schedule = circle_fly_schedule();
    let (target_x, target_y) = (1_170, 1_000);

    // Act
    let first_hit = schedule
        .iter()
        .filter(|entry| entry.geometry_phase == 24)
        .find_map(|entry| {
            source_projectile_step_hit_point(
                4,
                24,
                entry.projectile_begin,
                entry.projectile_end,
                1_000,
                1_000,
                1_000,
                1_000,
                16,
                8,
                target_x,
                target_y,
            )
            .map(|point| (entry.projectile_begin, entry.delay, point))
        });

    // Assert
    assert_eq!(
        first_hit,
        Some((10, Duration::from_millis(400), (1_162, 1_000)))
    );
}

#[test]
fn circle_ray_that_hits_nothing_completes_at_the_source_distance() {
    // Arrange / Act: OnMove deletes once m_Action passes 400 / 16 = 25.
    let last = circle_fly_schedule()
        .into_iter()
        .filter(|entry| entry.geometry_phase == 0)
        .last()
        .unwrap();

    // Assert: activation 3 + 25 - 3 = 25.
    assert!(last.completes_object);
    assert_eq!(last.projectile_begin, 25);
    assert_eq!(last.delay, Duration::from_millis(1_000));
}

#[test]
fn sector_parallel_and_delayed_flights_collide_per_ray_per_activation() {
    // Arrange
    let level = SkillLevel {
        timing: SkillTiming {
            max_distance: 400,
            projectile_speed: 16,
            ..Default::default()
        },
        ..Default::default()
    };
    let animation = SkillAnimationTiming::default();
    let schedule =
        |code| source_impact_schedule(code, 1, &level, &animation, 900, 900, 1_900, 900);

    // Act
    let (parallel, sector, delayed) = (schedule(2), schedule(3), schedule(5));

    // Assert: 3 SEND + 22 MOVE activations per object.
    assert_eq!(
        (parallel.len(), sector.len(), delayed.len()),
        (7 * 25, 8 * 25, 3 * 25)
    );
    assert_eq!(delayed[25].delay, Duration::from_millis(440));
    // A parallel ray starts from its own shifted origin (phase 0 = i -3).
    assert_eq!(
        source_projectile_step_startpoint(2, 0, 2, 900, 900, 1_900, 900, 16),
        Some((932, 948))
    );
}

#[test]
fn source_multi_object_schedule_keeps_selected_frame_staggering() {
    let projectile = SkillLevel {
        timing: SkillTiming {
            max_distance: 800,
            projectile_speed: 16,
            ..Default::default()
        },
        ..Default::default()
    };
    let animation = SkillAnimationTiming::default();
    let trace =
        source_impact_schedule(11, 1, &projectile, &animation, 1_000, 1_000, 1_096, 1_000);
    assert_eq!(trace.len(), 150);
    assert_eq!(
        trace[0],
        SourceImpactScheduleEntry {
            geometry_phase: 0,
            geometry_step: 1,
            projectile_begin: 2,
            projectile_end: 4,
            timer_carry: 0,
            completes_object: false,
            delay: Duration::from_millis(40),
        }
    );
    assert_eq!(
        (
            trace[1].projectile_begin,
            trace[1].projectile_end,
            trace[1].timer_carry,
        ),
        (2, 4, 1),
    );
    assert_eq!(
        (
            trace[3].projectile_begin,
            trace[3].projectile_end,
            trace[3].timer_carry,
        ),
        (4, 5, 0),
    );
    assert_eq!(trace[5].delay, Duration::from_millis(240));
    assert_eq!(trace[50].geometry_phase, 1);
    assert_eq!(trace[50].geometry_step, 1);
    assert_eq!(trace[50].delay, Duration::from_millis(240));
    assert_eq!(trace[100].geometry_phase, 2);
    assert_eq!(trace[100].delay, Duration::from_millis(440));
    assert!(trace[49].completes_object);
    assert!(trace[99].completes_object);
    assert!(trace[149].completes_object);

    // The raw string "0" advances after two activations; a missing value
    // defaults to interval 1 and advances after three. This changes both
    // the SEND/MOVE boundary and the absolute retirement tick.
    let zero_interval = SkillAnimationTiming {
        cast_time: "0".into(),
        fly_time: "0".into(),
        ..Default::default()
    };
    let fast_trace = source_impact_schedule(
        11,
        1,
        &projectile,
        &zero_interval,
        1_000,
        1_000,
        1_096,
        1_000,
    );
    assert_eq!(fast_trace.len(), 147);
    assert_eq!(
        (
            fast_trace[1].projectile_begin,
            fast_trace[1].projectile_end,
            fast_trace[1].timer_carry,
        ),
        (2, 4, 1),
    );
    assert_eq!(
        (
            fast_trace[2].projectile_begin,
            fast_trace[2].projectile_end,
            fast_trace[2].timer_carry,
        ),
        (4, 5, 0),
    );
    assert_eq!(fast_trace[48].delay, Duration::from_millis(1_960));
    assert_eq!(fast_trace[49].geometry_phase, 1);
    assert_eq!(fast_trace[49].delay, Duration::from_millis(240));

    let fixed = SkillLevel::default();
    let random = source_impact_schedule(19, 1, &fixed, &animation, 0, 0, 0, 0);
    assert_eq!(random.len(), 6);
    assert_eq!(random[0].delay, Duration::ZERO);
    assert_eq!(random[5].delay, Duration::from_secs(1));
    let line = source_impact_schedule(24, 1, &fixed, &animation, 0, 0, 0, 0);
    assert_eq!(line.len(), 10);
    assert_eq!(line[9].delay, Duration::from_millis(360));

    let firewall = SkillLevel {
        timing: SkillTiming {
            duration: 1,
            ..Default::default()
        },
        ..Default::default()
    };
    let wall = source_impact_schedule(27, 1, &firewall, &animation, 0, 0, 0, 0);
    assert_eq!(wall.len(), 18);
    assert_eq!(wall[0].delay, Duration::from_millis(160));
    assert_eq!(wall[4].delay, Duration::ZERO);
    assert_eq!(wall[13].delay, Duration::from_millis(520));

    let falling = SkillLevel {
        timing: SkillTiming {
            projectile_speed: 50,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        source_impact_schedule(14, 1, &falling, &animation, 0, 0, 0, 0)[0].delay,
        Duration::from_millis(280),
    );
}

#[test]
fn falling_release_objects_match_selected_client_count_height_and_stagger() {
    let vertical = source_visual_release_objects(14, 900, 900, 1_200, 1_100, 0, 0x5eed);
    assert_eq!(vertical.len(), 1);
    assert_eq!(vertical[0].geometry_phase, 0);
    assert_eq!((vertical[0].origin_x, vertical[0].origin_y), (1_200, 750));
    assert_eq!(
        (vertical[0].destination_x, vertical[0].destination_y),
        (1_200, 1_100)
    );
    assert_eq!(vertical[0].launch_delay, Duration::ZERO);

    let multi_trace = source_visual_release_objects(11, 900, 900, 1_200, 1_100, 0, 0x5eed);
    assert_eq!(multi_trace.len(), 3);
    assert_eq!(multi_trace[0].launch_delay, Duration::ZERO);
    assert_eq!(multi_trace[2].launch_delay, Duration::from_millis(400));
    assert!(multi_trace
        .iter()
        .all(|object| (object.origin_x, object.origin_y) == (900, 900)));

    let random_slope = source_visual_release_objects(21, 900, 900, 1_200, 1_100, 0, 0x5eed);
    assert_eq!(random_slope.len(), 6);
    assert_eq!(random_slope[0].geometry_phase, 0);
    assert_eq!(random_slope[5].geometry_phase, 5);
    assert_eq!(random_slope[0].launch_delay, Duration::ZERO);
    assert_eq!(random_slope[5].launch_delay, Duration::from_millis(1_000));
    for object in random_slope {
        assert_eq!(object.origin_x, object.destination_x.saturating_add(350));
        assert_eq!(object.origin_y.saturating_add(350), object.destination_y);
    }
}

#[test]
fn circle_flight_releases_one_object_per_source_ray() {
    // Arrange: 天默人间 is 运动 4, KmMagicList::OnFlyCircle builds 32 rays.
    let (actor_x, actor_y) = (900, 900);

    // Act
    let objects = source_visual_release_objects(4, actor_x, actor_y, 1_200, 1_100, 0, 0x5eed);

    // Assert
    assert_eq!(objects.len(), 32);
    assert!(objects
        .iter()
        .enumerate()
        .all(
            |(phase, object)| usize::from(object.geometry_phase) == phase
                && (object.origin_x, object.origin_y) == (actor_x, actor_y)
                && object.launch_delay == Duration::ZERO
        ));
}

#[test]
fn sector_parallel_and_delayed_flights_release_every_source_object() {
    // Arrange
    let release =
        |move_code| source_visual_release_objects(move_code, 900, 900, 1_900, 900, 0, 1);

    // Act
    let (parallel, sector, delayed) = (release(2), release(3), release(5));

    // Assert
    assert_eq!((parallel.len(), sector.len(), delayed.len()), (7, 8, 3));
    // Casting east (ray 1024, 0): OnFlyParallelLine shifts Y by -i * 16.
    assert_eq!((parallel[0].origin_x, parallel[0].origin_y), (900, 948));
    assert_eq!(
        (parallel[0].destination_x, parallel[0].destination_y),
        (1_900, 948)
    );
    assert_eq!(delayed[2].launch_delay, source_magic_frame_delay(20));
}

fn blow_point(
    move_code: i32,
    source_directions: i32,
    direction: u8,
    victim: Option<(u16, u16)>,
) -> (u16, u16) {
    source_blow_point(
        move_code,
        source_directions,
        1,
        20,
        0,
        1_000,
        1_000,
        1_200,
        1_000,
        direction,
        0x5eed,
        victim,
    )
}

#[test]
fn fixed_and_flying_blows_ignore_the_source_ground_offset() {
    // Arrange
    let codes = [16, 10];

    // Act
    let points = codes.map(|code| blow_point(code, 1, 0, None));

    // Assert: MAGIC_FIXED and OnMove never add m_Pos.
    assert_eq!(points, [(1_200, 1_000), (1_200, 1_000)]);
}

#[test]
fn owner_lock_wall_and_vertical_fall_blows_add_the_ground_offset() {
    // Arrange
    let victim = Some((1_150, 990));

    // Act
    let owner_victim = blow_point(0, 1, 0, victim);
    let owner_caster = blow_point(0, 1, 0, None);
    let region_owner = blow_point(17, 1, 0, victim);
    let lock = blow_point(12, 1, 0, victim);
    let lock_without_victim = blow_point(12, 1, 0, None);
    let fall = blow_point(14, 1, 0, None);
    let wall = blow_point(26, 1, 0, None);

    // Assert
    assert_eq!(owner_victim, (1_150, 1_006));
    assert_eq!(owner_caster, (1_000, 1_016));
    assert_eq!(region_owner, (1_000, 1_016));
    assert_eq!(lock, (1_150, 1_006));
    assert_eq!(lock_without_victim, (1_200, 1_000));
    assert_eq!(fall, (1_200, 1_016));
    assert_eq!(wall, (1_000 + 200 - 4 * 32, 1_016));
}

#[test]
fn sloped_fall_blows_short_of_the_landing_by_the_overshot_height() {
    // Arrange: speed 20 reaches m_Z = -10 after 18 activations.
    let code = 15;

    // Act
    let point = blow_point(code, 1, 0, None);

    // Assert
    assert_eq!(point, (1_190, 1_016));
}

#[test]
fn eight_direction_owner_and_sector_blows_use_source_offsets() {
    // Arrange: FlyDir[2] = 8 -> (iCos[8], iSin[8]) = (-1024, 0).
    let west = 2;

    // Act
    let owner = blow_point(0, 8, west, Some((1_150, 990)));
    let sector = blow_point(29, 8, 0, None);
    let sector_one_direction = blow_point(29, 1, 0, None);

    // Assert
    assert_eq!(owner, (990, 1_000));
    assert_eq!(sector, (1_032, 1_000));
    assert_eq!(sector_one_direction, (1_000, 1_016));
}

#[test]
fn raw_source_movement_codes_select_their_own_authoritative_shapes() {
    let contains =
        |move_code: i32, destination: (u16, u16), direction: u8, target: (u16, u16)| {
            source_movement_contains(
                move_code,
                1_000,
                1_000,
                destination.0,
                destination.1,
                direction,
                0x5eed,
                16,
                320,
                target.0,
                target.1,
            )
        };

    assert!(contains(16, (1_200, 1_100), 0, (1_216, 1_108)));
    assert!(!contains(16, (1_200, 1_100), 0, (1_217, 1_108)));
    assert!(contains(17, (1_200, 1_100), 0, (1_016, 1_008)));
    assert!(!contains(17, (1_200, 1_100), 0, (1_200, 1_100)));

    assert!(contains(24, (1_320, 1_000), 6, (1_100, 1_000)));
    assert!(!contains(24, (1_320, 1_000), 6, (1_100, 1_009)));
    assert!(contains(25, (1_320, 1_000), 6, (1_022, 989)));
    assert!(contains(27, (1_200, 1_100), 0, (1_328, 1_100)));
    assert!(!contains(27, (1_200, 1_100), 0, (1_200, 1_109)));

    assert!(contains(29, (1_320, 1_000), 6, (1_100, 1_000)));
    assert!(!contains(29, (1_320, 1_000), 6, (900, 1_000)));
    assert!(contains(4, (1_320, 1_000), 6, (1_100, 1_000)));
    assert!(!contains(4, (1_320, 1_000), 6, (1_400, 1_000)));
    assert!(!contains(999, (1_200, 1_100), 0, (1_200, 1_100)));

    let random_center = source_random_region_centers(1_200, 1_100, 0x5eed)[0];
    assert_eq!(
        source_movement_phase_center(17, 0, 1_000, 1_000, 1_200, 1_100, 0, 0x5eed),
        (1_000, 1_000),
    );
    assert_eq!(
        source_movement_phase_center(19, 0, 1_000, 1_000, 1_200, 1_100, 0, 0x5eed),
        (
            u16::try_from(random_center.0).unwrap(),
            u16::try_from(random_center.1).unwrap(),
        ),
    );
    assert_eq!(
        source_movement_phase_center(24, 0, 1_000, 1_000, 1_320, 1_000, 6, 0x5eed),
        (1_032, 1_000),
    );
    assert_eq!(
        source_movement_phase_center(27, 8, 1_000, 1_000, 1_200, 1_100, 0, 0x5eed),
        (1_328, 1_100),
    );
    assert!(source_movement_contains(
        19,
        1_000,
        1_000,
        1_200,
        1_100,
        0,
        0x5eed,
        16,
        0,
        u16::try_from(random_center.0).unwrap(),
        u16::try_from(random_center.1).unwrap(),
    ));
    assert!(source_movement_phase_contains(
        19,
        0,
        1_000,
        1_000,
        1_200,
        1_100,
        0,
        0x5eed,
        16,
        0,
        u16::try_from(random_center.0).unwrap(),
        u16::try_from(random_center.1).unwrap(),
    ));

    assert!(!source_projectile_step_contains(
        4, 24, 1, 2, 1_000, 1_000, 1_000, 1_000, 16, 8, 320, 1_040, 1_000,
    ));
    assert!(source_projectile_step_contains(
        4, 24, 2, 3, 1_000, 1_000, 1_000, 1_000, 16, 8, 320, 1_040, 1_000,
    ));
    assert!(source_projectile_step_contains(
        4, 24, 2, 4, 1_000, 1_000, 1_000, 1_000, 16, 8, 320, 1_040, 1_000,
    ));
    assert_eq!(
        source_projectile_step_endpoint(4, 24, 3, 1_000, 1_000, 1_000, 1_000, 16),
        Some((1_047, 1_000)),
    );
    assert_eq!(
        source_projectile_step_startpoint(4, 24, 2, 1_000, 1_000, 1_000, 1_000, 16),
        Some((1_032, 1_000)),
    );
    assert_eq!(
        source_projectile_step_hit_point(
            4, 24, 2, 4, 1_000, 1_000, 1_000, 1_000, 16, 8, 1_040, 1_000,
        ),
        Some((1_032, 1_000)),
        "retirement uses the first colliding projectile sample, not the NPC anchor",
    );
    assert_eq!(
        source_projectile_step_first_point_where(
            4,
            24,
            2,
            4,
            1_000,
            1_000,
            1_000,
            1_000,
            16,
            |x, _| x >= 1_044,
        ),
        Some((1_044, 1_000)),
        "obstacle retirement uses the first blocked sample, not the slice endpoint",
    );

    // A tracking frame aims from the fixed origin to the target's current
    // position, rather than retaining the accepted cast coordinate.
    assert!(source_projectile_step_contains(
        10, 0, 2, 3, 1_000, 1_000, 1_000, 1_100, 16, 8, 320, 1_000, 1_040,
    ));
    assert!(!source_projectile_step_contains(
        10, 0, 2, 3, 1_000, 1_000, 1_000, 1_100, 16, 8, 320, 1_040, 1_000,
    ));
}

#[test]
fn upgrade_increases_level() {
    let mut p = make_player();
    p.level = 15;
    let t = make_attack_skill();
    learn_first_level(&mut p, &t);
    let new_level = upgrade_skill(&mut p, &catalogue_with(&t), &t).unwrap();
    assert_eq!(new_level, 2);
    assert_eq!(p.fight_pts, 8);
}

#[test]
fn first_point_gate_reads_section_zero_not_init() {
    // Arrange: 光影流行 has 需要点数=10 only in [Init]; KsSkill::LoadFile
    // reads the first-point gate from [0] (KsSkill.cpp:64-72), which has none.
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

    // Act
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");

    // Assert
    let template = catalogue.get_by_id("儒家/火系/009").expect("光影流行");
    assert_eq!(template.unlock.fight_point_cost, 0);
    assert_eq!(template.unlock.req_level, 6);
}

#[test]
fn source_learning_creates_level_zero_without_spending_points() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let template = catalogue
        .get_by_id("儒家/火系/014")
        .expect("selected 三昧真火");
    let mut player = PlayerState {
        profession: xlqy3_shared::models::Profession::Scholar,
        level: 1,
        fight_pts: 7,
        ..PlayerState::default()
    };

    learn_skill(&mut player, template).expect("source AddSpcSkill");
    assert_eq!(
        (
            player.skills[0].skill_id.as_str(),
            player.skills[0].level,
            player.fight_pts,
        ),
        ("儒家/火系/014", 0, 7),
    );

    let mut wrong_profession = PlayerState {
        profession: xlqy3_shared::models::Profession::Taoist,
        ..PlayerState::default()
    };
    assert_eq!(
        learn_skill(&mut wrong_profession, template),
        Err("Profession requirement not met".into()),
    );
    assert!(wrong_profession.skills.is_empty());
}

fn selected_entry(
    catalogue: &SkillCatalogue,
    id: &str,
    level: u8,
) -> xlqy3_shared::models::SkillEntry {
    let template = catalogue.get_by_id(id).expect("selected skill");
    xlqy3_shared::models::SkillEntry {
        skill_id: id.into(),
        name: template.name.clone(),
        level,
        exp: 0,
        cooldown_ticks: 0,
    }
}

#[test]
fn selected_combat_upgrade_uses_school_total_and_one_point_cost() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let template = catalogue
        .get_by_id("儒家/火系/015")
        .expect("selected high-tier skill")
        .clone();
    let mut player = PlayerState {
        profession: xlqy3_shared::models::Profession::Scholar,
        level: 62,
        fight_pts: 3,
        ..PlayerState::default()
    };
    for (id, level) in [
        ("儒家/火系/001", 10),
        ("儒家/火系/002", 10),
        ("儒家/火系/003", 10),
        ("儒家/火系/004", 10),
        ("儒家/火系/005", 10),
        ("儒家/火系/006", 9),
    ] {
        player.skills.push(selected_entry(&catalogue, id, level));
    }
    learn_skill(&mut player, &template).expect("learn level-zero high-tier skill");

    assert_eq!(
        upgrade_skill(&mut player, &catalogue, &template),
        Err("Need 60 school points".into()),
    );
    assert_eq!(player.fight_pts, 3, "failed gate spends nothing");
    player.skills[5].level = 10;
    assert_eq!(upgrade_skill(&mut player, &catalogue, &template), Ok(1),);
    assert_eq!(
        player.fight_pts, 2,
        "Windows AddFightPoint spends exactly one point",
    );
}

#[test]
fn selected_prior_skill_gate_and_cast_item_are_not_confused() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let ultimate = catalogue
        .get_by_id("儒家/火系/017")
        .expect("selected prerequisite skill")
        .clone();
    let mut scholar = PlayerState {
        profession: xlqy3_shared::models::Profession::Scholar,
        level: 92,
        fight_pts: 2,
        ..PlayerState::default()
    };
    for id in [
        "儒家/火系/001",
        "儒家/火系/002",
        "儒家/火系/003",
        "儒家/火系/004",
        "儒家/火系/005",
        "儒家/火系/006",
        "儒家/火系/007",
        "儒家/火系/008",
        "儒家/火系/009",
    ] {
        scholar.skills.push(selected_entry(&catalogue, id, 10));
    }
    learn_skill(&mut scholar, &ultimate).expect("learn ultimate at level zero");
    assert_eq!(
        upgrade_skill(&mut scholar, &catalogue, &ultimate),
        Err("Need level 5 天默人间".into()),
    );
    scholar
        .skills
        .push(selected_entry(&catalogue, "儒家/火系/015", 5));
    assert_eq!(upgrade_skill(&mut scholar, &catalogue, &ultimate), Ok(1),);

    let talisman = catalogue
        .get_by_id("道家/符术/002")
        .expect("selected item-requiring cast skill")
        .clone();
    let mut taoist = PlayerState {
        profession: xlqy3_shared::models::Profession::Taoist,
        level: 8,
        fight_pts: 2,
        ..PlayerState::default()
    };
    learn_skill(&mut taoist, &talisman).expect("learn talisman skill");
    upgrade_skill(&mut taoist, &catalogue, &talisman).expect("buy level one");
    assert_eq!(
        upgrade_skill(&mut taoist, &catalogue, &talisman),
        Ok(2),
        "需要物品 is a cast gate, not an AddPoint gate",
    );
}

fn new_character_with_free_ranks(catalogue: &SkillCatalogue) -> PlayerState {
    let mut player = PlayerState {
        profession: xlqy3_shared::models::Profession::Scholar,
        level: 1,
        live_pts: 1,
        ..PlayerState::default()
    };
    crate::starter_pack::skills::grant_all(&mut player, catalogue).expect("grant");
    player
}

#[test]
fn free_life_rank_does_not_count_as_spent_life_points() {
    // Arrange
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let mut player = new_character_with_free_ranks(&catalogue);

    // Act
    refresh_source_total_points(&mut player, &catalogue);
    let (_, level) = xlqy3_shared::formulas::add_exp(&mut player, 17);

    // Assert
    assert_eq!(player.source_total_points[3], 0, "13 free ranks are unspent");
    assert_eq!(level, 3);
    assert_eq!(player.live_pts, 3, "one 生活点 per level, as in the source");
}

#[test]
fn login_life_point_fixup_restores_the_withheld_allowance_once() {
    // Arrange: a level-20 character that was withheld points while the
    // 13 free ranks counted as spent, with 3 ranks bought above rank 5.
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let mut player = new_character_with_free_ranks(&catalogue);
    player.level = 20;
    let mining = player
        .skills
        .iter_mut()
        .find(|entry| entry.skill_id == "生活/挖矿")
        .expect("mining granted");
    mining.level = 8;
    player.live_pts = 1;

    // Act
    let first = restore_life_point_allowance(&mut player, &catalogue);
    let after_first = player.live_pts;
    let second = restore_life_point_allowance(&mut player, &catalogue);

    // Assert
    assert!(first);
    assert_eq!(after_first, 17, "level 20 minus 3 bought ranks");
    assert!(!second, "idempotent");
    assert_eq!(player.live_pts, 17);
}

#[test]
fn login_life_point_fixup_uses_the_previous_stage_floor_after_ascension() {
    // Arrange
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let mut player = new_character_with_free_ranks(&catalogue);
    player.asc_class = xlqy3_shared::models::AscClass::First;
    player.level = 10;
    player.live_pts = 47;

    // Act
    let changed = restore_life_point_allowance(&mut player, &catalogue);

    // Assert (GameMain.cpp:18220-18224, floor 60 for class 1)
    assert!(changed);
    assert_eq!(player.live_pts, 60);
}

#[test]
fn selected_life_and_catch_proficiency_formulas_match_add_live_point() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let mining = catalogue
        .get_by_id("生活/挖矿")
        .expect("selected mining skill")
        .clone();
    let mut player = PlayerState {
        live_pts: 2,
        ..PlayerState::default()
    };
    learn_skill(&mut player, &mining).expect("learn mining");
    player.skills[0].exp = 99;
    assert_eq!(
        upgrade_skill(&mut player, &catalogue, &mining),
        Err("Need 100 proficiency".into()),
    );
    player.skills[0].exp = 100;
    assert_eq!(upgrade_skill(&mut player, &catalogue, &mining), Ok(1));
    assert_eq!((player.live_pts, player.skills[0].exp), (1, 0));

    let catch = catalogue
        .get_by_id("生活/捕捉")
        .expect("selected catch skill")
        .clone();
    learn_skill(&mut player, &catch).expect("learn catch");
    assert_eq!(
        upgrade_skill(&mut player, &catalogue, &catch),
        Ok(1),
        "catch level zero requires 50 * 0² proficiency",
    );
    assert_eq!(player.live_pts, 0);
}

#[test]
fn source_catalogue_loads_ids_and_rejects_ambiguous_display_names() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load(&data_dir);
    assert_eq!(catalogue.by_id.len(), 334);
    assert_eq!(catalogue.by_name.len(), 208);

    let template = catalogue
        .get_by_name("三昧真火")
        .expect("unique source display name");
    assert_eq!(template.id, "儒家/火系/014");
    assert_eq!((template.func.as_str(), template.kind), ("3", 1));
    assert_eq!(template.levels[0].percent, 1);
    assert_eq!(template.levels[0].attack.as_ref().unwrap().magic, -60);
    assert_eq!(template.levels[0].attack.as_ref().unwrap().fire, 175);

    assert!(catalogue.get_by_name("烟花").is_none());
    assert!(catalogue.get_by_id("儒家/冰系/004").is_some());
    assert_eq!(
        catalogue.source_classification_by_name("明心一念"),
        Some((3, 3)),
        "player and monster aliases agree on the reset classification"
    );
    assert_eq!(
        catalogue.source_classification_by_name("烟花"),
        Some((0, 0)),
        "all seventeen display-identical effect entries agree"
    );
    assert_eq!(catalogue.source_classification_by_name("不存在"), None);
    assert_eq!(
        catalogue.source_internal_name_is_life_by_name("采矿"),
        Some(true)
    );
    assert_eq!(
        catalogue.source_internal_name_is_life_by_name("三昧真火"),
        Some(false)
    );
    assert_eq!(
        catalogue.source_internal_name_is_life_by_name("烟花"),
        Some(false),
        "duplicate display names agree on source path family"
    );
    assert_eq!(
        catalogue.source_internal_name_is_life_by_name("不存在"),
        None
    );
}

#[test]
fn selected_player_catalogue_has_an_explicit_function_route() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let player_templates = catalogue
        .by_id
        .values()
        .filter(|template| is_player_learnable_template(template))
        .collect::<Vec<_>>();
    assert_eq!(
        player_templates.len(),
        166,
        "selected player catalogue count changed; audit the dispatch table",
    );

    let mut counts = HashMap::<SourceSkillFunction, usize>::new();
    let mut effect_routes = HashSet::<String>::new();
    for template in &player_templates {
        let function = source_skill_function(template).unwrap_or_else(|| {
            panic!(
                "player skill '{}' has unsupported source function '{}'",
                template.id, template.func
            )
        });
        *counts.entry(function).or_default() += 1;
        assert_eq!(
            function.active_cast_rejection().is_some(),
            matches!(
                function,
                SourceSkillFunction::Passive | SourceSkillFunction::Life
            ),
            "{} has the wrong active-cast route",
            template.id,
        );
        for level in &template.levels {
            effect_routes.extend(
                level
                    .effects
                    .keys()
                    .map(|effect| format!("{}:{effect}", template.func)),
            );
        }
    }

    assert_eq!(
        counts,
        HashMap::from([
            (SourceSkillFunction::Passive, 18),
            (SourceSkillFunction::Enhance, 41),
            (SourceSkillFunction::Recover, 8),
            (SourceSkillFunction::Attack, 53),
            (SourceSkillFunction::Rebound, 8),
            (SourceSkillFunction::Immunity, 4),
            (SourceSkillFunction::Lower, 10),
            (SourceSkillFunction::Relive, 1),
            (SourceSkillFunction::Turn, 3),
            (SourceSkillFunction::Append, 2),
            (SourceSkillFunction::Summon, 5),
            (SourceSkillFunction::Catch, 1),
            (SourceSkillFunction::Life, 12),
        ]),
    );
    assert_eq!(
        effect_routes,
        [
            "0:accuracy",
            "0:super",
            "1:accuracy",
            "1:attack_wu",
            "1:cool",
            "1:defend_wu",
            "1:dodge",
            "1:find_hide",
            "1:fixup",
            "1:hide",
            "1:mana_life",
            "1:move",
            "1:no_expend",
            "1:random",
            "1:speed",
            "1:suck",
            "1:thew_life",
            "2:summon_life",
            "2:trans_life",
            "2:unchain",
            "3:faint",
            "3:fixup",
            "3:speed",
            "5:faint",
            "5:fixup",
            "5:speed",
            "6:accuracy",
            "6:dodge",
            "6:faint",
            "6:fixup",
            "6:speed",
            "8:attack_wu",
            "8:defend_wu",
            "9:faint",
            "9:fixup",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<HashSet<_>>(),
        "selected player effect channels changed; audit their authoritative handlers",
    );
}

#[test]
fn typed_semantic_plan_covers_every_player_skill_and_composite_outcome() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let player_templates = catalogue
        .by_id
        .values()
        .filter(|template| is_player_learnable_template(template))
        .collect::<Vec<_>>();
    assert_eq!(player_templates.len(), 166);
    assert!(player_templates.iter().all(|template| {
        template.semantic.activation.variant_name().is_some()
            && template.semantic.function.variant_name().is_some()
            && template.semantic.target.variant_name().is_some()
            && template.semantic.delivery.variant_name().is_some()
            && !template.semantic.outcomes.is_empty()
            && template.semantic.outcomes.iter().all(|outcome| {
                outcome.kind.variant_name().is_some()
                    && outcome.channel.variant_name().is_some()
                    && outcome.operation.variant_name().is_some()
                    && outcome.lifecycle.variant_name().is_some()
                    && outcome.value_source.variant_name().is_some()
            })
    }));

    let melee = catalogue
        .get_by_id("释家/武道/015")
        .expect("typed melee skill");
    assert!(melee.semantic.outcomes.iter().any(|outcome| {
        outcome.kind == p::SkillOutcomeKindStorage::Damage
            && outcome.channel == p::SkillOutcomeChannelStorage::Phys
    }));
    assert!(melee.semantic.outcomes.iter().any(|outcome| {
        outcome.kind == p::SkillOutcomeKindStorage::Root
            && outcome.value_source == p::SkillValueSourceStorage::EffectFixup
    }));

    let heal = catalogue
        .get_by_id("道家/符术/002")
        .expect("typed healing skill");
    assert!(heal.semantic.outcomes.iter().any(|outcome| {
        outcome.kind == p::SkillOutcomeKindStorage::RestoreResource
            && outcome.channel == p::SkillOutcomeChannelStorage::Life
            && outcome.operation == p::SkillOutcomeOperationStorage::Restore
    }));

    let revive = catalogue
        .get_by_id("道家/符术/007")
        .expect("typed revive skill");
    assert!(revive.semantic.outcomes.iter().any(|outcome| {
        outcome.kind == p::SkillOutcomeKindStorage::Revive
            && outcome.operation == p::SkillOutcomeOperationStorage::Revive
    }));
}

#[test]
fn every_active_player_skill_reaches_a_concrete_runtime_primitive() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let mut active = 0;
    let mut rejected_active_cast = 0;
    for template in catalogue
        .by_id
        .values()
        .filter(|template| is_player_learnable_template(template))
    {
        let function = source_skill_function(template)
            .unwrap_or_else(|| panic!("{} has no function route", template.id));
        if let Some(reason) = function.active_cast_rejection() {
            rejected_active_cast += 1;
            assert!(
                matches!(
                    function,
                    SourceSkillFunction::Passive | SourceSkillFunction::Life
                ),
                "{} was rejected for the wrong runtime class: {reason}",
                template.id,
            );
            continue;
        }
        active += 1;
        let entry = SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level: 1,
            cooldown_ticks: 0,
            ..SkillEntry::default()
        };
        let level = runtime_level_for_entry(template, &entry)
            .unwrap_or_else(|| panic!("{} has no executable level", template.id));
        if function.is_offensive() {
            let schedule = source_impact_schedule(
                template.move_code,
                1,
                &level,
                &template.anim_timing,
                1_000,
                1_000,
                1_192,
                1_096,
            );
            assert!(
                !schedule.is_empty(),
                "{} has no impact schedule",
                template.id
            );
            let phases = schedule
                .iter()
                .map(|impact| impact.geometry_phase)
                .collect::<HashSet<_>>();
            let completed = schedule
                .iter()
                .filter(|impact| impact.completes_object)
                .map(|impact| impact.geometry_phase)
                .collect::<HashSet<_>>();
            assert_eq!(
                phases, completed,
                "{} has a geometry object with no authoritative retirement",
                template.id,
            );
            continue;
        }
        match function {
            SourceSkillFunction::Summon => {
                let intent = crate::summons::resolve_player_skill_intent(
                    "tester",
                    100,
                    "杭州城",
                    1_000,
                    1_000,
                    0,
                    template,
                    &level,
                    1,
                )
                .unwrap_or_else(|error| {
                    panic!("{} summon primitive failed: {error}", template.id)
                });
                assert!(
                    intent.template.template_id.contains(&template.id),
                    "{} summon intent lost its source identity",
                    template.id,
                );
            }
            SourceSkillFunction::Relive => {
                let mut player = make_player();
                player.dead = true;
                player.life = 0;
                crate::death::revive_on_site_with_life_max(
                    &mut player,
                    crate::death::REVIVE_OTHER_PLAYER,
                    1,
                    true,
                    100,
                )
                .unwrap_or_else(|error| {
                    panic!("{} revive primitive failed: {error:?}", template.id)
                });
                assert!(!player.dead, "{} did not clear death", template.id);
            }
            _ => {
                let mut player = make_player();
                player.life = 1;
                player.thew = 1;
                player.mana = 1;
                let changed = crate::effects::apply_player_skill(
                    &mut player,
                    &catalogue,
                    template,
                    &level,
                );
                let uses_session_owned_primitive = level
                    .effects
                    .get("summon_life")
                    .is_some_and(|value| *value > 0);
                assert!(
                    changed || uses_session_owned_primitive,
                    "{} reached its primitive but produced no typed state change",
                    template.id,
                );
            }
        }
    }
    assert_eq!(active, 136);
    assert_eq!(rejected_active_cast, 30);
}

#[test]
fn unknown_source_function_fails_closed() {
    let mut template = make_attack_skill();
    template.func = "99".into();
    assert_eq!(source_skill_function(&template), None);
}

#[test]
fn legacy_player_skill_names_migrate_to_unique_player_source_ids() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let mut player = PlayerState::default();
    player.skills = vec![
        SkillEntry {
            skill_id: String::new(),
            name: "内观一念".into(),
            level: 4,
            exp: 0,
            cooldown_ticks: 6,
        },
        SkillEntry {
            skill_id: String::new(),
            name: "采矿".into(),
            level: 7,
            exp: 345,
            cooldown_ticks: 4,
        },
    ].into();

    assert!(catalogue
        .normalize_player_skills(&mut player)
        .expect("deterministic legacy migration"));
    assert_eq!(player.skills[0].skill_id, "儒家/电系/001");
    assert_eq!(player.skills[1].skill_id, "生活/挖矿");
    assert!(
        !catalogue
            .normalize_player_skills(&mut player)
            .expect("idempotent validation"),
        "already-migrated entries must not trigger another save",
    );
}

#[test]
fn forged_unknown_and_non_player_skill_ids_fail_closed() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let monster_skill = catalogue
        .get_by_id("怪物/内观一念")
        .expect("selected monster skill");
    assert_eq!(
        learn_skill(&mut PlayerState::default(), monster_skill),
        Err("Skill is not player-learnable".into()),
        "the learning entry point itself must reject non-player catalogue rows",
    );
    for entry in [
        SkillEntry {
            skill_id: "不存在/001".into(),
            name: "内观一念".into(),
            ..SkillEntry::default()
        },
        SkillEntry {
            skill_id: "怪物/内观一念".into(),
            name: "内观一念".into(),
            ..SkillEntry::default()
        },
        SkillEntry {
            skill_id: "儒家/电系/001".into(),
            name: "伪造显示名".into(),
            ..SkillEntry::default()
        },
        SkillEntry {
            skill_id: String::new(),
            name: "烟花".into(),
            ..SkillEntry::default()
        },
    ] {
        let mut player = PlayerState {
            skills: vec![entry].into(),
            ..PlayerState::default()
        };
        assert!(catalogue.normalize_player_skills(&mut player).is_err());
    }
}

#[test]
fn duplicate_stable_skill_ids_fail_closed() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let entry = SkillEntry {
        skill_id: "生活/制药".into(),
        name: "制药".into(),
        ..SkillEntry::default()
    };
    let mut player = PlayerState {
        skills: vec![entry.clone(), entry].into(),
        ..PlayerState::default()
    };
    assert!(catalogue.normalize_player_skills(&mut player).is_err());
}

#[test]
fn shipped_life_skill_filename_aliases_resolve_to_stable_selected_ids() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    for (legacy, expected) in [
        ("生活/制帽", "生活/头戴"),
        ("生活/制护腕", "生活/腕戴"),
        ("生活/制武器", "生活/武器"),
        ("生活/制衣服", "生活/身穿"),
        ("生活/采矿", "生活/挖矿"),
    ] {
        assert_eq!(
            catalogue
                .player_template_for_source_reference(legacy)
                .map(|template| template.id.as_str()),
            Some(expected),
        );
    }
    assert!(
        catalogue
            .player_template_for_source_reference("怪物/内观一念")
            .is_none(),
        "task AddSkill must not install a monster definition",
    );
}

#[test]
fn every_learnable_level_carries_each_per_level_bonus_of_its_skill() {
    // Arrange: a bonus (会心, 命中率, 命中, life, ...) that a skill grants
    // at any learnable level must have a row value at every learnable
    // level 1..=max_level. A blank or truncated row (圣地诀 [10] had
    // `会心=`) silently grants nothing when the player trains that level.
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
    let mut gaps = Vec::new();
    let mut templates: Vec<&SkillTemplate> = catalogue.by_id.values().collect();
    templates.sort_by(|a, b| a.id.cmp(&b.id));

    // Act
    for template in templates {
        if matches!(
            source_skill_function(template),
            Some(SourceSkillFunction::Life | SourceSkillFunction::Catch)
        ) {
            // Life and catch skills read every level field from [Init].
            continue;
        }
        let max = usize::from(template.max_level);
        if template.levels.len() < max {
            gaps.push(format!(
                "{} {}: {} level rows for max_level {max}",
                template.id,
                template.name,
                template.levels.len()
            ));
            continue;
        }
        let learnable = &template.levels[..max];
        let bonuses = |level: &SkillLevel| {
            let stats = &level.stat_bonus;
            let mut values: Vec<(String, i32)> = [
                ("bonus_life", stats.bonus_life),
                ("bonus_thew", stats.bonus_thew),
                ("bonus_mana", stats.bonus_mana),
                ("bonus_accuracy", stats.bonus_accuracy),
                ("bonus_dodge", stats.bonus_dodge),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect();
            values.extend(
                level
                    .effects
                    .iter()
                    .map(|(key, value)| (format!("effects.{key}"), *value)),
            );
            values
        };
        let mut granted: Vec<String> = learnable
            .iter()
            .flat_map(bonuses)
            .filter(|(_, value)| *value != 0)
            .map(|(key, _)| key)
            .collect();
        granted.sort();
        granted.dedup();
        for key in granted {
            for (index, level) in learnable.iter().enumerate() {
                let value = bonuses(level)
                    .into_iter()
                    .find(|(name, _)| *name == key)
                    .map_or(0, |(_, value)| value);
                if value == 0 {
                    gaps.push(format!(
                        "{} {} level {}: no {key}",
                        template.id,
                        template.name,
                        index + 1
                    ));
                }
            }
        }
    }

    // Assert
    assert!(
        gaps.is_empty(),
        "skill levels without data:\n{}",
        gaps.join("\n")
    );
}
