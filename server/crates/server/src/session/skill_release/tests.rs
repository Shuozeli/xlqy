#![cfg(test)]

use crate::{
    session,
    skills::SkillCatalogue,
    world::{SharedWorld, World},
};
use std::{collections::HashMap, time::Duration};
use xlqy3_shared::{
    encode::decode_s2c,
    models::{
        EntityState, PendingSkillCast, PlayerState, Profession, S2cMsg, SkillEntry,
        SkillPresentationKind,
    },
};

mod commands;
mod next_cool_parity;

struct Fixture {
    player: PlayerState,
    world: SharedWorld,
    cast: PendingSkillCast,
}

fn fixture() -> Fixture {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let skills = SkillCatalogue::load_required(&root.join("data")).unwrap();
    let template = skills.get_by_id("道家/咒术/001").unwrap();
    let mut player = PlayerState {
        name: "release-tail-test".into(),
        skills: vec![SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        }],
        location: xlqy3_shared::models::PlayerLocation {
            map: "trial".into(),
            x: 100,
            y: 100,
            ..Default::default()
        },
        profile: xlqy3_shared::models::PlayerProfile {
            profession: Profession::Taoist,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 80,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Magic,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 1000,
            mana: 1000,
            thew: 1000,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 1000,
            mana_max: 1000,
            thew_max: 1000,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.quick_skill_ids[1] = template.id.clone();
    let mut world = World::new(
        HashMap::new(),
        skills,
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
    world.simulation_clock.pause().unwrap();
    let now = world.simulation_clock.now();
    let cast = PendingSkillCast {
        skill_id: player.skills[0].skill_id.clone(),
        client_action_id: 11,
        learned_level: 1,
        target_type: 0,
        target_id: String::new(),
        target_x: 100,
        target_y: 100,
        map_id: player.location.map.clone(),
        actor_x: 100,
        actor_y: 100,
        direction: 2,
        geometry_seed: 55,
        ready_at: now,
    };
    Fixture {
        player,
        world: crate::world::share(world),
        cast,
    }
}

async fn release(f: &mut Fixture) -> Vec<S2cMsg> {
    let now = f.world.lease().await.simulation_clock.now();
    let mut bytes = crate::session::Out::new();
    session::release_source_skill(
        f.cast.clone(),
        now,
        &mut f.player,
        &f.world,
        &mut bytes,
        &mut vec![],
        &mut vec![],
    )
    .await
    .unwrap();
    crate::session::outgoing::game_messages(&bytes)
}

#[tokio::test]
async fn effects_and_costs_release_now_but_actor_remains_magic_until_three_source_frames() {
    // Arrange
    let mut f = fixture();
    let now = f.world.lease().await.simulation_clock.now();
    // Act
    let messages = release(&mut f).await;
    // Assert: no delaying effect/cost/cooldown to hide premature actor movement.
    assert!(messages.iter().any(|m| matches!(
        m,
        S2cMsg::SkillPresentation {
            kind: SkillPresentationKind::Released,
            ..
        }
    )));
    assert_eq!(f.player.pools.mana, 986);
    assert_eq!(f.player.skills[0].cooldown_ticks, 150);
    assert_eq!(f.player.actor.entity_state, EntityState::Magic);
    assert_eq!(
        session::next_skill_deadline(&f.player),
        Some(now + Duration::from_millis(240))
    );
}

async fn advance(f: &mut Fixture, milliseconds: u64) -> Vec<u8> {
    f.world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_millis(milliseconds))
        .unwrap();
    let mut visibility = crate::world::SessionVisibility::new(
        &f.player.name,
        &f.player.location.map,
        f.player.location.x,
        f.player.location.y,
        &[],
    );
    let mut bytes = crate::session::Out::new();
    session::advance_skill_deadline(
        "tail-test",
        &mut 0,
        &mut f.player,
        &f.world,
        "",
        &mut bytes,
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap();
    crate::session::outgoing::wire_bytes(&bytes)
}

#[tokio::test]
async fn deadline_keeps_magic_at_239ms_and_stands_at_240ms_without_spending_again() {
    for elapsed in [239, 240, 241] {
        // Arrange
        let mut f = fixture();
        release(&mut f).await;
        f.world
            .lease()
            .await
            .online
            .insert(f.player.name.clone(), f.player.clone());
        // Act
        let messages = advance(&mut f, elapsed).await;
        // Assert
        let expected = if elapsed < 240 {
            EntityState::Magic
        } else {
            EntityState::Stand
        };
        assert_eq!(f.player.actor.entity_state, expected);
        assert_eq!(f.player.cast.skill_release_tail.is_some(), elapsed < 240);
        assert_eq!(
            f.world.lease().await.online[&f.player.name]
                .actor
                .entity_state,
            expected
        );
        assert_eq!(f.player.pools.mana, 986);
        assert_eq!(f.player.skills[0].cooldown_ticks, 150);
        assert_eq!(messages.is_empty(), elapsed < 240);
    }
}

#[tokio::test]
async fn source_run_is_rejected_during_release_but_preparation_still_allows_it() {
    for preparing in [false, true] {
        // Arrange
        let mut f = fixture();
        release(&mut f).await;
        if preparing {
            f.player.cast.skill_release_tail = None;
            f.player.cast.pending_skill_cast = Some(f.cast.clone());
        }
        let speed = crate::movement::authoritative_speed(&f.player);
        // Act
        let accepted =
            crate::movement::begin_run(&mut f.player, speed) == crate::movement::RunStart::Started;
        // Assert
        assert_eq!(accepted, preparing);
        assert_eq!(f.player.motion.move_running, preparing);
    }
}

#[tokio::test]
async fn explicit_source_stand_cancels_release_tail_without_refunding_costs() {
    // Arrange
    let mut f = fixture();
    release(&mut f).await;
    // Act
    session::enter_stand_state(&mut f.player, &f.world, 3).await;
    // Assert
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    assert!(f.player.cast.skill_release_tail.is_none());
    assert_eq!(f.player.pools.mana, 986);
    assert_eq!(f.player.skills[0].cooldown_ticks, 150);
}

#[tokio::test]
async fn stale_release_cannot_resurrect_a_dead_actor_or_override_a_new_map_or_cast() {
    for stale in ["death", "map", "cast", "stand"] {
        // Arrange
        let mut f = fixture();
        release(&mut f).await;
        match stale {
            "death" => {
                f.player.actor.dead = true;
                f.player.actor.entity_state = EntityState::Dead;
            }
            "map" => f.player.location.map = "new-map".into(),
            "cast" => f.player.cast.pending_skill_cast = Some(f.cast.clone()),
            _ => f.player.actor.entity_state = EntityState::Stand,
        }
        let expected = f.player.actor.entity_state;
        let now = f.world.lease().await.simulation_clock.now() + Duration::from_millis(240);
        // Act
        let finished = super::finish_due(&mut f.player, now);
        // Assert
        assert!(!finished);
        assert_eq!(f.player.actor.entity_state, expected);
        assert!(f.player.cast.skill_release_tail.is_none());
        assert_eq!(f.player.cast.pending_skill_cast.is_some(), stale == "cast");
    }
}

#[tokio::test]
async fn old_deadline_cannot_finish_a_newer_release_tail() {
    // Arrange
    let mut f = fixture();
    release(&mut f).await;
    let start = f.world.lease().await.simulation_clock.now();
    super::begin(&mut f.player, start + Duration::from_millis(100));
    // Act
    let finished = super::finish_due(&mut f.player, start + Duration::from_millis(240));
    // Assert
    assert!(!finished);
    assert_eq!(f.player.actor.entity_state, EntityState::Magic);
    assert_eq!(
        f.player.cast.skill_release_tail.unwrap().ends_at,
        start + Duration::from_millis(340)
    );
}

#[tokio::test]
async fn repeated_expiration_is_silent_and_does_not_release_or_charge_twice() {
    // Arrange
    let mut f = fixture();
    release(&mut f).await;
    advance(&mut f, 240).await;
    // Act
    let response = advance(&mut f, 1000).await;
    // Assert
    assert!(response.is_empty());
    assert_eq!(f.player.pools.mana, 986);
    assert_eq!(f.player.skills[0].cooldown_ticks, 150);
    assert!(session::next_skill_deadline(&f.player).is_none());
}

#[tokio::test]
async fn release_tail_is_not_durable_and_does_not_change_skill_cooldown_storage() {
    // Arrange
    let mut f = fixture();
    release(&mut f).await;
    // Act
    let restored: PlayerState =
        serde_json::from_slice(&serde_json::to_vec(&f.player).unwrap()).unwrap();
    // Assert
    assert!(restored.cast.skill_release_tail.is_none());
    assert_eq!(restored.skills[0].cooldown_ticks, 150);
    assert_eq!(restored.pools.mana, 986);
}

#[test]
fn all_six_source_human_cast_actions_use_two_40ms_ticks_per_frame() {
    // Arrange
    let Some(assets) = crate::map_transport::test_assets::optional_assets() else {
        return;
    };
    let path = assets.join("player/manifest.json");
    let source: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    // Act
    let timings = [
        "warrior-male",
        "warrior-female",
        "taoist-male",
        "taoist-female",
        "mage-male",
        "mage-female",
    ]
    .map(|id| source["variants"][id]["actions"]["法术"].clone());
    // Assert
    for timing in timings {
        assert_eq!(timing["interval"], 0);
        assert_eq!(timing["frame_ms"], 80);
        assert_eq!(timing["frames_per_direction"], 10);
    }
}
