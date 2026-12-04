//! Debug-only source NPC fixture controls and read-only scheduler observations.
//!
//! The explicit AI-step control is synthetic and cannot prove a timer fired.
//! The phase observer instead acknowledges only the ordinary world/session
//! schedulers. All routes are unavailable without `--debug-simulation`.

use super::{debug_control_response, AppState};
use anyhow::{anyhow, ensure, Result};
use axum::{
    extract::{Query, State},
    http::HeaderValue,
    response::IntoResponse,
};
use std::sync::OnceLock;
use tokio::sync::Mutex;
use xlqy3_shared::models::{EntityKind, EntityState, NpcTargetKind};

static STEP_SERIALIZER: OnceLock<Mutex<()>> = OnceLock::new();

#[derive(serde::Deserialize)]
pub(super) struct QueryArgs {
    map: String,
    actor_id: String,
    runner: String,
    x: u16,
    y: u16,
}

#[derive(serde::Deserialize)]
pub(super) struct PositionQuery {
    map: String,
    actor_id: String,
    runner: String,
}

#[derive(serde::Deserialize)]
pub(super) struct ActorStateQuery {
    map: String,
    actor_id: String,
}

#[derive(serde::Deserialize, Default)]
pub(super) struct PhaseQuery {
    runner: Option<String>,
}

fn read_phase(world: &crate::world::World, query: &PhaseQuery) -> Result<Vec<(&'static str, u64)>> {
    ensure!(world.debug_simulation, "phase requires debug simulation");
    let clock = &world.simulation_clock;
    let now = clock.now();
    let sim_ms = clock.unix_time_ms();
    let deadline_ms = |deadline: std::time::Instant| {
        if let Some(delta) = deadline.checked_duration_since(now) {
            sim_ms.saturating_add(delta.as_millis().try_into().unwrap_or(u64::MAX))
        } else {
            sim_ms.saturating_sub(
                now.duration_since(deadline)
                    .as_millis()
                    .try_into()
                    .unwrap_or(u64::MAX),
            )
        }
    };
    let phase = world.debug_world_tick_phase;
    let next_frame = phase
        .next_frame_deadline
        .ok_or_else(|| anyhow!("ordinary world scheduler has not completed its first frame"))?;
    let next_ai = phase
        .next_ai_deadline
        .ok_or_else(|| anyhow!("ordinary world scheduler has no AI deadline"))?;
    let mut headers = vec![
        ("x-xlqy-debug-phase-sim-ms", sim_ms),
        ("x-xlqy-debug-phase-paused", u64::from(clock.is_paused())),
        (
            "x-xlqy-debug-phase-world-frame-count",
            phase.completed_frames,
        ),
        (
            "x-xlqy-debug-phase-natural-ai-pass-count",
            phase.completed_ai_passes,
        ),
        (
            "x-xlqy-debug-phase-world-next-frame-due-ms",
            deadline_ms(next_frame),
        ),
        ("x-xlqy-debug-phase-next-ai-due-ms", deadline_ms(next_ai)),
    ];
    if let Some(runner) = &query.runner {
        ensure!(
            world.online.contains_key(runner),
            "phase runner is not online"
        );
        let (last_ms, counter) = world
            .assistant_runtimes
            .get(runner)
            .map_or((None, 0), |runtime| runtime.debug_main_loop_phase());
        let poll = world
            .debug_assistant_poll_phase
            .get(runner)
            .ok_or_else(|| anyhow!("phase runner session timer is not initialized"))?;
        headers.extend([
            (
                "x-xlqy-debug-phase-mainloop-initialized",
                u64::from(last_ms.is_some()),
            ),
            ("x-xlqy-debug-phase-mainloop-counter", counter),
            (
                "x-xlqy-debug-phase-next-assistant-poll-due-ms",
                deadline_ms(poll.next_deadline),
            ),
        ]);
        if let Some(last_ms) = last_ms {
            headers.extend([
                ("x-xlqy-debug-phase-mainloop-last-ms", last_ms),
                (
                    "x-xlqy-debug-phase-mainloop-next-due-ms",
                    last_ms.saturating_add(1_000),
                ),
            ]);
        }
        if let Some(last_poll_ms) = poll.last_poll_ms {
            headers.push(("x-xlqy-debug-phase-last-assistant-poll-ms", last_poll_ms));
        }
    }
    Ok(headers)
}

