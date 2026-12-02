use super::*;
use bevy::prelude::Vec2;
use xlqy_core::ControlTimers;

fn rooted(seconds: i32) -> ControlTimers {
    ControlTimers {
        fixup_seconds: seconds,
        ..ControlTimers::default()
    }
}

fn stunned(seconds: i32) -> ControlTimers {
    ControlTimers {
        faint_seconds: seconds,
        ..ControlTimers::default()
    }
}

fn immune(seconds: i32) -> ControlTimers {
    ControlTimers {
        immunity_seconds: seconds,
        ..ControlTimers::default()
    }
}

fn walker_with(timers: ControlTimers) -> Walker {
    let mut walker = Walker::from(xlqy_movement::Walker {
        last_map: "定身测试地图".into(),
        ..Default::default()
    });
    walker.control.observe(timers, 10.0);
    walker
}

fn running_walker(timers: ControlTimers) -> Walker {
    let mut walker = walker_with(ControlTimers::default());
    walker.pos = Vec2::new(100.0, 100.0);
    walker.target = Some(Vec2::new(164.0, 100.0));
    walker.waypoints = vec![Vec2::new(228.0, 100.0)];
    walker.route_destination = Some(Vec2::new(228.0, 100.0));
    walker.run_active = true;
    walker.moving = true;
    walker.control.observe(timers, 10.0);
    walker
}

#[test]
fn rooted_player_click_to_move_requests_no_path() {
    // Arrange
    let mut walker = walker_with(rooted(3));

    // Act
    crate::request_walk_path(&mut walker, Vec2::new(400.0, 300.0));

    // Assert
    assert!(!walker.path_waiting);
    assert_eq!(walker.route_destination, None);
    assert_eq!(walker.last_navigation_request, None);
    assert!(!walker.run_active);
}

#[test]
fn unlocked_player_click_to_move_requests_a_path() {
    // Arrange
    let mut walker = walker_with(rooted(3));
    walker.control.observe(rooted(3), 13.0);

    // Act
    crate::request_walk_path(&mut walker, Vec2::new(400.0, 300.0));

    // Assert
    assert!(walker.path_waiting);
    assert_eq!(walker.route_destination, Some(Vec2::new(400.0, 300.0)));
}

#[test]
fn root_landing_mid_run_stands_without_moving_the_actor() {
    // Arrange
    let mut walker = running_walker(rooted(3));
    walker.pending = Some(("attack".into(), "npc-1".into(), 0));
    walker.pending_target = Some(Vec2::new(228.0, 100.0));

    // Act
    let interrupted = interrupt_run(&mut walker);

    // Assert
    assert!(interrupted);
    assert_eq!(walker.pos, Vec2::new(100.0, 100.0));
    assert!(!walker.run_active && !walker.moving);
    assert_eq!(walker.target, None);
    assert!(walker.waypoints.is_empty());
    assert_eq!(walker.route_destination, None);
    assert!(walker.pending.is_some(), "m_Object survives DoStand");
}

#[test]
fn free_player_keeps_running() {
    // Arrange
    let mut walker = running_walker(ControlTimers::default());

    // Act
    let interrupted = interrupt_run(&mut walker);

    // Assert
    assert!(!interrupted);
    assert!(walker.run_active);
    assert_eq!(walker.target, Some(Vec2::new(164.0, 100.0)));
}

#[test]
fn expiry_releases_a_retained_entity_approach() {
    // Arrange
    let mut walker = walker_with(stunned(2));
    walker.pending = Some(("attack".into(), "npc-1".into(), 0));
    walker.pending_target = Some(Vec2::new(228.0, 100.0));

    // Act
    let resumed = released(&mut walker, stunned(2), 12.0);

    // Assert
    assert!(resumed);
    assert!(!walker.control.movement_locked());
}

#[test]
fn expiry_without_a_pending_target_resumes_nothing() {
    // Arrange
    let mut walker = walker_with(rooted(1));

    // Act
    let resumed = released(&mut walker, ControlTimers::default(), 10.5);

    // Assert
    assert!(!resumed);
}

