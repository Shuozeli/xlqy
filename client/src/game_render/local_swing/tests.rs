use bevy::prelude::Vec2;

use super::{effect, model};

fn request() -> model::SwingRequest {
    model::SwingRequest {
        idle: true,
        mounted: false,
        dead: false,
        cooled_down: true,
        actor: Vec2::new(100.0, 100.0),
        target: Some(Vec2::new(140.0, 100.0)),
        roll: 0,
    }
}

#[test]
fn an_in_range_click_starts_the_swing_facing_the_target() {
    // Arrange
    let request = request();

    // Act
    let swing = model::plan(request);

    // Assert
    assert_eq!(
        swing,
        Some(("攻01", xlqy_core::source_direction_from_vector(40.0, 0.0)))
    );
}

#[test]
fn an_odd_roll_selects_the_second_attack_clip() {
    // Arrange
    let request = model::SwingRequest {
        roll: 7,
        ..request()
    };

    // Act
    let swing = model::plan(request);

    // Assert
    assert_eq!(swing.map(|(action, _)| action), Some("攻02"));
}

#[test]
fn an_out_of_range_target_waits_for_the_server() {
    // Arrange
    let request = model::SwingRequest {
        target: Some(Vec2::new(400.0, 100.0)),
        ..request()
    };

    // Act
    let swing = model::plan(request);

    // Assert
    assert_eq!(swing, None);
}

#[test]
fn a_busy_mounted_dead_or_cooling_actor_does_not_swing_locally() {
    // Arrange
    let refused = [
        model::SwingRequest {
            idle: false,
            ..request()
        },
        model::SwingRequest {
            mounted: true,
            ..request()
        },
        model::SwingRequest {
            dead: true,
            ..request()
        },
        model::SwingRequest {
            cooled_down: false,
            ..request()
        },
        model::SwingRequest {
            target: None,
            ..request()
        },
    ];

    // Act
    let swings = refused.map(model::plan);

    // Assert
    assert_eq!(swings, [None; 5]);
}

#[test]
fn the_hit_lands_on_the_third_last_frame() {
    // Arrange
    let (frames, frame_ms) = (10, 80);

    // Act
    let due = [559, 560].map(|elapsed| model::hit_due(frames, frame_ms, elapsed));

    // Assert
    assert_eq!(model::hit_frame(frames), 7);
    assert_eq!(due, [false, true]);
}

#[test]
fn hurt_effect_attaches_one_of_the_two_source_effects_to_the_victim() {
    // Arrange
    let victim = xlqy_core::Entity {
        id: "entity/enemy/7".into(),
        kind: "enemy".into(),
        hp: 30,
        x: 320,
        y: 240,
        direction: 3,
        ..Default::default()
    };

    // Act
    let first = effect::hurt_effect(&victim, "map/1", 0, 4);
    let second = effect::hurt_effect(&victim, "map/1", 1, 5);

    // Assert
    assert_eq!(first.kind, xlqy_core::SkillPresentationKind::ActorEffect);
    assert_eq!(first.skill_id, "效果/受伤/001");
    assert_eq!(second.skill_id, "效果/受伤/002");
    assert_eq!(
        (first.actor_id.as_str(), first.actor_x, first.actor_y),
        ("entity/enemy/7", 320, 240)
    );
    assert_ne!(first.cast_id, second.cast_id);
}

#[test]
fn only_monster_victims_receive_the_hurt_effect() {
    // Arrange
    let monster = xlqy_core::Entity {
        kind: "enemy".into(),
        hp: 1,
        ..Default::default()
    };
    let just_killed = xlqy_core::Entity {
        kind: "corpse".into(),
        state: 8,
        ..monster.clone()
    };
    let player = xlqy_core::Entity {
        kind: "player".into(),
        ..monster.clone()
    };

    // Act
    let receives = [&monster, &just_killed, &player].map(effect::receives_hurt_effect);

    // Assert
    assert_eq!(receives, [true, true, false]);
}

#[test]
fn the_exported_hurt_effects_are_declared_with_their_frames() {
    // Arrange
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("skills/manifest.json")).unwrap()).unwrap();

    // Act
    let effects = ["效果/受伤/001", "效果/受伤/002"].map(|id| {
        manifest["actor_effects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|effect| effect["id"] == id)
            .cloned()
            .unwrap_or_default()
    });

    // Assert
    for effect in effects {
        let frames = effect["images"]["fly"]["frames"].as_array().unwrap();
        assert_eq!(frames.len(), 4);
        for frame in frames {
            let url = frame["url"].as_str().unwrap();
            let path = root.join(url.trim_start_matches("/static/"));
            assert!(path.is_file(), "{}", path.display());
        }
    }
}

#[test]
fn a_swing_ends_exactly_at_its_clip_length_despite_float_error() {
    // Arrange: 0.02 + 0.8 rounds above 0.82, so a plain `now >= until` keeps
    // the finished swing visible at phase 800 ms (player_action E2E flake).
    let started = 0.02;
    let until = started + 0.8;
    assert!(0.82 < until);

    // Act
    let finished = model::action_finished(0.82, started, until);

    // Assert
    assert!(finished);
    assert!(!model::action_finished(0.80, started, until));
    assert!(!model::action_finished(10.0, started, f64::INFINITY));
}

fn standing() -> super::quick_skill::QuickSkillState {
    super::quick_skill::QuickSkillState {
        running: false,
        jumping: false,
        casting: false,
        server_route: false,
        mounted: false,
        cooling: false,
        swinging: false,
    }
}