/// A read-only 204/header acknowledgement of the ordinary scheduler. Reading
/// this route never runs AI, initializes MainLoop, or advances either clock.
pub(super) async fn phase(
    State(state): State<AppState>,
    Query(query): Query<PhaseQuery>,
) -> impl IntoResponse {
    let snapshot = {
        let world = state.world.lease().await;
        read_phase(&world, &query)
    };
    match snapshot {
        Err(error) => debug_control_response(Err(error)),
        Ok(headers) => {
            let mut response = debug_control_response(Ok(()));
            for (name, value) in headers {
                numeric_header(&mut response, name, value);
            }
            response
        }
    }
}

#[derive(Debug)]
struct ActorStateSnapshot {
    x: u16,
    y: u16,
    state: u8,
    active_ai: bool,
    ai_timer: u32,
    simulation_time_ms: u64,
}

/// A read-only world-lock sample while the ordinary scheduler is running.
/// Unlike `source-npc-position`, this does not require a paused clock: its
/// purpose is to stop the controlled clock promptly on a transient Run pose.
fn read_actor_state(
    world: &crate::world::World,
    query: &ActorStateQuery,
) -> Result<ActorStateSnapshot> {
    ensure!(
        world.debug_simulation,
        "source actor state requires debug simulation"
    );
    ensure!(
        query
            .actor_id
            .starts_with("entity/npc-spawn/debug-combat-showcase/")
            && query.actor_id.ends_with("/000"),
        "source actor state requires a debug showcase actor"
    );
    let actor = world
        .maps
        .get(&query.map)
        .ok_or_else(|| anyhow!("source actor state map is not loaded"))?
        .npcs
        .iter()
        .find(|npc| npc.id == query.actor_id)
        .ok_or_else(|| anyhow!("source actor state id is not present"))?;
    Ok(ActorStateSnapshot {
        x: actor.x,
        y: actor.y,
        state: actor.state as u8,
        active_ai: actor.active_ai,
        ai_timer: actor.ai_timer,
        simulation_time_ms: world.simulation_clock.unix_time_ms(),
    })
}

#[derive(Debug)]
struct PositionSnapshot {
    actor_x: u16,
    actor_y: u16,
    actor_state: u8,
    runner_x: u16,
    runner_y: u16,
    movement_pass_ms: u64,
    simulation_time_ms: u64,
}

fn read_position(world: &crate::world::World, query: &PositionQuery) -> Result<PositionSnapshot> {
    ensure!(
        world.debug_simulation,
        "source actor position requires debug simulation"
    );
    ensure!(
        world.simulation_clock.is_paused(),
        "source actor position requires a paused clock"
    );
    ensure!(
        query
            .actor_id
            .starts_with("entity/npc-spawn/debug-combat-showcase/")
            && query.actor_id.ends_with("/000"),
        "source actor position requires a debug showcase actor"
    );
    let simulation_time_ms = world.simulation_clock.unix_time_ms();
    let map = world
        .maps
        .get(&query.map)
        .ok_or_else(|| anyhow!("source actor position map is not loaded"))?;
    ensure!(
        map.debug_last_npc_movement_pass_ms() >= simulation_time_ms,
        "source actor movement pass has not caught up to controlled time"
    );
    let actor = map
        .npcs
        .iter()
        .find(|npc| npc.id == query.actor_id)
        .ok_or_else(|| anyhow!("source actor position id is not present"))?;
    let runner = world
        .online
        .get(&query.runner)
        .filter(|player| player.map == query.map)
        .ok_or_else(|| anyhow!("source actor position runner is not admitted on this map"))?;
    Ok(PositionSnapshot {
        actor_x: actor.x,
        actor_y: actor.y,
        actor_state: actor.state as u8,
        runner_x: runner.x,
        runner_y: runner.y,
        movement_pass_ms: map.debug_last_npc_movement_pass_ms(),
        simulation_time_ms,
    })
}

fn numeric_header(response: &mut axum::response::Response, name: &'static str, value: u64) {
    response.headers_mut().insert(
        name,
        HeaderValue::from_str(&value.to_string()).expect("decimal value is a valid header"),
    );
}

