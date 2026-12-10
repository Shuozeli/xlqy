use super::*;
use crate::assistant::{self, Config, Intent, Phase, PlayerObservation, Runtime, StopReason};
use crate::{skills::SkillCatalogue, world::World};
use std::collections::HashMap;
use xlqy3_shared::models::{AssistantRuntimePhase, EntityState, PlayerState};

fn fixture() -> (Runtime, PlayerObservation) {
    let world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let mut player = PlayerState {
        name: "保护策略".into(),
        pools: xlqy3_shared::models::PlayerPools {
            life: 10,
            thew: 100,
            mana: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            thew_max: 100,
            mana_max: 100,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..Default::default()
    };
    player.assistant_profile.config.meditation.enabled = true;
    player.assistant_profile.config.meditation.life.enabled = true;
    player
        .assistant_profile
        .config
        .meditation
        .life
        .threshold_percent = 20;
    let observed = assistant::observe_world(&player, &world).player;
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            1,
            0,
            Config {
                activities: vec![],
                attack_skills: vec![],
                support_skills: vec![],
            },
            750,
        )
        .unwrap();
    (runtime, observed)
}

fn callback(runtime: &mut Runtime, player: &PlayerObservation, now: u64) -> Vec<Intent> {
    runtime.medicine_tick(
        now,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    runtime.main_loop_tick(now, player, &[], &[])
}

#[test]
fn actual_main_loop_enters_sitting_then_requests_pose_only_on_next_admitted_callback() {
    // Arrange
    let (mut runtime, actor) = fixture();
    callback(&mut runtime, &actor, 750);
    // Act
    let entry = callback(&mut runtime, &actor, 1750);
    let early = callback(&mut runtime, &actor, 1850);
    let later = callback(&mut runtime, &actor, 2750);
    // Assert
    assert!(entry
        .iter()
        .all(|intent| matches!(intent, Intent::StateChanged { .. })));
    assert!(early.is_empty());
    assert_eq!(runtime.presented_phase(), AssistantRuntimePhase::Meditating);
    assert!(
        matches!(&later[..], [Intent::Protection { token }] if token.commands == [Command::Sit])
    );
}

#[test]
fn escape_takes_priority_over_low_life_and_uses_shared_callback_modulo() {
    // Arrange
    let (mut runtime, mut actor) = fixture();
    actor.protection.escape_config.enabled = true;
    actor.protection.escape_config.blue = true;
    actor.protection.escape.within_700 = [true, true, true, true];
    actor.protection.escape.within_800 = [true; 4];
    callback(&mut runtime, &actor, 750);
    callback(&mut runtime, &actor, 1750); // count 1, entry, no movement
                                          // Act
    let moving = callback(&mut runtime, &actor, 20750); // count 2, not Unix modulo
    actor.protection.escape.within_800 = [false; 4];
    callback(&mut runtime, &actor, 21750); // count 3, retain escaping
    let waiting = runtime.presented_phase();
    let exit = callback(&mut runtime, &actor, 22750); // count 4, exit only
                                                      // Assert
    assert!(
        matches!(&moving[..], [Intent::Protection { token }] if token.commands == [Command::RandomMove])
    );
    assert_eq!(waiting, AssistantRuntimePhase::Escaping);
    assert_eq!(runtime.protection_state, State::Normal);
    assert!(exit
        .iter()
        .all(|intent| matches!(intent, Intent::StateChanged { .. })));
}

#[test]
fn sitting_does_not_reenter_auto_escape_and_navigation_cannot_overwrite_protection_state() {
    // Arrange
    let (mut runtime, mut actor) = fixture();
    runtime.protection_state = State::Sitting;
    runtime.pending_navigation_id = Some(17);
    actor.protection.escape_config.enabled = true;
    actor.protection.escape_config.green = true;
    actor.protection.escape.within_700 = [true; 4];
    // Act
    runtime.navigation_reached(17);
    let intents = runtime.protection_tick(&actor, 4).unwrap();
    // Assert
    assert_eq!(runtime.presented_phase(), AssistantRuntimePhase::Meditating);
    assert!(
        matches!(&intents[..], [Intent::Protection { token }] if token.commands == [Command::Sit])
    );
}

#[test]
fn full_recovery_consumes_callback_without_forcing_stand_or_starting_combat() {
    // Arrange
    let (mut runtime, mut actor) = fixture();
    runtime.protection_state = State::Sitting;
    actor.protection.meditation.pose = assistant::meditation::Pose::Sit;
    actor.protection.meditation.life.current = 100;
    // Act
    let intents = runtime.protection_tick(&actor, 2).unwrap();
    // Assert
    assert_eq!(runtime.protection_state, State::Normal);
    assert!(intents
        .iter()
        .all(|intent| matches!(intent, Intent::StateChanged { .. })));
}

#[test]
fn tokens_are_single_use_and_cannot_survive_a_new_callback_stop_or_config_revision() {
    // Arrange
    let (mut runtime, actor) = fixture();
    runtime.protection_state = State::Sitting;
    let intents = runtime.protection_tick(&actor, 1).unwrap();
    let Intent::Protection { token } = intents.last().unwrap() else {
        panic!("pose")
    };
    let token = token.clone();
    // Act
    let first = runtime.claim_protection_token(&token);
    let duplicate = runtime.claim_protection_token(&token);
    runtime.protection_tick(&actor, 2);
    let delayed = runtime.claim_protection_token(&token);
    runtime.stop(StopReason::UserRequested);
    let stopped = runtime.protection_token_current(&token);
    // Assert
    assert!(first);
    assert!(!duplicate && !delayed && !stopped);
    assert_eq!(runtime.phase, Phase::Idle);
}

#[test]
fn medicine_charm_overrides_sitting_without_resetting_the_shared_clock() {
    // Arrange
    let (mut runtime, actor) = fixture();
    callback(&mut runtime, &actor, 750);
    callback(&mut runtime, &actor, 1750);
    // Act
    runtime.begin_charm_use();
    let output = callback(&mut runtime, &actor, 2750);
    // Assert
    assert_eq!(runtime.protection_state, State::Normal);
    assert!(output.is_empty());
}