#[test]
fn stun_refuses_attacks_skills_and_sitting_but_not_items() {
    // Arrange
    let walker = walker_with(stunned(2));
    let refused = [
        QueuedAction::Routed("attack".into(), "npc-1".into(), 0),
        QueuedAction::Routed("cast".into(), "道家/剑术/001".into(), 0),
        QueuedAction::Routed("quickskill".into(), String::new(), 1),
        QueuedAction::Typed(xlqy_app::ClientCommand::Sit),
        QueuedAction::Typed(xlqy_app::ClientCommand::Attack {
            target_id: "npc-1".into(),
        }),
    ];
    let allowed = QueuedAction::Routed("quickitem".into(), String::new(), 0);

    // Act
    let decisions = refused
        .iter()
        .map(|action| refuses_action(&walker.control, action))
        .collect::<Vec<_>>();

    // Assert
    assert_eq!(decisions, [true; 5]);
    assert!(!refuses_action(&walker.control, &allowed));
}

#[test]
fn immunity_refuses_attacks_and_skills_but_not_sitting_or_items() {
    // Arrange: KmNpc::DoAttack / DoMagic check EFFECT_IMMUNITY; DoSit does not.
    let walker = walker_with(immune(3));
    let refused = [
        QueuedAction::Routed("attack".into(), "npc-1".into(), 0),
        QueuedAction::Routed("cast".into(), "道家/剑术/001".into(), 0),
        QueuedAction::Routed("quickskill".into(), String::new(), 1),
        QueuedAction::Typed(xlqy_app::ClientCommand::Attack {
            target_id: "npc-1".into(),
        }),
        QueuedAction::Typed(xlqy_app::ClientCommand::ForcedAttack { x: 120, y: 80 }),
    ];
    let allowed = [
        QueuedAction::Typed(xlqy_app::ClientCommand::Sit),
        QueuedAction::Routed("quickitem".into(), String::new(), 0),
    ];

    // Act
    let refused_decisions = refused
        .iter()
        .map(|action| refuses_action(&walker.control, action))
        .collect::<Vec<_>>();
    let allowed_decisions = allowed
        .iter()
        .map(|action| refuses_action(&walker.control, action))
        .collect::<Vec<_>>();

    // Assert
    assert_eq!(refused_decisions, [true; 5]);
    assert_eq!(allowed_decisions, [false; 2]);
}

#[test]
fn immunity_expiry_releases_a_retained_attack() {
    // Arrange: immunity holds the swing, not the run.
    let mut walker = walker_with(immune(2));
    walker.pending = Some(("attack".into(), "npc-1".into(), 0));
    walker.pending_target = Some(Vec2::new(228.0, 100.0));

    // Act
    let resumed = released(&mut walker, immune(2), 12.0);

    // Assert
    assert!(resumed);
    assert!(!walker.control.combat_actions_locked());
}

#[test]
fn root_still_allows_attacking_in_place() {
    // Arrange
    let walker = walker_with(rooted(3));
    let attack = QueuedAction::Routed("attack".into(), "npc-1".into(), 0);

    // Act
    let refused = refuses_action(&walker.control, &attack);

    // Assert
    assert!(!refused);
}

#[test]
fn attacks_casts_sitting_and_item_use_are_refused_in_the_air() {
    // Arrange
    let mut clock = xlqy_core::ControlClock::default();
    clock.set_in_flight(true);
    let refused = [
        QueuedAction::Typed(xlqy_app::ClientCommand::Attack {
            target_id: "npc".into(),
        }),
        QueuedAction::Typed(xlqy_app::ClientCommand::UseQuickItem { quick_slot: 0 }),
        QueuedAction::Typed(xlqy_app::ClientCommand::Sit),
        QueuedAction::Routed("quickskill".into(), String::new(), 0),
    ];
    let allowed = QueuedAction::Typed(xlqy_app::ClientCommand::Quit);

    // Act
    let decisions: Vec<bool> = refused
        .iter()
        .map(|action| refuses_action(&clock, action))
        .collect();

    // Assert
    assert_eq!(decisions, [true, true, true, true]);
    assert!(!refuses_action(&clock, &allowed));
}

#[test]
fn landing_lifts_the_in_flight_action_lock() {
    // Arrange
    let mut clock = xlqy_core::ControlClock::default();
    clock.set_in_flight(true);
    clock.set_in_flight(false);
    let attack = QueuedAction::Typed(xlqy_app::ClientCommand::Attack {
        target_id: "npc".into(),
    });

    // Act
    let refused = refuses_action(&clock, &attack);

    // Assert
    assert!(!refused);
}