/// Test-only state observation, not a state setter or a tick trigger. The
/// debug router alone registers it; structured output stays out of JSON.
pub(super) async fn actor_state(
    State(state): State<AppState>,
    Query(query): Query<ActorStateQuery>,
) -> impl IntoResponse {
    let snapshot = {
        let world = state.world.lease().await;
        read_actor_state(&world, &query)
    };
    match snapshot {
        Err(error) => debug_control_response(Err(error)),
        Ok(snapshot) => {
            let mut response = debug_control_response(Ok(()));
            for (name, value) in [
                ("x-xlqy-debug-actor-x", u64::from(snapshot.x)),
                ("x-xlqy-debug-actor-y", u64::from(snapshot.y)),
                ("x-xlqy-debug-actor-state", u64::from(snapshot.state)),
                (
                    "x-xlqy-debug-actor-active-ai",
                    u64::from(snapshot.active_ai),
                ),
                ("x-xlqy-debug-actor-ai-timer", u64::from(snapshot.ai_timer)),
                (
                    "x-xlqy-debug-simulation-time-ms",
                    snapshot.simulation_time_ms,
                ),
            ] {
                numeric_header(&mut response, name, value);
            }
            response
        }
    }
}

/// Atomic, read-only authoritative positions after the real NPC movement pass.
/// The route is installed only under `--debug-simulation`; no JSON is served.
pub(super) async fn position(
    State(state): State<AppState>,
    Query(query): Query<PositionQuery>,
) -> impl IntoResponse {
    let snapshot = {
        let world = state.world.lease().await;
        read_position(&world, &query)
    };
    match snapshot {
        Err(error) => debug_control_response(Err(error)),
        Ok(snapshot) => {
            let mut response = debug_control_response(Ok(()));
            for (name, value) in [
                ("x-xlqy-debug-actor-x", u64::from(snapshot.actor_x)),
                ("x-xlqy-debug-actor-y", u64::from(snapshot.actor_y)),
                ("x-xlqy-debug-actor-state", u64::from(snapshot.actor_state)),
                ("x-xlqy-debug-runner-x", u64::from(snapshot.runner_x)),
                ("x-xlqy-debug-runner-y", u64::from(snapshot.runner_y)),
                ("x-xlqy-debug-movement-pass-ms", snapshot.movement_pass_ms),
                (
                    "x-xlqy-debug-simulation-time-ms",
                    snapshot.simulation_time_ms,
                ),
            ] {
                numeric_header(&mut response, name, value);
            }
            response
        }
    }
}

fn check_before(world: &crate::world::World, query: &QueryArgs) -> Result<(u64, u32)> {
    ensure!(
        world.debug_simulation,
        "source AI step requires debug simulation"
    );
    ensure!(
        world.simulation_clock.is_paused(),
        "source AI step requires a paused clock"
    );
    ensure!(
        query
            .actor_id
            .starts_with("entity/npc-spawn/debug-combat-showcase/")
            && query.actor_id.ends_with("/000"),
        "source AI step requires a debug showcase actor"
    );
    ensure!(
        world.online.contains_key(&query.runner)
            && !world.assistant_navigations.contains_key(&query.runner),
        "runner must be admitted and have no active navigation"
    );
    let map = world
        .maps
        .get(&query.map)
        .ok_or_else(|| anyhow!("source AI step map is not loaded"))?;
    let actor = map
        .npcs
        .iter()
        .find(|npc| npc.id == query.actor_id)
        .ok_or_else(|| anyhow!("source AI step actor is not present"))?;
    ensure!(
        actor.entity_kind == EntityKind::Enemy
            && actor.is_alive()
            && actor.state == EntityState::Stand
            && actor.x == query.x
            && actor.y == query.y
            && actor.active_ai
            && actor.target_kind == NpcTargetKind::Pet
            && actor.ai_timer == 0,
        "source AI step actor is not the first engaged Stand pass at the expected position"
    );
    ensure!(
        map.npcs.iter().any(|pet| {
            pet.entity_kind == EntityKind::Pet
                && pet.owner_name == actor.target_player
                && pet.owned_target_id == actor.id
                && pet.is_alive()
        }),
        "source AI step actor does not target the owner's living equipped pet"
    );
    Ok((world.simulation_clock.unix_time_ms(), actor.ai_timer))
}

fn check_after(world: &crate::world::World, query: &QueryArgs, before: (u64, u32)) -> Result<()> {
    ensure!(
        world.simulation_clock.is_paused(),
        "source AI step unexpectedly resumed time"
    );
    ensure!(
        world.simulation_clock.unix_time_ms() == before.0,
        "source AI step advanced the logical clock"
    );
    let actor = world
        .maps
        .get(&query.map)
        .and_then(|map| map.npcs.iter().find(|npc| npc.id == query.actor_id))
        .ok_or_else(|| anyhow!("source AI step replaced its target actor"))?;
    ensure!(
        actor.x == query.x && actor.y == query.y && actor.ai_timer == before.1 + 1,
        "source AI step did not make exactly one in-place active-AI decision"
    );
    Ok(())
}