#[test]
fn a_standing_hero_casts_and_opens_the_spell_at_once() {
    // Arrange
    let state = standing();

    // Act
    let press = super::quick_skill::decide(state);

    // Assert
    assert_eq!(press, super::quick_skill::QuickSkillPress::Cast { predict: true });
}

#[test]
fn a_running_hero_stops_at_the_next_point_instead_of_casting() {
    // Arrange
    let state = super::quick_skill::QuickSkillState {
        running: true,
        ..standing()
    };

    // Act
    let press = super::quick_skill::decide(state);

    // Assert
    assert_eq!(press, super::quick_skill::QuickSkillPress::StopThenCast);
}

#[test]
fn a_casting_or_jumping_hero_ignores_the_press() {
    // Arrange
    let casting = super::quick_skill::QuickSkillState {
        casting: true,
        ..standing()
    };
    let jumping = super::quick_skill::QuickSkillState {
        jumping: true,
        ..standing()
    };

    // Act
    let presses = [casting, jumping].map(super::quick_skill::decide);

    // Assert
    assert_eq!(presses, [super::quick_skill::QuickSkillPress::Ignored; 2]);
}

#[test]
fn a_cooling_mounted_or_swinging_cast_waits_for_the_server_pose() {
    // Arrange
    let states = [
        super::quick_skill::QuickSkillState {
            cooling: true,
            ..standing()
        },
        super::quick_skill::QuickSkillState {
            mounted: true,
            ..standing()
        },
        super::quick_skill::QuickSkillState {
            swinging: true,
            ..standing()
        },
    ];

    // Act
    let presses = states.map(super::quick_skill::decide);

    // Assert
    assert_eq!(
        presses,
        [super::quick_skill::QuickSkillPress::Cast { predict: false }; 3]
    );
}

#[test]
fn a_server_owned_route_still_sends_the_cast_without_a_guess() {
    // Arrange
    let state = super::quick_skill::QuickSkillState {
        running: true,
        server_route: true,
        ..standing()
    };

    // Act
    let press = super::quick_skill::decide(state);

    // Assert
    assert_eq!(press, super::quick_skill::QuickSkillPress::Cast { predict: false });
}

#[test]
fn right_click_typed_use_skill_stops_running_walker_instead_of_sending_mid_run() {
    // Arrange: hero is running across multiple waypoints when right-click casts.
    let _serial = crate::runtime::inbox::LOCAL_ACTION_TEST_SERIAL
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let mut walker = crate::movement_sync::Walker::default();
    walker.motion.pos = Vec2::new(1000.0, 1000.0);
    walker.motion.moving = true;
    walker.motion.target = Some(Vec2::new(1064.0, 1000.0));
    walker
        .motion
        .waypoints
        .push(Vec2::new(1128.0, 1000.0));
    let world = crate::ui::WorldSnapshot::default();
    let preparation = crate::preparation_lifecycle::CastPreparation::default();
    let cmd = xlqy_app::ClientCommand::UseSkill {
        skill_id: "道家/剑术/001".into(),
        target_id: "enemy-1".into(),
        target_x: 1120,
        target_y: 1000,
        client_action_id: 0,
    };

    // Act
    let admitted = super::admit_typed(&mut walker, &world, &preparation, &cmd);

    // Assert: first press only shortens path to next waypoint (GameMain.cpp:2296-2298).
    assert!(!admitted);
    assert!(walker.motion.waypoints.is_empty());
}

#[test]
fn right_click_typed_use_skill_while_standing_turns_facing_and_predicts_cast() {
    // Arrange
    let _serial = crate::runtime::inbox::LOCAL_ACTION_TEST_SERIAL
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    *crate::runtime::inbox::CAST_PREDICTION.lock().unwrap() = Default::default();
    let mut walker = crate::movement_sync::Walker::default();
    walker.motion.pos = Vec2::new(1000.0, 1000.0);
    walker.motion.facing = Vec2::new(0.0, 1.0); // initially facing South
    let world = crate::ui::WorldSnapshot::default();
    let preparation = crate::preparation_lifecycle::CastPreparation::default();
    let cmd = xlqy_app::ClientCommand::UseSkill {
        skill_id: "道家/剑术/001".into(),
        target_id: "enemy-1".into(),
        target_x: 1160,
        target_y: 1000, // due East
        client_action_id: 0,
    };

    // Act
    let admitted = super::admit_typed(&mut walker, &world, &preparation, &cmd);

    // Assert: turns East immediately and sets CAST_PREDICTION.requested.
    assert!(admitted);
    assert!(walker.motion.facing.x > 0.5);
    assert!(crate::runtime::inbox::CAST_PREDICTION.lock().unwrap().requested);
}

#[test]
fn right_click_typed_use_skill_is_refused_while_vending() {
    // Arrange
    let _serial = crate::runtime::inbox::LOCAL_ACTION_TEST_SERIAL
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let mut walker = crate::movement_sync::Walker::default();
    let mut world = crate::ui::WorldSnapshot::default();
    world.on_sale = true;
    let preparation = crate::preparation_lifecycle::CastPreparation::default();
    let cmd = xlqy_app::ClientCommand::UseSkill {
        skill_id: "道家/剑术/001".into(),
        target_id: String::new(),
        target_x: 1000,
        target_y: 1000,
        client_action_id: 0,
    };

    // Act / Assert
    assert!(!super::admit_typed(&mut walker, &world, &preparation, &cmd));
}