pub(super) async fn step(
    State(state): State<AppState>,
    Query(query): Query<QueryArgs>,
) -> impl IntoResponse {
    // Both debug HTTP listeners may serve the same World. Serialize their
    // explicit passes so a second request cannot consume the actor's first
    // AI decision before the first request checks its result.
    let _serial = STEP_SERIALIZER.get_or_init(|| Mutex::new(())).lock().await;
    let before = {
        let world = state.world.lease().await;
        check_before(&world, &query)
    };
    let result = match before {
        Err(error) => Err(error),
        Ok(before) => {
            if let Some(value) = crate::world::tick_once(&state.world).await {
                if let Err(error) = crate::session::commit_global_experience_to_all(
                    &state.world,
                    &state.storage_url,
                    value,
                )
                .await
                {
                    return debug_control_response(Err(error));
                }
            }
            let world = state.world.lease().await;
            check_after(&world, &query, before)
        }
    };
    let passed = result.is_ok();
    let mut response = debug_control_response(result);
    if passed {
        response
            .headers_mut()
            .insert("x-xlqy-debug-source-ai-pass", HeaderValue::from_static("1"));
        response.headers_mut().insert(
            "x-xlqy-debug-source-ai-clock-advanced-ms",
            HeaderValue::from_static("0"),
        );
        response.headers_mut().insert(
            "x-xlqy-debug-source-ai-natural-timer-proof",
            HeaderValue::from_static("false"),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::{
        check_before, read_actor_state, read_phase, read_position, ActorStateQuery, PhaseQuery,
        PositionQuery, QueryArgs,
    };
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };

    use tower::ServiceExt;

    fn empty_world() -> crate::world::World {
        crate::world::World::new(
            std::collections::HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        )
    }

    fn query() -> QueryArgs {
        QueryArgs {
            map: "test".into(),
            actor_id: "entity/npc-spawn/debug-combat-showcase/蓝灵兽/000".into(),
            runner: "VacRun".into(),
            x: 9120,
            y: 9328,
        }
    }

    fn world_with_map() -> crate::world::SharedWorld {
        let mut world = empty_world();
        world
            .maps
            .insert("test".into(), crate::world::MapInstance::new("test".into()));
        crate::world::share(world)
    }

    #[test]
    fn production_world_rejects_scheduler_phase_observation() {
        // Arrange
        let world = empty_world();

        // Act
        let error = read_phase(&world, &PhaseQuery::default()).unwrap_err();

        // Assert
        assert!(error.to_string().contains("requires debug simulation"));
    }

    #[test]
    fn session_phase_observation_preserves_uninitialized_mainloop_and_poll_deadline() {
        // Arrange
        let mut world = empty_world();
        world.debug_simulation = true;
        world.simulation_clock =
            engine_clock::controlled_clock_start_paused(Some(1_000_920));
        let now = world.simulation_clock.now();
        world.debug_world_tick_phase = crate::world::DebugWorldTickPhase {
            completed_frames: 24,
            completed_ai_passes: 1,
            next_frame_deadline: Some(now + std::time::Duration::from_millis(40)),
            next_ai_deadline: Some(now + std::time::Duration::from_millis(80)),
            ..Default::default()
        };
        let runner = "VacRun".to_owned();
        world
            .online
            .insert(runner.clone(), xlqy3_shared::models::PlayerState::default());
        world
            .assistant_runtimes
            .insert(runner.clone(), crate::assistant::Runtime::default());
        world.debug_assistant_poll_phase.insert(
            runner.clone(),
            crate::world::DebugAssistantPollPhase {
                session_token: "test-session".into(),
                last_poll_ms: None,
                next_deadline: now + std::time::Duration::from_millis(100),
            },
        );

        // Act
        let headers = read_phase(
            &world,
            &PhaseQuery {
                runner: Some(runner.clone()),
            },
        )
        .unwrap();

        // Assert
        assert!(headers.contains(&("x-xlqy-debug-phase-mainloop-initialized", 0)));
        assert!(headers.contains(&("x-xlqy-debug-phase-mainloop-counter", 0)));
        assert!(headers.contains(&("x-xlqy-debug-phase-next-assistant-poll-due-ms", 1_001_020)));
        assert!(!headers
            .iter()
            .any(|(name, _)| *name == "x-xlqy-debug-phase-last-assistant-poll-ms"));
        assert_eq!(
            world.assistant_runtimes[&runner].debug_main_loop_phase(),
            (None, 0)
        );
    }

    #[tokio::test]
    async fn natural_phase_acknowledges_only_completed_ordinary_scheduler_frames() {
        // Arrange
        let world = world_with_map();
        let clock = engine_clock::controlled_clock_start_paused(Some(1_000_000));
        {
            let mut world = world.lease().await;
            world.debug_simulation = true;
            world.simulation_clock = clock.clone();
        }
        let scheduler = tokio::spawn(crate::world::tick_loop(
            world.clone(),
            String::new(),
            crate::session::tick_hooks(),
        ));
        let wait_for_frames = |expected| {
            let world = world.clone();
            async move {
                tokio::time::timeout(std::time::Duration::from_secs(2), async {
                    loop {
                        if world.lease().await.debug_world_tick_phase.completed_frames >= expected {
                            break;
                        }
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();
            }
        };
        wait_for_frames(1).await;

        // Act: advance controlled time; never invoke a synthetic AI pass.
        clock
            .advance(std::time::Duration::from_millis(920))
            .unwrap();
        wait_for_frames(24).await;
        let before_ai = read_phase(&*world.lease().await, &PhaseQuery::default()).unwrap();
        clock.advance(std::time::Duration::from_millis(80)).unwrap();
        wait_for_frames(26).await;
        let after_ai = read_phase(&*world.lease().await, &PhaseQuery::default()).unwrap();
        crate::world::tick_once(&world).await;
        let after_direct = read_phase(&*world.lease().await, &PhaseQuery::default()).unwrap();
        scheduler.abort();

        // Assert: 25 ordinary 40 ms frames separate natural 1 Hz AI passes;
        // direct tick_once cannot manufacture a natural-pass acknowledgement.
        let value = |headers: &Vec<(&str, u64)>, name: &str| {
            headers.iter().find(|(key, _)| *key == name).unwrap().1
        };
        assert_eq!(value(&before_ai, "x-xlqy-debug-phase-sim-ms"), 1_000_920);
        assert_eq!(
            value(&before_ai, "x-xlqy-debug-phase-world-frame-count"),
            24
        );
        assert_eq!(
            value(&before_ai, "x-xlqy-debug-phase-natural-ai-pass-count"),
            1
        );
        assert_eq!(
            value(&before_ai, "x-xlqy-debug-phase-next-ai-due-ms"),
            1_001_000
        );
        assert_eq!(value(&after_ai, "x-xlqy-debug-phase-world-frame-count"), 26);
        assert_eq!(
            value(&after_ai, "x-xlqy-debug-phase-natural-ai-pass-count"),
            2
        );
        assert_eq!(after_ai, after_direct);
    }

    #[tokio::test]
    async fn production_router_does_not_register_scheduler_phase() {
        // Arrange
        let router = super::super::app(world_with_map(), String::new(), false).unwrap();
        let request = Request::builder()
            .uri("/debug/simulation/phase")
            .body(Body::empty())
            .unwrap();

        // Act
        let response = router.oneshot(request).await.unwrap();

        // Assert
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn scheduler_phase_uses_empty_204_numeric_headers_without_json() {
        // Arrange
        let world = world_with_map();
        {
            let mut world = world.lease().await;
            world.debug_simulation = true;
            world.simulation_clock =
                engine_clock::controlled_clock_start_paused(Some(1_000_000));
            let now = world.simulation_clock.now();
            world.debug_world_tick_phase = crate::world::DebugWorldTickPhase {
                completed_frames: 1,
                completed_ai_passes: 1,
                next_frame_deadline: Some(now + std::time::Duration::from_millis(40)),
                next_ai_deadline: Some(now + std::time::Duration::from_secs(1)),
                ..Default::default()
            };
        }
        let router = super::super::app(world, String::new(), true).unwrap();
        let request = Request::builder()
            .uri("/debug/simulation/phase")
            .body(Body::empty())
            .unwrap();

        // Act
        let response = router.oneshot(request).await.unwrap();

        // Assert
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(response.headers()["x-xlqy-debug-phase-sim-ms"], "1000000");
        assert_eq!(
            response.headers()["x-xlqy-debug-phase-next-ai-due-ms"],
            "1001000"
        );
        assert_eq!(
            response.headers()[axum::http::header::CONTENT_TYPE],
            "text/plain; charset=utf-8"
        );
        assert!(axum::body::to_bytes(response.into_body(), 1)
            .await
            .unwrap()
            .is_empty());
    }

    #[test]
    fn production_world_rejects_debug_source_ai_step() {
        // Arrange
        let world = empty_world();

        // Act
        let error = check_before(&world, &query()).unwrap_err();

        // Assert
        assert!(error.to_string().contains("requires debug simulation"));
    }

    #[test]
    fn debug_source_ai_step_requires_paused_simulation_clock() {
        // Arrange
        let mut world = empty_world();
        world.debug_simulation = true;

        // Act
        let error = check_before(&world, &query()).unwrap_err();

        // Assert
        assert!(error.to_string().contains("requires a paused clock"));
    }

    #[test]
    fn production_world_rejects_authoritative_source_position() {
        // Arrange
        let world = empty_world();
        let query = PositionQuery {
            map: "test".into(),
            actor_id: query().actor_id,
            runner: "VacRun".into(),
        };

        // Act
        let error = read_position(&world, &query).unwrap_err();

        // Assert
        assert!(error.to_string().contains("requires debug simulation"));
    }

    #[test]
    fn production_world_rejects_live_source_actor_state() {
        // Arrange
        let world = empty_world();
        let query = ActorStateQuery {
            map: "test".into(),
            actor_id: query().actor_id,
        };

        // Act
        let error = read_actor_state(&world, &query).unwrap_err();

        // Assert
        assert!(error.to_string().contains("requires debug simulation"));
    }

    #[test]
    fn live_source_actor_state_rejects_non_showcase_identity() {
        // Arrange
        let mut world = empty_world();
        world.debug_simulation = true;
        let query = ActorStateQuery {
            map: "test".into(),
            actor_id: "entity/npc-spawn/ordinary-monster/000".into(),
        };

        // Act
        let error = read_actor_state(&world, &query).unwrap_err();

        // Assert
        assert!(error
            .to_string()
            .contains("requires a debug showcase actor"));
    }

    #[tokio::test]
    async fn one_second_ai_tick_does_not_mark_npc_movement_pass() {
        // Arrange
        let world = world_with_map();

        // Act: source decision tick changes its own motion reference time.
        crate::world::tick_once(&world).await;

        // Assert: it did not run the 40 ms NPC motion scheduler.
        let world = world.lease().await;
        assert_eq!(world.maps["test"].debug_last_npc_movement_pass_ms(), 0);
    }

    #[tokio::test]
    async fn npc_movement_pass_marks_its_own_completion() {
        // Arrange
        let world = world_with_map();

        // Act
        crate::world::tick_npc_movement(&world).await;

        // Assert
        let world = world.lease().await;
        assert!(world.maps["test"].debug_last_npc_movement_pass_ms() > 0);
    }

    #[tokio::test]
    async fn production_router_does_not_register_source_ai_step() {
        // Arrange
        let router = super::super::app(world_with_map(), String::new(), false).unwrap();
        let request = Request::builder()
            .method("POST")
            .uri("/debug/simulation/source-npc-ai-step")
            .body(Body::empty())
            .unwrap();

        // Act
        let response = router.oneshot(request).await.unwrap();

        // Assert
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn production_router_does_not_register_source_position() {
        // Arrange
        let router = super::super::app(world_with_map(), String::new(), false).unwrap();
        let request = Request::builder()
            .uri("/debug/simulation/source-npc-position")
            .body(Body::empty())
            .unwrap();

        // Act
        let response = router.oneshot(request).await.unwrap();

        // Assert
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn production_router_does_not_register_live_source_actor_state() {
        // Arrange
        let router = super::super::app(world_with_map(), String::new(), false).unwrap();
        let request = Request::builder()
            .uri("/debug/simulation/source-npc-ai-state")
            .body(Body::empty())
            .unwrap();

        // Act
        let response = router.oneshot(request).await.unwrap();

        // Assert
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn debug_router_registers_read_only_actor_state_without_json() {
        // Arrange: the route exists only in a debug router; the empty world
        // itself still rejects access before any actor can be exposed.
        let router = super::super::app(world_with_map(), String::new(), true).unwrap();
        let request = Request::builder()
            .uri("/debug/simulation/source-npc-ai-state?map=test&actor_id=entity%2Fnpc-spawn%2Fdebug-combat-showcase%2Fblue%2F000")
            .body(Body::empty())
            .unwrap();

        // Act
        let response = router.oneshot(request).await.unwrap();

        // Assert
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(
            response.headers()[axum::http::header::CONTENT_TYPE],
            "text/plain; charset=utf-8"
        );
    }
}
