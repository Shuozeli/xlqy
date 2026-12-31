//! Source `Assistant.cpp` exchange-helper runtime (`emSwapItem`).
//!
//! The browser can select only one of three closed kinds.  This module owns
//! the original item names, Hangzhou coordinates and server script paths.

use crate::session::Outgoing;
pub(crate) use crate::world::assistant_exchange::Runtime;
use crate::{
    assistant::{
        self,
        walks::{PlannedWalk, WalkFor},
        NavigationExecution,
    },
    session::assistant_cast::{CommandPort, SessionPort},
    session::assistant_motion,
    world::World,
};
mod mount;

use xlqy3_shared::models::{AssistantExchangeKind, C2sMsg, EntityState, PlayerState, S2cMsg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spec {
    pub(crate) item_name: &'static str,
    pub(crate) destination: (u16, u16),
    pub(crate) script_id: &'static str,
    pub(crate) exhausted_text: &'static str,
}

pub(crate) const fn spec(kind: AssistantExchangeKind) -> Spec {
    match kind {
        AssistantExchangeKind::ImmortalDew => Spec {
            item_name: "谪仙露",
            destination: (102 * 128, 161 * 64),
            script_id: xlqy3_shared::tr!("task\\活动\\寿星的奖励.txt"),
            exhausted_text: xlqy3_shared::tr!("谪仙露已经兑换完毕!"),
        },
        AssistantExchangeKind::DemonSoul => Spec {
            item_name: "魔魄",
            destination: (131 * 128, 142 * 64),
            script_id: xlqy3_shared::tr!("task\\宝洞\\魔魄奖励.txt"),
            exhausted_text: xlqy3_shared::tr!("魔魄已经兑换完毕!"),
        },
        AssistantExchangeKind::TrialStone => Spec {
            item_name: "试炼石",
            destination: (88 * 128, 159 * 64),
            script_id: xlqy3_shared::tr!("task\\活动\\试炼石随机.txt"),
            exhausted_text: xlqy3_shared::tr!("试炼石已经兑换完毕!"),
        },
    }
}

pub(crate) fn has_source_item(player: &PlayerState, name: &str) -> bool {
    player
        .inventory
        .bag
        .iter()
        .chain(player.inventory.quick.iter())
        .flatten()
        .any(|item| item.name == name && item.quantity > 0)
}

pub(crate) fn at_exchange_point(player: &PlayerState, destination: (u16, u16)) -> bool {
    player.x.abs_diff(destination.0) < 200 && player.y.abs_diff(destination.1) < 100
}

fn finish(world: &mut World, player: &PlayerState, now_ms: u64) -> Option<S2cMsg> {
    world.assistant_exchanges.remove(&player.name)?;
    let runtime = world.assistant_runtimes.get_mut(&player.name)?;
    runtime.finish_exchange().then(|| {
        assistant::state_changed(
            runtime,
            &player.assistant_profile,
            xlqy3_shared::models::AssistantRuntimeStopReason::None,
            now_ms,
        )
    })
}

/// Start replaces the source assistant's current state with `emSwapItem`.
/// Stop removes only the exchange state; the already-issued DoRun continues,
/// matching Button6Click in the selected client.
#[cfg(test)]
pub(super) async fn command(
    player: &PlayerState,
    world: &crate::world::SharedWorld,
    kind: AssistantExchangeKind,
    running: bool,
    now_ms: u64,
) -> Vec<S2cMsg> {
    crate::session::world_job::on_world(world, |job_world| {
        command_in(player, &mut *job_world, kind, running, now_ms)
    })
    .await
}

/// [`command`] on the world itself (inside a world job).
pub(super) fn command_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    kind: AssistantExchangeKind,
    running: bool,
    now_ms: u64,
) -> Vec<S2cMsg> {
    if !running {
        return finish(&mut *world, player, now_ms).into_iter().collect();
    }
    // Assistant.cpp::Button5Click unconditionally records m_Running=true
    // and emSwapItem, unlike Run() which checks NPC_DIE. MainLoop itself
    // returns while dead; the first live callback resumes this selection.

    let selected = spec(kind);
    let nearby_source_npc = world.maps.get(&player.map).is_some_and(|map| {
        map.npcs.iter().any(|npc| {
            npc.template.name == "藏仙"
                && npc.state != EntityState::Dead
                && npc.x.abs_diff(player.x) < 256
                && npc.y.abs_diff(player.y) < 128
        })
    });
    tracing::debug!(
        player = %player.name,
        ?kind,
        map = %player.map,
        x = player.x,
        y = player.y,
        item_use_cooldown = player.effects.item_use_cooldown,
        has_item = has_source_item(player, selected.item_name),
        at_point = at_exchange_point(player, selected.destination),
        nearby_source_npc,
        dialogue_active = world.task_dialogues.contains_key(&player.name),
        "starting assistant exchange"
    );

    let mut messages = Vec::new();
    let run_id = world
        .assistant_runtimes
        .get(&player.name)
        .filter(|runtime| runtime.phase != assistant::Phase::Idle)
        .map(|runtime| runtime.run_id)
        .unwrap_or_else(|| {
            world.next_assistant_run_id = world.next_assistant_run_id.saturating_add(1).max(1);
            world.next_assistant_run_id
        });
    // Button5Click changes only m_Running/emSwapItem. While NPC_RUN, the old
    // physical path remains intact until a later AutoMove/DoRun is consumed at
    // a source waypoint; it is not stopped at the button press.
    let retain_running_route = world
        .assistant_navigations
        .get(&player.name)
        .is_some_and(|route| {
            player.move_running
                && matches!(
                    player.entity_state,
                    EntityState::Run | EntityState::MountedRun
                )
                && route.map_id == player.map
                && route.run_id == run_id
        });
    if !retain_running_route {
        if let Some(navigation) = world.assistant_navigations.remove(&player.name) {
            messages.push(assistant::motion_stopped(
                &navigation,
                player,
                now_ms,
                xlqy3_shared::models::MotionStopReason::Replanned,
            ));
        }
    }
    let assistant = world
        .assistant_runtimes
        .entry(player.name.clone())
        .or_default();
    assistant.enter_exchange(run_id, now_ms);
    messages.push(assistant::state_changed(
        assistant,
        &player.assistant_profile,
        xlqy3_shared::models::AssistantRuntimeStopReason::None,
        now_ms,
    ));
    let mut exchange = Runtime::new(kind, run_id);
    if retain_running_route {
        let route = world
            .assistant_navigations
            .get_mut(&player.name)
            .expect("retained source Run");
        // The old ActorMotionTrack still has this route's original revision.
        // Keep its transport identity so the next Run reaffirm reaches peers.
        exchange.revision = route.runtime_revision;
        exchange.next_navigation_id = route.navigation_id;
        exchange.pending_navigation_id = Some(route.navigation_id);
        route.target_entity_id.clear();
        route.fixed_destination = route
            .fixed_destination
            .or_else(|| route.waypoints.last().copied());
        // Before the next MainLoop, the old NPC_RUN path has not received an
        // exchange DoRun. Its former assistant chase range cannot stop it.
        route.desired_range_x = 0;
        route.desired_range_y = 0;
        route.desired_distance = None;
    }
    world
        .assistant_exchanges
        .insert(player.name.clone(), exchange);
    messages
}

/// Source MainLoop/AutoSwapItem runs before KmNpc::OnRun on the same timer
/// frame. For a retained NPC_RUN path, emit its DoRun reaffirm and defer the
/// exchange destination *before* advancing that frame's waypoint cursor.
/// Returns true when this callback already performed its one exchange action.
pub(super) fn before_navigation_callback_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    now_ms: u64,
) -> bool {
    let Some(exchange) = world.assistant_exchanges.get(&player.name).cloned() else {
        return false;
    };
    let selected = spec(exchange.kind);
    if player.dead
        || player.map != "杭州城"
        || !has_source_item(player, selected.item_name)
        || at_exchange_point(player, selected.destination)
        || world.task_dialogues.contains_key(&player.name)
        || !assistant_motion::source_run_eligible(player, &world)
    {
        return false;
    }
    let Some(route) = world.assistant_navigations.get_mut(&player.name) else {
        return false;
    };
    if route.run_id != exchange.run_id
        || route.runtime_revision != exchange.revision
        || Some(route.navigation_id) != exchange.pending_navigation_id
        || route.map_id != player.map
    {
        return false;
    }
    route.target_entity_id.clear();
    route.fixed_destination = route
        .fixed_destination
        .or_else(|| route.waypoints.last().copied());
    route.desired_range_x = 199;
    route.desired_range_y = 99;
    route.desired_distance = None;
    route.pending_destination =
        (selected.destination != route.route_destination).then_some(selected.destination);
    let affirmed = assistant_motion::reaffirm_existing_run(
        player,
        &mut *world,
        exchange.run_id,
        exchange.revision,
        exchange.pending_navigation_id.expect("retained route ID"),
        selected.destination,
        now_ms,
    );
    world.ask_next_walk(player);
    affirmed
}

fn system_text(text: &str) -> S2cMsg {
    xlqy3_shared::chat_channel::assistant_line(text)
}

/// Run one source MainLoop exchange callback.  `Some(script)` means the caller
/// must execute that exact server script inside the ordinary authenticated
/// task transaction before returning to the socket loop.
pub(super) async fn tick(
    port: &mut SessionPort<'_>,
    now_ms: u64,
) -> anyhow::Result<Option<&'static str>> {
    let selection = {
        let mut world = port.world.lease().await;
        let navigation_owner = world
            .assistant_navigations
            .get(&port.player.name)
            .map(|navigation| (navigation.run_id, navigation.runtime_revision));
        let Some(runtime) = world.assistant_exchanges.get_mut(&port.player.name) else {
            return Ok(None);
        };
        if runtime.pending_navigation_id.is_some()
            && navigation_owner != Some((runtime.run_id, runtime.revision))
        {
            runtime.pending_navigation_id = None;
        }
        (
            runtime.kind,
            runtime.run_id,
            runtime.revision,
            runtime.pending_navigation_id,
        )
    };
    let selected = spec(selection.0);

    if port.player.map != "杭州城" {
        let state = finish(&mut *port.world.lease().await, port.player, now_ms);
        if let Some(state) = state {
            port.response.push(Outgoing::Message(state));
        }
        port.response
            .push(Outgoing::Message(system_text(xlqy3_shared::tr!(
                "回到杭州城才可以兑换!"
            ))));
        return Ok(None);
    }
    let done = match selection.0 {
        _ if !has_source_item(port.player, selected.item_name) => {
            Some(selected.exhausted_text.to_string())
        }
        AssistantExchangeKind::DemonSoul => {
            crate::task_ir::soul_exp::day_is_used_up(port.player)
        }
        _ => None,
    };
    if let Some(done) = done {
        let state = finish(&mut *port.world.lease().await, port.player, now_ms);
        if let Some(state) = state {
            port.response.push(Outgoing::Message(state));
        }
        port.response.push(Outgoing::Message(system_text(&done)));
        return Ok(None);
    }
    if port
        .world
        .lease()
        .await
        .task_dialogues
        .contains_key(&port.player.name)
    {
        return Ok(None);
    }
    if at_exchange_point(port.player, selected.destination) {
        tracing::debug!(
            player = %port.player.name,
            script = selected.script_id,
            now_ms,
            "assistant exchange source script attempt"
        );
        return Ok(Some(selected.script_id));
    }
    let walk = WalkFor::Exchange {
        run_id: selection.1,
        revision: selection.2,
    };
    if selection.3.is_some() || port.world.open().plans_walk(&port.player.name, &walk) {
        return Ok(None);
    }
    // Source AutoMove: AutoMount before DoRun.
    mount::auto_mount(port).await?;

    // Step one: ask a worker for the route.
    let planned = port
        .world
        .lease()
        .await
        .plan_walk(port.player, walk, selected.destination);
    if let Some(planned) = planned {
        set_out(port, (selection.1, selection.2), planned, now_ms).await?;
    }
    Ok(None)
}

/// Step two: the route is planned, or could not be.
pub(super) async fn set_out(
    port: &mut SessionPort<'_>,
    owner: (u64, u64),
    planned: PlannedWalk,
    now_ms: u64,
) -> anyhow::Result<()> {
    let destination = planned.question.to;
    let still_wanted = port
        .world
        .open()
        .assistant_exchanges
        .get(&port.player.name)
        .is_some_and(|runtime| {
            (runtime.run_id, runtime.revision) == owner
                && runtime.pending_navigation_id.is_none()
                && spec(runtime.kind).destination == destination
        });
    if !still_wanted || port.player.dead || !assistant_motion::starts_here(port, &planned) {
        return Ok(());
    }
    // Without an answer the next callback asks again.
    let Ok(path) = planned.answer else {
        return Ok(());
    };
    let Some(path) = path else {
        // Assistant.cpp::AutoSwapItem still returns false after AutoMove;
        // KmNpc::DoRun may fail FindPath without stopping emSwapItem. The
        // next admitted MainLoop callback repeats this movement attempt.
        tracing::debug!(
            player = %port.player.name,
            ?destination,
            "assistant exchange path unavailable; retrying on next source callback"
        );
        // AutoMove: DoRun did not start, so GetDownMount.
        mount::get_down_mount(port).await?;
        return Ok(());
    };
    let (execution, plan) = {
        let mut world = port.world.lease().await;
        let movement_id = assistant_motion::next_movement_id(&mut world);
        let runtime = world
            .assistant_exchanges
            .get_mut(&port.player.name)
            .expect("exchange remained active while planning");
        runtime.next_navigation_id = runtime.next_navigation_id.saturating_add(1).max(1);
        let navigation_id = runtime.next_navigation_id;
        runtime.pending_navigation_id = Some(navigation_id);
        let speed = u16::from(crate::movement::authoritative_speed(port.player));
        let direction = crate::movement::source_direction_from_vector(
            i32::from(path.waypoints[0].0) - i32::from(port.player.x),
            i32::from(path.waypoints[0].1) - i32::from(port.player.y),
        );
        let execution = NavigationExecution {
            movement_id,
            reaffirm_seq: 0,
            navigation_id,
            run_id: owner.0,
            runtime_revision: owner.1,
            map_id: port.player.map.clone(),
            target_entity_id: String::new(),
            route_destination: destination,
            pending_destination: None,
            fixed_destination: Some(destination),
            desired_range_x: 199,
            desired_range_y: 99,
            desired_distance: None,
            waypoints: path.waypoints.clone(),
            waypoint_index: 0,
            last_accepted_checkpoint: (port.player.x, port.player.y),
            last_advanced_at_ms: now_ms,
            speed,
            presentation_replan: None,
            next_route: None,
        };
        let plan = S2cMsg::ActorMotionPlan {
            plan: xlqy3_shared::models::ActorMotionPlan {
                movement_id,
                actor_id: crate::world::player_entity_id(&port.player.name),
                map_id: port.player.map.clone(),
                server_started_at_ms: now_ms,
                from: xlqy3_shared::models::MovePoint {
                    x: port.player.x,
                    y: port.player.y,
                },
                waypoints: path
                    .waypoints
                    .into_iter()
                    .map(|(x, y)| xlqy3_shared::models::MovePoint { x, y })
                    .collect(),
                speed,
                direction,
                mounted: port.player.is_mounted(),
                source: xlqy3_shared::models::MotionPlanSource::Assistant,
                run_id: owner.0,
                assistant_runtime_revision: owner.1,
                requested_destination: Some(xlqy3_shared::models::MovePoint {
                    x: destination.0,
                    y: destination.1,
                }),
            },
        };
        (execution, plan)
    };
    let Some(&(dest_x, dest_y)) = execution.waypoints.last() else {
        return Ok(());
    };
    CommandPort::execute(
        port,
        C2sMsg::Run {
            x: port.player.x,
            y: port.player.y,
            dest_x,
            dest_y,
            speed: crate::movement::authoritative_speed(port.player),
        },
    )
    .await?;
    if port.player.move_running
        && matches!(
            port.player.entity_state,
            EntityState::Run | EntityState::MountedRun
        )
    {
        port.world
            .lease()
            .await
            .assistant_navigations
            .insert(port.player.name.clone(), execution);
        port.response.push(Outgoing::Message(plan));
    } else {
        if let Some(runtime) = port
            .world
            .lease()
            .await
            .assistant_exchanges
            .get_mut(&port.player.name)
        {
            runtime.pending_navigation_id = None;
        }
        // AutoMove: the run did not start (arrived or refused), so
        // GetDownMount.
        mount::get_down_mount(port).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{SessionVisibility, World};
    use std::{path::Path, time::Duration};
    use xlqy3_shared::models::ItemSlot;

    fn production_world() -> World {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let templates = crate::world::load_npc_templates(&data).expect("NPC templates");
        let skills = crate::skills::SkillCatalogue::load(&data);
        let passability = crate::passability::PassabilityMap::load(&data);
        let mounts = crate::mounts::MountCatalogue::load(&data).expect("mounts");
        let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
        let task_objectives =
            crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)
                .expect("task objectives");
        let items = crate::items::ItemCatalogue::load(&data).expect("items");
        let mut runtime = World::new(templates, skills, passability, mounts);
        runtime.data_mut().task_ir = Some(task_ir);
        runtime.data_mut().task_objectives = task_objectives;
        runtime.data_mut().source_portals =
            crate::teleport::SourcePortalCatalogue::load(&data).expect("source maps");
        runtime.data_mut().items = items;
        crate::world::load_and_spawn_all_maps(&mut runtime, &data).expect("source NPCs");
        runtime.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
        runtime.simulation_clock.pause().expect("pause clock");
        runtime
    }

    fn decoded_messages(bytes: &crate::session::Out) -> Vec<S2cMsg> {
        crate::session::outgoing::game_messages(bytes)
    }

    async fn tick_session(
        session_id: &str,
        revision: &mut i64,
        player: &mut PlayerState,
        world: &crate::world::SharedWorld,
        visibility: &mut SessionVisibility,
        advance_ms: u64,
    ) -> Vec<S2cMsg> {
        if advance_ms > 0 {
            world
                .lease()
                .await
                .simulation_clock
                .advance(Duration::from_millis(advance_ms))
                .expect("advance exchange clock");
        }
        let mut bytes = crate::session::Out::new();
        crate::session::handle_assistant_tick(
            session_id,
            revision,
            player,
            world,
            "invalid://native-world-without-storage",
            &mut bytes,
            &mut None,
            visibility,
        )
        .await
        .expect("exchange session tick");
        decoded_messages(&bytes)
    }

    #[tokio::test]
    async fn exchange_consumes_two_items_only_on_two_admitted_source_callbacks() {
        // Arrange: the source MainLoop is a one-second callback. Keep the actor
        // at the exact exchange point so navigation cannot mask a premature
        // script dispatch, and make two source items available.
        let kind = AssistantExchangeKind::DemonSoul;
        let selected = spec(kind);
        let runtime = production_world();
        let mut player = PlayerState {
            name: "魔魄兑换回调节奏测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(
            runtime
                .data
                .items
                .new_slot(selected.item_name, 2)
                .expect("two source exchange items"),
        );
        player.inventory.normalize_source_item_order();
        crate::effects::tick_player_effects(&mut player, &runtime.data.skills, 30);
        let world = crate::world::share(runtime);
        let session_id = "assistant-exchange-source-callback-cadence";
        crate::session::register_online_player(&world, session_id, &player)
            .await
            .expect("register player");
        command(&player, &world, kind, true, 1_000_000).await;
        let mut revision = 0;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        let quantity = |player: &PlayerState| {
            player
                .inventory
                .bag
                .iter()
                .chain(player.inventory.quick.iter())
                .flatten()
                .filter(|item| item.name == selected.item_name)
                .map(|item| u32::from(item.quantity))
                .sum::<u32>()
        };

        // Act / Assert: initializing the clock and the intervening 100 ms
        // session tick must not dispatch the exchange script.
        let initial = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            0,
        )
        .await;
        assert_eq!(quantity(&player), 2);
        assert!(initial.is_empty());
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            100,
        )
        .await;
        assert_eq!(quantity(&player), 2);

        // Act / Assert: the first admitted MainLoop consumes exactly one.
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            900,
        )
        .await;
        assert_eq!(quantity(&player), 1);

        // Make the item-use cooldown ready so that it cannot conceal a second
        // script attempt on the next 100 ms navigation tick.
        player.effects.item_use_cooldown = 0;
        world
            .lease()
            .await
            .online
            .insert(player.name.clone(), player.clone());
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            100,
        )
        .await;
        assert_eq!(quantity(&player), 1);

        // Act / Assert: the next admitted callback, not an intermediate
        // navigation tick, consumes the second item.
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            900,
        )
        .await;
        assert_eq!(quantity(&player), 0);
    }

    #[tokio::test]
    async fn exchange_retries_transient_path_failure_on_the_next_admitted_callback() {
        // Arrange: a missing passability grid makes the source FindPath fail
        // once while the actor remains outside the exchange rectangle.
        let kind = AssistantExchangeKind::DemonSoul;
        let selected = spec(kind);
        let mut runtime = production_world();
        let mut player = PlayerState {
            name: "魔魄兑换临时寻路失败测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0 - 512,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(
            runtime
                .data
                .items
                .new_slot(selected.item_name, 1)
                .expect("source exchange item"),
        );
        player.inventory.normalize_source_item_order();
        crate::effects::tick_player_effects(&mut player, &runtime.data.skills, 30);
        let saved_passability = std::mem::replace(
            &mut runtime.data_mut().passability,
            crate::passability::PassabilityMap::new(),
        );
        let world = crate::world::share(runtime);
        let session_id = "assistant-exchange-transient-path-failure";
        crate::session::register_online_player(&world, session_id, &player)
            .await
            .expect("register player");
        command(&player, &world, kind, true, 1_000_000).await;
        let run_id = world.lease().await.assistant_exchanges[&player.name].run_id;
        let mut revision = 0;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);

        // Act: the first MainLoop callback attempts DoRun with no path.
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            0,
        )
        .await;
        let failed = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1_000,
        )
        .await;

        // Assert: AutoSwapItem still returns false, so no completion or
        // invented destination error is sent and the item remains available.
        assert!(world
            .lease()
            .await
            .assistant_exchanges
            .contains_key(&player.name));
        assert_eq!(
            world.lease().await.assistant_runtimes[&player.name].phase,
            assistant::Phase::Exchanging
        );
        assert!(has_source_item(&player, selected.item_name));
        assert!(!failed.iter().any(|message| matches!(
            message,
            S2cMsg::AssistantStateChanged {
                phase: xlqy3_shared::models::AssistantRuntimePhase::Idle,
                ..
            } | S2cMsg::Chat { .. }
                | S2cMsg::SystemLine { .. }
                | S2cMsg::ActorMotionPlan { .. }
        )));

        // Act / Assert: restoring the grid cannot start movement at an
        // intermediate navigation tick; the next source callback retries it.
        world.lease().await.data_mut().passability = saved_passability;
        let early = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            100,
        )
        .await;
        assert!(!early
            .iter()
            .any(|message| matches!(message, S2cMsg::ActorMotionPlan { .. })));
        let retried = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            900,
        )
        .await;
        assert!(retried.iter().any(|message| matches!(
            message,
            S2cMsg::ActorMotionPlan { plan } if plan.run_id == run_id
                && plan.requested_destination.as_ref().is_some_and(|destination|
                    (destination.x, destination.y) == selected.destination)
        )));
        assert!(world
            .lease()
            .await
            .assistant_exchanges
            .contains_key(&player.name));
        assert!(has_source_item(&player, selected.item_name));
    }

    #[test]
    fn closed_specs_match_the_selected_original_client() {
        // Arrange / Act / Assert
        assert_eq!(spec(AssistantExchangeKind::ImmortalDew).item_name, "谪仙露");
        assert_eq!(
            spec(AssistantExchangeKind::ImmortalDew).destination,
            (13_056, 10_304)
        );
        assert_eq!(spec(AssistantExchangeKind::DemonSoul).item_name, "魔魄");
        assert_eq!(
            spec(AssistantExchangeKind::DemonSoul).destination,
            (16_768, 9_088)
        );
        assert_eq!(spec(AssistantExchangeKind::TrialStone).item_name, "试炼石");
        assert_eq!(
            spec(AssistantExchangeKind::TrialStone).destination,
            (11_264, 10_176)
        );
    }

    #[tokio::test]
    async fn starting_exchange_switches_an_active_assistant_without_a_user_stop() {
        // Arrange: Button5Click sets m_Running=true and m_State=emSwapItem;
        // it does not call Run()'s user-stop branch.
        let player = PlayerState {
            name: "模式切换测试".into(),
            map: "杭州城".into(),
            ..PlayerState::default()
        };
        let mut world = production_world();
        let mut assistant = assistant::Runtime::default();
        assistant.run_id = 41;
        assistant.revision = 3;
        assistant.phase = assistant::Phase::Searching;
        assistant.run_checkbox_checked = true;
        world
            .assistant_runtimes
            .insert(player.name.clone(), assistant);
        let world = crate::world::share(world);

        // Act: the exchange button replaces the running mode.
        let started = command(
            &player,
            &world,
            AssistantExchangeKind::DemonSoul,
            true,
            1_000_000,
        )
        .await;
        let locked = world.lease().await;
        let runtime = locked.assistant_runtimes.get(&player.name).unwrap();

        // Assert: the same run remains active; there is no user-stop edge.
        assert_ne!(runtime.phase, assistant::Phase::Idle);
        assert_eq!(runtime.run_id, 41);
        assert!(runtime.run_checkbox_checked);
        assert!(locked.assistant_exchanges.contains_key(&player.name));
        assert!(started.iter().any(|message| matches!(
            message,
            S2cMsg::AssistantStateChanged {
                phase,
                reason: xlqy3_shared::models::AssistantRuntimeStopReason::None,
                run_checkbox_checked: true,
                ..
            } if *phase != xlqy3_shared::models::AssistantRuntimePhase::Idle
        )));
        assert!(!started.iter().any(|message| matches!(
            message,
            S2cMsg::AssistantStateChanged {
                reason: xlqy3_shared::models::AssistantRuntimeStopReason::UserRequested,
                ..
            }
        )));
    }

    #[tokio::test]
    async fn exchange_button5_preserves_an_on_foot_source_run_until_its_next_waypoint() {
        // Arrange: Button5Click changes only m_Running/emSwapItem. The source
        // actor is already partway through an Assistant-owned NPC_RUN path.
        let selected = spec(AssistantExchangeKind::DemonSoul);
        let player = PlayerState {
            name: "兑换保留旧路线测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0 - 512,
            y: selected.destination.1,
            move_running: true,
            entity_state: EntityState::Run,
            ..PlayerState::default()
        };
        let old_waypoints = vec![
            (player.x - 64, player.y),
            (player.x - 128, player.y),
            (player.x - 192, player.y),
        ];
        let mut world = production_world();
        let mut assistant = assistant::Runtime::default();
        assistant.run_id = 41;
        assistant.revision = 3;
        assistant.phase = assistant::Phase::Searching;
        assistant.run_checkbox_checked = true;
        assistant.pending_navigation_id = Some(33);
        world
            .assistant_runtimes
            .insert(player.name.clone(), assistant);
        world.assistant_navigations.insert(
            player.name.clone(),
            assistant::NavigationExecution {
                movement_id: 55,
                reaffirm_seq: 0,
                navigation_id: 33,
                run_id: 41,
                runtime_revision: 3,
                map_id: player.map.clone(),
                target_entity_id: String::new(),
                route_destination: *old_waypoints.last().unwrap(),
                pending_destination: None,
                fixed_destination: old_waypoints.last().copied(),
                desired_range_x: 0,
                desired_range_y: 0,
                desired_distance: None,
                waypoints: old_waypoints.clone(),
                waypoint_index: 0,
                last_accepted_checkpoint: (player.x, player.y),
                last_advanced_at_ms: 1_000_000,
                speed: 5,
                presentation_replan: None,
                next_route: None,
            },
        );
        let world = crate::world::share(world);

        // Act: press the source exchange Start button while still running.
        let messages = command(
            &player,
            &world,
            AssistantExchangeKind::DemonSoul,
            true,
            1_000_000,
        )
        .await;

        // Assert: no DoStand or FindPath occurs at Button5Click. The old path
        // and movement ID survive for the next source MainLoop/OnRun frame.
        assert!(messages.iter().all(|message| !matches!(
            message,
            S2cMsg::ActorMotionStopped { .. } | S2cMsg::ActorMotionPlan { .. }
        )));
        let locked = world.lease().await;
        let route = &locked.assistant_navigations[&player.name];
        let exchange = &locked.assistant_exchanges[&player.name];
        assert_eq!(route.movement_id, 55);
        assert_eq!(route.waypoints, old_waypoints);
        assert_eq!(route.waypoint_index, 0);
        assert_eq!(route.run_id, 41);
        assert_eq!((route.desired_range_x, route.desired_range_y), (0, 0));
        assert_eq!(exchange.pending_navigation_id, Some(route.navigation_id));
        assert_eq!(route.runtime_revision, exchange.revision);
        // The visible ActorMotionTrack was already created with revision 3;
        // changing that transport identity without a new Plan would make the
        // owner and peers reject its next reaffirmed Run packet.
        assert_eq!(route.runtime_revision, 3);
        assert_eq!(locked.assistant_runtimes[&player.name].revision, 4);
    }

    #[tokio::test]
    async fn retained_exchange_route_accepts_a_manual_run_and_source_checkpoint() {
        // Arrange: a source Run already owns a route when Button5 switches
        // Assistant into emSwapItem. Its transport revision stays at 3 while
        // the Assistant status revision advances to 4.
        let player = PlayerState {
            name: "兑换中手动奔跑保留测试".into(),
            map: "杭州城".into(),
            x: 16_256,
            y: 9_088,
            move_running: true,
            entity_state: EntityState::Run,
            ..PlayerState::default()
        };
        let mut world = production_world();
        let mut assistant = assistant::Runtime::default();
        assistant.run_id = 41;
        assistant.revision = 3;
        assistant.phase = assistant::Phase::Searching;
        assistant.run_checkbox_checked = true;
        assistant.pending_navigation_id = Some(33);
        world
            .assistant_runtimes
            .insert(player.name.clone(), assistant);
        world.assistant_navigations.insert(
            player.name.clone(),
            assistant::NavigationExecution {
                movement_id: 55,
                reaffirm_seq: 0,
                navigation_id: 33,
                run_id: 41,
                runtime_revision: 3,
                map_id: player.map.clone(),
                target_entity_id: String::new(),
                route_destination: (16_128, 9_088),
                pending_destination: None,
                fixed_destination: Some((16_128, 9_088)),
                desired_range_x: 0,
                desired_range_y: 0,
                desired_distance: None,
                waypoints: vec![(16_192, 9_088), (16_128, 9_088)],
                waypoint_index: 0,
                last_accepted_checkpoint: (player.x, player.y),
                last_advanced_at_ms: 1_000_000,
                speed: 5,
                presentation_replan: None,
                next_route: None,
            },
        );
        let world = crate::world::share(world);
        command(
            &player,
            &world,
            AssistantExchangeKind::DemonSoul,
            true,
            1_000_000,
        )
        .await;

        // Act: a real source ground click sends another Run while the actor is
        // still between waypoints, then the next Pos reports a checkpoint.
        let mut locked = world.lease().await;
        let origin = assistant_motion::owned_checkpoint_origin(&player, &locked);
        let deferred = assistant_motion::defer_client_run(&player, &mut locked, (16_512, 9_088));
        assistant_motion::accept_client_checkpoint(&player, &mut locked, (16_192, 9_088));

        // Assert: this is still the same physical route, not an unowned Run.
        assert_eq!(origin, Some((16_256, 9_088)));
        assert_eq!(deferred, origin);
        let route = &locked.assistant_navigations[&player.name];
        assert_eq!(route.movement_id, 55);
        assert_eq!(route.waypoints, vec![(16_192, 9_088), (16_128, 9_088)]);
        assert_eq!(route.pending_destination, Some((16_512, 9_088)));
        assert_eq!(route.last_accepted_checkpoint, (16_192, 9_088));
    }

    #[tokio::test]
    async fn exchange_callback_reaffirms_the_old_run_before_its_next_motion_frame() {
        // Arrange: an on-foot Assistant run is moving away from 藏仙 on a
        // source path. The exchange button leaves that path in place until the
        // next admitted MainLoop calls AutoMove/DoRun.
        let kind = AssistantExchangeKind::DemonSoul;
        let selected = spec(kind);
        let mut world = production_world();
        let mut player = PlayerState {
            name: "兑换旧路线回调顺序测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0 - 512,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            move_running: true,
            entity_state: EntityState::Run,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(world.data.items.new_slot(selected.item_name, 1).unwrap());
        let old_destination = (selected.destination.0 - 1_024, selected.destination.1);
        let old_path = world
            .data
            .passability
            .find_source_path(
                &player.map,
                player.x,
                player.y,
                old_destination.0,
                old_destination.1,
                false,
            )
            .expect("old on-foot source path");
        assert!(old_path.waypoints.len() >= 2);
        let mut assistant = assistant::Runtime::default();
        assistant.run_id = 41;
        assistant.revision = 3;
        assistant.phase = assistant::Phase::Searching;
        assistant.run_checkbox_checked = true;
        assistant.pending_navigation_id = Some(33);
        let active_assistant = assistant.clone();
        world
            .assistant_runtimes
            .insert(player.name.clone(), assistant);
        world.assistant_navigations.insert(
            player.name.clone(),
            assistant::NavigationExecution {
                movement_id: 55,
                reaffirm_seq: 0,
                navigation_id: 33,
                run_id: 41,
                runtime_revision: 3,
                map_id: player.map.clone(),
                target_entity_id: String::new(),
                route_destination: old_destination,
                pending_destination: None,
                fixed_destination: Some(old_path.effective_end),
                desired_range_x: 0,
                desired_range_y: 0,
                desired_distance: None,
                waypoints: old_path.waypoints,
                waypoint_index: 0,
                last_accepted_checkpoint: (player.x, player.y),
                last_advanced_at_ms: 1_000_000,
                speed: crate::movement::authoritative_speed(&player).into(),
                presentation_replan: None,
                next_route: None,
            },
        );
        let world = crate::world::share(world);
        let session_id = "assistant-exchange-retained-run-callback";
        crate::session::register_online_player(&world, session_id, &player)
            .await
            .unwrap();
        // Login initializes a fresh Assistant runtime; this fixture begins
        // after login, when the active source run has already been started.
        world
            .lease()
            .await
            .assistant_runtimes
            .insert(player.name.clone(), active_assistant);
        let mut peer_messages = world.lease().await.maps[&player.map].observe();
        let started = command(&player, &world, kind, true, 1_000_000).await;
        assert!(started.iter().all(|message| !matches!(
            message,
            S2cMsg::ActorMotionStopped { .. } | S2cMsg::ActorMotionPlan { .. }
        )));
        let mut revision = 0;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            0,
        )
        .await;

        // Act: admit exactly one natural one-second source callback.
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1_000,
        )
        .await;

        // Assert: DoRun's raw destination is broadcast before any OnRun
        // waypoint stop/replan; the old movement ID and transport revision are
        // still the identity accepted by the browser's existing motion track.
        let first = peer_messages.try_recv().expect("source DoRun reaffirm");
        assert!(matches!(first, S2cMsg::ActorRunReaffirmed { reaffirmed }
            if reaffirmed.movement_id == 55
                && reaffirmed.reaffirm_seq == 1
                && reaffirmed.run_id == 41
                && reaffirmed.assistant_runtime_revision == 3
                && (reaffirmed.destination.x, reaffirmed.destination.y)
                    == selected.destination));
        assert!(has_source_item(&player, selected.item_name));
        assert_eq!(
            world.lease().await.assistant_runtimes[&player.name].phase,
            assistant::Phase::Exchanging
        );
    }

    #[tokio::test]
    async fn dead_source_button5_remembers_exchange_until_revival() {
        // Arrange: Assistant.cpp::Button5Click sets m_Running and emSwapItem
        // without Run()'s NPC_DIE guard; MainLoop itself pauses while dead.
        let player = PlayerState {
            name: "死亡兑换按钮".into(),
            map: "杭州城".into(),
            dead: true,
            entity_state: EntityState::Dead,
            ..PlayerState::default()
        };
        let world = crate::world::share(production_world());

        // Act: press the original exchange Start button while dead.
        let response = command(
            &player,
            &world,
            AssistantExchangeKind::DemonSoul,
            true,
            1_000_000,
        )
        .await;

        // Assert: the mode is retained for a later live MainLoop callback;
        // the button itself never performs a script or requires a live pose.
        let locked = world.lease().await;
        let runtime = &locked.assistant_runtimes[&player.name];
        assert_eq!(runtime.phase, assistant::Phase::Exchanging);
        assert_eq!(
            runtime.run_id,
            locked.assistant_exchanges[&player.name].run_id
        );
        assert!(response.iter().any(|message| matches!(
            message,
            S2cMsg::AssistantStateChanged {
                phase: xlqy3_shared::models::AssistantRuntimePhase::Exchanging,
                reason: xlqy3_shared::models::AssistantRuntimeStopReason::None,
                ..
            }
        )));
        assert!(!response.iter().any(|message| matches!(
            message,
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("人物死亡")
        )));
    }

    #[tokio::test]
    async fn exchange_selected_while_dead_waits_for_revival_and_the_next_source_callback() {
        // Arrange: a valid source item is already at the Hangzhou exchange
        // point. Button5Click may be pressed while dead, but MainLoop cannot
        // run OnSwapItem until the actor is revived.
        let kind = AssistantExchangeKind::DemonSoul;
        let selected = spec(kind);
        let runtime = production_world();
        let mut player = PlayerState {
            name: "死亡后兑换恢复".into(),
            map: "杭州城".into(),
            x: selected.destination.0,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            gold: 1_000_000,
            dead: true,
            life: 0,
            entity_state: EntityState::Dead,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(runtime.data.items.new_slot(selected.item_name, 1).unwrap());
        player.inventory.normalize_source_item_order();
        crate::effects::tick_player_effects(&mut player, &runtime.data.skills, 30);
        let world = crate::world::share(runtime);
        let session_id = "assistant-exchange-death-revival";
        crate::session::register_online_player(&world, session_id, &player)
            .await
            .unwrap();
        let mut revision = 0;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        let mut start_bytes = crate::session::Out::new();
        crate::session::handle_authenticated_msg(
            C2sMsg::AssistantExchange {
                kind,
                running: true,
            },
            session_id,
            &mut revision,
            &mut player,
            &world,
            "invalid://native-world-without-storage",
            &mut start_bytes,
            &mut None,
            &mut visibility,
        )
        .await
        .unwrap();
        assert!(decoded_messages(&start_bytes)
            .iter()
            .any(|message| matches!(message, S2cMsg::AssistantStateChanged { .. })));

        // Act: admit one callback while dead, revive through the ordinary
        // authenticated command, then admit the following live callback.
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            0,
        )
        .await;
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1_000,
        )
        .await;
        assert!(world
            .lease()
            .await
            .assistant_exchanges
            .contains_key(&player.name));
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 1);
        let mut revive_bytes = crate::session::Out::new();
        crate::session::handle_authenticated_msg(
            C2sMsg::Revive {
                method: crate::death::REVIVE_ONSITE_FULL,
            },
            session_id,
            &mut revision,
            &mut player,
            &world,
            "invalid://native-world-without-storage",
            &mut revive_bytes,
            &mut None,
            &mut visibility,
        )
        .await
        .unwrap();
        let before_callback = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            999,
        )
        .await;
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 1);
        let live_callback = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1,
        )
        .await;

        // Assert: revive accepts without starting a new helper run, and only
        // the next MainLoop callback executes one original exchange script.
        assert!(decoded_messages(&revive_bytes)
            .iter()
            .any(|message| matches!(
                message,
                S2cMsg::ActionResult {
                    kind: xlqy3_shared::models::ActionKind::Revive,
                    result: xlqy3_shared::models::ActionResultKind::Accepted,
                    ..
                }
            )));
        assert!(!player.dead);
        assert!(before_callback.iter().all(|message| !matches!(
            message,
            S2cMsg::ActionResult {
                kind: xlqy3_shared::models::ActionKind::ItemUse,
                ..
            }
        )));
        assert_eq!(
            player
                .inventory
                .bag
                .iter()
                .flatten()
                .filter(|slot| slot.name == selected.item_name)
                .map(|slot| u32::from(slot.quantity))
                .sum::<u32>(),
            0
        );
        // AutoSwapItem returns false after sending the script. It stops only
        // on the following callback, when GetItem sees the item exhausted.
        assert!(world
            .lease()
            .await
            .assistant_exchanges
            .contains_key(&player.name));
        assert!(!live_callback.iter().any(|message| matches!(
            message,
            S2cMsg::AssistantStateChanged {
                phase: xlqy3_shared::models::AssistantRuntimePhase::Idle,
                ..
            }
        )));
        let exhausted = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1_000,
        )
        .await;
        assert!(exhausted.iter().any(|message| matches!(
            message,
            S2cMsg::AssistantStateChanged {
                phase: xlqy3_shared::models::AssistantRuntimePhase::Idle,
                ..
            }
        )));
    }

    #[test]
    fn completing_exchange_clears_running_mode_without_a_user_stop() {
        // Arrange: source OnSwapItem ends the exchange after its last item.
        let player = PlayerState {
            name: "兑换完成状态测试".into(),
            ..PlayerState::default()
        };
        let mut world = production_world();
        let mut assistant = assistant::Runtime::default();
        assistant.run_id = 41;
        assistant.revision = 4;
        assistant.phase = assistant::Phase::Exchanging;
        assistant.run_checkbox_checked = true;
        world
            .assistant_runtimes
            .insert(player.name.clone(), assistant);
        world.assistant_exchanges.insert(
            player.name.clone(),
            Runtime::new(AssistantExchangeKind::DemonSoul, 41),
        );

        // Act
        let completed = finish(&mut world, &player, 1_000_100).expect("completion state");
        let runtime = world.assistant_runtimes.get(&player.name).unwrap();

        // Assert: neither OnSwapItem nor Button6Click goes through Run().
        assert_eq!(runtime.phase, assistant::Phase::Idle);
        assert_eq!(runtime.run_id, 41);
        assert!(runtime.run_checkbox_checked);
        assert!(!world.assistant_exchanges.contains_key(&player.name));
        assert!(matches!(
            completed,
            S2cMsg::AssistantStateChanged {
                run_id: 41,
                phase: xlqy3_shared::models::AssistantRuntimePhase::Idle,
                reason: xlqy3_shared::models::AssistantRuntimeStopReason::None,
                run_checkbox_checked: true,
                ..
            }
        ));
    }

    #[test]
    fn item_search_uses_bag_then_quick_and_requires_positive_quantity() {
        // Arrange
        let mut player = PlayerState::default();
        player.inventory.bag[3] = Some(ItemSlot {
            name: "别的物品".into(),
            quantity: 1,
            ..Default::default()
        });
        player.inventory.quick[2] = Some(ItemSlot {
            name: "魔魄".into(),
            quantity: 1,
            ..Default::default()
        });

        // Act / Assert
        assert!(has_source_item(&player, "魔魄"));
        player.inventory.quick[2].as_mut().unwrap().quantity = 0;
        assert!(!has_source_item(&player, "魔魄"));
    }

    #[test]
    fn source_point_test_is_strict_on_both_axes() {
        // Arrange
        let mut player = PlayerState {
            x: 1_000,
            y: 1_000,
            ..Default::default()
        };

        // Act / Assert
        assert!(at_exchange_point(&player, (1_199, 1_099)));
        player.x = 1_200;
        assert!(!at_exchange_point(&player, (1_000, 1_000)));
        player.x = 1_000;
        player.y = 1_100;
        assert!(!at_exchange_point(&player, (1_000, 1_000)));
    }

    /// 魔魄奖励 / 试炼石随机 `AddEffect("\\Skill\\效果\\烟花\\00N.txt")`.
    const SOURCE_EXCHANGE_FIREWORKS: [&str; 4] = [
        "效果/烟花/004",
        "效果/烟花/005",
        "效果/烟花/006",
        "效果/烟花/007",
    ];

    /// 寿星的奖励 `AddEffect("\\Skill\\效果\\烟花\\00N.txt")`, N in 4..=8.
    const IMMORTAL_DEW_FIREWORKS: [&str; 5] = [
        "效果/烟花/004",
        "效果/烟花/005",
        "效果/烟花/006",
        "效果/烟花/007",
        "效果/烟花/008",
    ];

    async fn assert_real_session_exchange(
        kind: AssistantExchangeKind,
        player_name: &str,
        source_npc_name: &str,
        expected_cooldown: i32,
        allowed_reward_families: &[&str],
        source_fireworks: Option<&[&str]>,
    ) {
        // Arrange: load the same catalogues and fixed NPC placements as the
        // production runtime, including the source NPC beside the selected
        // exchange point.
        let runtime = production_world();
        let selected = spec(kind);
        let mut player = PlayerState {
            name: player_name.into(),
            map: "杭州城".into(),
            x: selected.destination.0,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            gold: 0,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(
            runtime
                .data
                .items
                .new_slot(selected.item_name, 1)
                .expect("source exchange item"),
        );
        player.inventory.normalize_source_item_order();
        crate::effects::tick_player_effects(&mut player, &runtime.data.skills, 30);
        assert_eq!(player.effects.item_use_cooldown, 0);
        let zang_xian = runtime
            .maps
            .get("杭州城")
            .and_then(|map| {
                map.npcs
                    .iter()
                    .find(|npc| npc.template.name == source_npc_name)
            })
            .expect("source exchange NPC spawn");
        assert!(zang_xian.x.abs_diff(player.x) < 256);
        assert!(zang_xian.y.abs_diff(player.y) < 128);
        let world = crate::world::share(runtime);
        let session_id = format!("assistant-exchange-{player_name}");
        crate::session::register_online_player(&world, &session_id, &player)
            .await
            .expect("register player");
        let start_messages = command(&player, &world, kind, true, 1_000_000).await;
        assert!(start_messages.iter().any(|message| matches!(
            message,
            S2cMsg::AssistantStateChanged {
                phase: xlqy3_shared::models::AssistantRuntimePhase::Exchanging,
                reason: xlqy3_shared::models::AssistantRuntimeStopReason::None,
                ..
            }
        )));
        let mut revision = 0;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        let mut nearby = world.lease().await.maps["杭州城"].observe();

        // Act: initialize the lifetime MainLoop clock without taking a source
        // callback, then run its first admitted one-second exchange decision.
        tick_session(
            &session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            0,
        )
        .await;
        assert!(has_source_item(&player, selected.item_name));
        let exchanged = tick_session(
            &session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1_000,
        )
        .await;

        // Assert: one source item was consumed, exactly one reward family was
        // granted, and the committed online projection matches the actor.
        assert!(!has_source_item(&player, selected.item_name));
        assert_eq!(player.effects.item_use_cooldown, expected_cooldown);
        // Every 魔魄 also pays a fixed experience (`soul_exp`).
        let fixed_exp = match kind {
            AssistantExchangeKind::DemonSoul => {
                crate::v3_config::current().economy.soul_exchange.exp
            }
            _ => 0,
        };
        let changed_reward_families = [
            ("exp", player.exp > fixed_exp),
            ("numen", player.numen > 0),
            ("gold", player.gold > 0),
            ("fame", player.fame > 0),
        ]
        .into_iter()
        .filter_map(|(name, changed)| changed.then_some(name))
        .collect::<Vec<_>>();
        assert_eq!(changed_reward_families.len(), 1);
        assert!(allowed_reward_families.contains(&changed_reward_families[0]));
        // The scripts' AddEffect (SendSpcEffect): a 效果/烟花/004-007 firework
        // on the exchanger, sent to it and broadcast to nearby players, except
        // on the 声望 branch.
        let fireworks = |messages: &[S2cMsg]| {
            messages
                .iter()
                .filter_map(|message| match message {
                    S2cMsg::SkillPresentation {
                        kind: xlqy3_shared::models::SkillPresentationKind::ActorEffect,
                        actor_id,
                        skill_id,
                        ..
                    } if skill_id.starts_with("效果/烟花/") => {
                        assert_eq!(actor_id, &crate::world::player_entity_id(&player.name));
                        Some(skill_id.clone())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let broadcast = std::iter::from_fn(|| nearby.try_recv().ok()).collect::<Vec<_>>();
        let expected = if changed_reward_families[0] == "fame" {
            Some(&[][..])
        } else {
            source_fireworks
        };
        if let Some(expected) = expected {
            for copy in [fireworks(&exchanged), fireworks(&broadcast)] {
                assert_eq!(copy.len(), usize::from(!expected.is_empty()), "{copy:?}");
                assert!(
                    copy.iter().all(|id| expected.contains(&id.as_str())),
                    "{copy:?}"
                );
            }
        }
        let online = world.lease().await.online[&player.name].clone();
        assert_eq!(online.inventory.bag, player.inventory.bag);
        assert_eq!(online.effects.item_use_cooldown, expected_cooldown);
        assert_eq!(
            (online.exp, online.numen, online.gold, online.fame),
            (player.exp, player.numen, player.gold, player.fame)
        );
        assert!(world
            .lease()
            .await
            .assistant_exchanges
            .contains_key(&player.name));

        let early = tick_session(
            &session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            100,
        )
        .await;
        assert!(!early.iter().any(|message| matches!(
            message,
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text == selected.exhausted_text
        )));
        assert!(world
            .lease()
            .await
            .assistant_exchanges
            .contains_key(&player.name));
        let messages = tick_session(
            &session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            900,
        )
        .await;
        assert!(messages.iter().any(|message| matches!(
            message,
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text == selected.exhausted_text
        )));
        assert!(messages.iter().any(|message| matches!(
            message,
            S2cMsg::AssistantStateChanged {
                phase: xlqy3_shared::models::AssistantRuntimePhase::Idle,
                reason: xlqy3_shared::models::AssistantRuntimeStopReason::None,
                ..
            }
        )));
        assert!(!messages.iter().any(|message| matches!(
            message,
            S2cMsg::AssistantStateChanged {
                reason: xlqy3_shared::models::AssistantRuntimeStopReason::UserRequested,
                ..
            }
        )));
        assert!(!world
            .lease()
            .await
            .assistant_exchanges
            .contains_key(&player.name));
    }

    /// One assistant exchange at the 三飞 stage cap (level 90); returns the
    /// exchanged player and the messages of the admitted source callback.
    async fn capped_session_exchange(
        kind: AssistantExchangeKind,
        player_name: &str,
    ) -> (PlayerState, Vec<S2cMsg>) {
        let runtime = production_world();
        let selected = spec(kind);
        let mut player = PlayerState {
            name: player_name.into(),
            map: "杭州城".into(),
            x: selected.destination.0,
            y: selected.destination.1,
            level: 90,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(
            runtime
                .data
                .items
                .new_slot(selected.item_name, 1)
                .expect("source exchange item"),
        );
        player.inventory.normalize_source_item_order();
        let world = crate::world::share(runtime);
        let session_id = format!("assistant-capped-{player_name}");
        crate::session::register_online_player(&world, &session_id, &player)
            .await
            .expect("register player");
        command(&player, &world, kind, true, 1_000_000).await;
        let mut revision = 0;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        tick_session(&session_id, &mut revision, &mut player, &world, &mut visibility, 0).await;
        let exchanged = tick_session(
            &session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1_000,
        )
        .await;
        (player, exchanged)
    }

    #[tokio::test]
    async fn capped_magic_soul_exp_exchange_sends_the_conversion_line_and_firework() {
        // Arrange / Act: exchange until the 经验 branch (Proc A) is drawn.
        let mut drawn = None;
        for attempt in 0..30 {
            let (player, messages) = capped_session_exchange(
                AssistantExchangeKind::DemonSoul,
                &format!("满级魔魄{attempt}"),
            )
            .await;
            if player.welfare.cap_exp_remainder > 0 {
                drawn = Some((player, messages));
                break;
            }
        }
        let (player, messages) = drawn.expect("no 经验 branch in 30 capped exchanges");

        // Assert: the reward that changes no client-visible stat is still
        // announced on SYSTEM, and the source firework still plays.
        let gained = player.welfare.cap_exp_remainder;
        let expected = format!("等级已达上限，{gained}经验转为元神储备（{gained}/100000）");
        assert!(
            messages.iter().any(|message| matches!(
                message,
                S2cMsg::Chat { channel, text, .. }
                    if *channel == xlqy3_shared::chat_channel::SYSTEM && *text == expected
            )),
            "{messages:#?}"
        );
        assert!(messages.iter().any(|message| matches!(
            message,
            S2cMsg::SkillPresentation { skill_id, .. } if skill_id.starts_with("效果/烟花/")
        )));
    }

    #[tokio::test]
    async fn real_session_tick_exchanges_one_immortal_dew_then_stops_exhausted() {
        // Arrange / Act / Assert
        assert_real_session_exchange(
            AssistantExchangeKind::ImmortalDew,
            "谪仙露兑换会话测试",
            "寿星",
            3,
            &["exp", "numen", "gold"],
            // 寿星的奖励 ends every branch with 效果/烟花/004-008.
            Some(&IMMORTAL_DEW_FIREWORKS),
        )
        .await;
    }

    #[tokio::test]
    async fn real_session_tick_exchanges_one_magic_soul_then_stops_exhausted() {
        // Arrange / Act / Assert
        assert_real_session_exchange(
            AssistantExchangeKind::DemonSoul,
            "魔魄兑换会话测试",
            "藏仙",
            2,
            &["exp", "numen", "gold"],
            Some(&SOURCE_EXCHANGE_FIREWORKS),
        )
        .await;
    }

    #[tokio::test]
    async fn the_exchange_continues_past_100_souls_when_daily_count_is_zero() {
        // Arrange: 3.0.8 removed the 100/day 魔魄 exchange cap (`daily_count == 0`).
        let runtime = production_world();
        let selected = spec(AssistantExchangeKind::DemonSoul);
        let mut player = PlayerState {
            name: "魔魄无上限测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = runtime.data.items.new_slot("魔魄", 5).ok();
        player.inventory.normalize_source_item_order();
        assert_eq!(crate::v3_config::current().economy.soul_exchange.daily_count, 0);
        crate::task_state::set_source_value(&mut player, "Day", "魔魄经验", 200).unwrap();
        let world = crate::world::share(runtime);
        crate::session::register_online_player(&world, "souls-unlimited", &player)
            .await
            .unwrap();
        command(&player, &world, AssistantExchangeKind::DemonSoul, true, 1_000_000).await;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        let mut revision = 0;

        // Act
        let mut told = 0;
        for advance_ms in [0, 1_000, 1_000, 1_000] {
            let messages = tick_session(
                "souls-unlimited",
                &mut revision,
                &mut player,
                &world,
                &mut visibility,
                advance_ms,
            )
            .await;
            told += (messages.iter())
                .filter(|message| {
                    matches!(message, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("请明日再来"))
                })
                .count();
        }

        // Assert: no daily-cap refusal, at least one 魔魄 exchanged.
        assert_eq!(told, 0);
        assert!(player.inventory.bag[0].as_ref().unwrap().quantity < 5);
    }

    #[tokio::test]
    async fn real_session_tick_exchanges_one_trial_stone_then_stops_exhausted() {
        // Arrange / Act / Assert
        assert_real_session_exchange(
            AssistantExchangeKind::TrialStone,
            "试炼石兑换会话测试",
            "试炼仙子",
            2,
            &["exp", "numen", "fame"],
            Some(&SOURCE_EXCHANGE_FIREWORKS),
        )
        .await;
    }

    #[tokio::test]
    async fn exchange_navigation_publishes_the_arrived_stop_before_running_the_script() {
        // Arrange: begin outside the source exchange rectangle so the real
        // session must publish an immutable motion plan and later retire it.
        let kind = AssistantExchangeKind::DemonSoul;
        let selected = spec(kind);
        let runtime = production_world();
        let mut player = PlayerState {
            name: "魔魄兑换移动回执测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0 - 512,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(
            runtime
                .data
                .items
                .new_slot(selected.item_name, 1)
                .expect("source exchange item"),
        );
        player.inventory.normalize_source_item_order();
        crate::effects::tick_player_effects(&mut player, &runtime.data.skills, 30);
        let world = crate::world::share(runtime);
        let session_id = "assistant-exchange-navigation-stop";
        crate::session::register_online_player(&world, session_id, &player)
            .await
            .expect("register player");
        assert!(command(&player, &world, kind, true, 1_000_000)
            .await
            .iter()
            .any(|message| matches!(
                message,
                S2cMsg::AssistantStateChanged {
                    phase: xlqy3_shared::models::AssistantRuntimePhase::Exchanging,
                    ..
                }
            )));
        let mut revision = 0;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        let mut messages = Vec::new();

        // Act: drive the same 100 ms callback cadence used by the Web session
        // until the source item is exchanged.
        for _ in 0..200 {
            world
                .lease()
                .await
                .simulation_clock
                .advance(Duration::from_millis(100))
                .expect("advance clock");
            let mut bytes = crate::session::Out::new();
            crate::session::handle_assistant_tick(
                session_id,
                &mut revision,
                &mut player,
                &world,
                "invalid://native-world-without-storage",
                &mut bytes,
                &mut None,
                &mut visibility,
            )
            .await
            .expect("exchange navigation tick");
            messages.extend(decoded_messages(&bytes));
            if !has_source_item(&player, selected.item_name) {
                break;
            }
        }

        // Assert: a browser receiving the plan also receives its correlated
        // terminal frame before the exchange script consumes the item.
        let movement_id = messages.iter().find_map(|message| match message {
            S2cMsg::ActorMotionPlan { plan } => Some(plan.movement_id),
            _ => None,
        });
        assert!(
            movement_id.is_some(),
            "missing assistant exchange motion plan"
        );
        assert!(messages.iter().any(|message| matches!(
            message,
            S2cMsg::ActorMotionStopped {
                movement_id: stopped,
                reason: xlqy3_shared::models::MotionStopReason::Arrived,
                ..
            } if Some(*stopped) == movement_id
        )));
        assert!(!has_source_item(&player, selected.item_name));
        assert!(at_exchange_point(&player, selected.destination));
        assert!(!world
            .lease()
            .await
            .assistant_navigations
            .contains_key(&player.name));
    }

    #[tokio::test]
    async fn exchange_arrival_on_callback_tick_waits_for_the_next_callback_to_run_script() {
        // Arrange: the source timer calls Assistant::MainLoop before
        // KmNpc::Activate advances Run in the same frame. Start just outside
        // the source exchange rectangle, so a retained route reaches it on
        // the second admitted callback tick, after that callback's decision.
        let selected = spec(AssistantExchangeKind::DemonSoul);
        let runtime = production_world();
        let mut player = PlayerState {
            name: "魔魄兑换抵达回调顺序测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0 - 208,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(
            runtime
                .data
                .items
                .new_slot(selected.item_name, 1)
                .expect("source exchange item"),
        );
        player.inventory.normalize_source_item_order();
        crate::effects::tick_player_effects(&mut player, &runtime.data.skills, 30);
        let world = crate::world::share(runtime);
        let session_id = "assistant-exchange-arrival-callback-order";
        crate::session::register_online_player(&world, session_id, &player)
            .await
            .expect("register player");
        assert!(!at_exchange_point(&player, selected.destination));
        assert!(command(
            &player,
            &world,
            AssistantExchangeKind::DemonSoul,
            true,
            1_000_000,
        )
        .await
        .iter()
        .any(|message| matches!(message, S2cMsg::AssistantStateChanged { .. })));
        let mut revision = 0;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);

        // Act: the first 100 ms tick initializes the lifetime MainLoopClock;
        // the next 1000 ms callback plans the route without consuming the item.
        let priming = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            100,
        )
        .await;
        assert!(priming
            .iter()
            .all(|message| !matches!(message, S2cMsg::ActorMotionStopped { .. })));
        let planned = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1000,
        )
        .await;
        let movement_id = planned.iter().find_map(|message| match message {
            S2cMsg::ActorMotionPlan { plan } => Some(plan.movement_id),
            _ => None,
        });
        assert!(movement_id.is_some(), "first callback must plan the route");
        assert!(has_source_item(&player, selected.item_name));

        // Act / Assert: the next admitted callback was decided while the
        // original actor was still outside the rectangle. Movement reaches
        // the point and emits Stand/Arrived later in that source frame; it
        // must not retroactively run the exchange script on that callback.
        let arrived = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1000,
        )
        .await;
        assert!(arrived.iter().any(|message| matches!(
            message,
            S2cMsg::ActorMotionStopped {
                movement_id: stopped,
                reason: xlqy3_shared::models::MotionStopReason::Arrived,
                ..
            } if Some(*stopped) == movement_id
        )));
        assert!(at_exchange_point(&player, selected.destination));
        assert!(
            has_source_item(&player, selected.item_name),
            "arrival after this callback's source decision cannot consume 魔魄"
        );
        assert_eq!(player.exp, 0);

        // Assert: another 100 ms navigation tick is still too early; the
        // following admitted MainLoop callback sends the script exactly once.
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            100,
        )
        .await;
        assert!(has_source_item(&player, selected.item_name));
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            900,
        )
        .await;
        assert!(!has_source_item(&player, selected.item_name));
        assert!(
            player.exp > 0 || player.numen > 0 || player.gold > 0,
            "accepted source script must award one of its three reward families"
        );
    }

    #[tokio::test]
    async fn exchange_arrival_on_100ms_navigation_tick_precedes_next_source_script() {
        // Arrange: plan the retained source route on an admitted callback,
        // then let the ordinary 100 ms navigation loop enter the exchange
        // rectangle well before the next MainLoop callback.
        let selected = spec(AssistantExchangeKind::DemonSoul);
        let runtime = production_world();
        let mut player = PlayerState {
            name: "魔魄兑换百毫秒抵达顺序测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0 - 208,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(
            runtime
                .data
                .items
                .new_slot(selected.item_name, 1)
                .expect("source exchange item"),
        );
        player.inventory.normalize_source_item_order();
        crate::effects::tick_player_effects(&mut player, &runtime.data.skills, 30);
        let world = crate::world::share(runtime);
        let session_id = "assistant-exchange-100ms-arrival-order";
        crate::session::register_online_player(&world, session_id, &player)
            .await
            .expect("register player");
        command(
            &player,
            &world,
            AssistantExchangeKind::DemonSoul,
            true,
            1_000_000,
        )
        .await;
        let mut revision = 0;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);

        // Act: initialize the lifetime clock and plan on its first callback.
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            100,
        )
        .await;
        let planned = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1000,
        )
        .await;
        let movement_id = planned.iter().find_map(|message| match message {
            S2cMsg::ActorMotionPlan { plan } => Some(plan.movement_id),
            _ => None,
        });
        assert!(movement_id.is_some());

        // Assert: a 100 ms tick emits the terminal Arrived receipt but no
        // exchange. An intervening 100 ms tick also cannot run the script.
        let arrived = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            100,
        )
        .await;
        assert!(arrived.iter().any(|message| matches!(
            message,
            S2cMsg::ActorMotionStopped {
                movement_id: stopped,
                reason: xlqy3_shared::models::MotionStopReason::Arrived,
                ..
            } if Some(*stopped) == movement_id
        )));
        assert!(at_exchange_point(&player, selected.destination));
        assert!(has_source_item(&player, selected.item_name));
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            100,
        )
        .await;
        assert!(has_source_item(&player, selected.item_name));

        // Act / Assert: only the next admitted one-second callback executes
        // the original task script and consumes the item.
        tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            800,
        )
        .await;
        assert!(!has_source_item(&player, selected.item_name));
    }

    fn count_held_item(player: &PlayerState, name: &str) -> u32 {
        player
            .inventory
            .bag
            .iter()
            .chain(player.inventory.quick.iter())
            .flatten()
            .filter(|slot| slot.name == name)
            .map(|slot| u32::from(slot.quantity))
            .sum()
    }

    #[tokio::test]
    async fn demon_soul_assistant_exchanges_ten_at_once_then_one_by_one_for_remainder() {
        // Arrange: 13 魔魄 split across two bag stacks (7 + 6).
        let runtime = production_world();
        let selected = spec(AssistantExchangeKind::DemonSoul);
        let mut player = PlayerState {
            name: "魔魄助手十连测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = runtime.data.items.new_slot("魔魄", 7).ok();
        player.inventory.bag[1] = runtime.data.items.new_slot("魔魄", 6).ok();
        player.inventory.normalize_source_item_order();
        crate::effects::tick_player_effects(&mut player, &runtime.data.skills, 30);
        let exp_rule = crate::v3_config::current().economy.soul_exchange;
        let world = crate::world::share(runtime);
        let session_id = "demon-soul-assistant-batch-13";
        crate::session::register_online_player(&world, session_id, &player)
            .await
            .unwrap();
        command(&player, &world, AssistantExchangeKind::DemonSoul, true, 1_000_000).await;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        let mut revision = 0;

        // First 0ms tick aligns cadence; 1000ms tick executes one 10x batch.
        tick_session(session_id, &mut revision, &mut player, &world, &mut visibility, 0).await;
        let first_batch = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1_000,
        )
        .await;

        assert_eq!(count_held_item(&player, "魔魄"), 3);
        assert_eq!(crate::task_state::source_value(&player, "Day", "魔魄经验"), 10);
        assert!(player.exp >= exp_rule.exp * 10 || player.level > 80);
        let fireworks = first_batch
            .iter()
            .filter(|m| matches!(m, S2cMsg::SkillPresentation { skill_id, .. } if skill_id.starts_with("效果/烟花/")))
            .count();
        assert_eq!(fireworks, 10, "one 10x batch must run the source script 10 times");
        let fixed_exp_lines = first_batch
            .iter()
            .filter(|m| matches!(m, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("魔魄助你修行")))
            .count();
        assert_eq!(fixed_exp_lines, 10);

        // Remaining 3 (< 10) exchange 1 by 1 once SetSpcTime cooldown ticks down.
        let mut remaining_history = Vec::new();
        let mut exhausted_seen = false;
        for _ in 0..10 {
            player.effects.item_use_cooldown = 0;
            world
                .lease()
                .await
                .online
                .insert(player.name.clone(), player.clone());
            let msgs = tick_session(
                session_id,
                &mut revision,
                &mut player,
                &world,
                &mut visibility,
                1_000,
            )
            .await;
            let held = count_held_item(&player, "魔魄");
            if held < 3 && remaining_history.last().copied() != Some(held) {
                remaining_history.push(held);
            }
            if msgs.iter().any(|m| {
                matches!(m, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("魔魄已经兑换完毕"))
            }) {
                exhausted_seen = true;
                break;
            }
        }
        assert_eq!(remaining_history, vec![2, 1, 0], "1..9 remainder must exchange 1 by 1");
        assert!(exhausted_seen, "assistant must stop exhausted after 0 remaining");
        assert_eq!(crate::task_state::source_value(&player, "Day", "魔魄经验"), 13);
    }

    #[tokio::test]
    async fn demon_soul_assistant_batch_stops_fixed_exp_after_reaching_level_cap_mid_batch() {
        // Arrange: level 89 三飞 character 100 exp shy of level-90 cap, holding 10 魔魄.
        let runtime = production_world();
        let selected = spec(AssistantExchangeKind::DemonSoul);
        let top_level = xlqy3_shared::formulas::source_top_level(xlqy3_shared::models::AscClass::Third);
        let need_for_cap = xlqy3_shared::formulas::exp_for_next_level_at_class(
            top_level - 1,
            xlqy3_shared::models::AscClass::Third as u8,
        );
        let mut player = PlayerState {
            name: "魔魄中途满级测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0,
            y: selected.destination.1,
            level: top_level - 1,
            exp: need_for_cap.saturating_sub(100),
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = runtime.data.items.new_slot("魔魄", 10).ok();
        player.inventory.normalize_source_item_order();
        crate::effects::tick_player_effects(&mut player, &runtime.data.skills, 30);
        let world = crate::world::share(runtime);
        let session_id = "demon-soul-batch-mid-cap";
        crate::session::register_online_player(&world, session_id, &player)
            .await
            .unwrap();
        command(&player, &world, AssistantExchangeKind::DemonSoul, true, 1_000_000).await;
        let mut visibility =
            SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        let mut revision = 0;

        tick_session(session_id, &mut revision, &mut player, &world, &mut visibility, 0).await;
        let batch_msgs = tick_session(
            session_id,
            &mut revision,
            &mut player,
            &world,
            &mut visibility,
            1_000,
        )
        .await;

        assert_eq!(count_held_item(&player, "魔魄"), 0);
        assert_eq!(player.level, top_level);
        assert_eq!(crate::task_state::source_value(&player, "Day", "魔魄经验"), 10);
        // Only run #1 was below cap, so fixed 180k exp fires exactly once while all 10 source rewards run.
        let fixed_exp_lines = batch_msgs
            .iter()
            .filter(|m| matches!(m, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("魔魄助你修行")))
            .count();
        assert_eq!(
            fixed_exp_lines, 1,
            "fixed 180k exp must stop once level cap is reached mid-batch"
        );
        let fireworks = batch_msgs
            .iter()
            .filter(|m| matches!(m, S2cMsg::SkillPresentation { skill_id, .. } if skill_id.starts_with("效果/烟花/")))
            .count();
        assert_eq!(fireworks, 10, "all 10 source random rewards still settle normally");
    }

    #[tokio::test]
    async fn manual_cangxian_ten_exchange_matches_assistant_batch_under_scripts_fbs() {
        // Arrange: talk to 杭州城 藏仙 and choose 兑换10个 under the live scripts.fbs catalogue.
        let mut runtime = production_world();
        let selected = spec(AssistantExchangeKind::DemonSoul);
        let mut player = PlayerState {
            name: "藏仙手动十连测试".into(),
            map: "杭州城".into(),
            x: selected.destination.0,
            y: selected.destination.1,
            level: 80,
            asc_class: xlqy3_shared::models::AscClass::Third,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = runtime.data.items.new_slot("魔魄", 10).ok();
        player.inventory.normalize_source_item_order();
        let talk_script = runtime
            .data
            .task_ir
            .as_ref()
            .expect("scripts.fbs loaded")
            .script("talk\\杭州城\\藏仙.txt")
            .cloned()
            .expect("藏仙 talk script");
        let online = runtime.source_connection_snapshot();
        let mut dialogue =
            crate::task_ir::TaskDialogueSession::new(&talk_script, "npc:cangxian".into(), &player)
                .unwrap();
        let crate::world::World {
            data: game_data,
            maps,
            source_drops,
            source_death_scripts,
            ..
        } = &mut runtime;
        let ir = game_data.task_ir.as_ref().unwrap();
        let start = dialogue
            .start_with_authoritative_world_runtime(
                &mut player,
                &game_data.task_objectives,
                &game_data.items,
                &game_data.crafting,
                &game_data.skills,
                ir,
                &online,
                maps,
                &game_data.source_portals,
                &game_data.passability,
                source_drops,
                &game_data.source_flowers,
                source_death_scripts,
            )
            .unwrap();
        let mut advance = start;
        let mut offered_ten = false;
        let mut system_messages = Vec::new();
        let answers = ["魔魄兑换奖励。", "兑换10个"];
        for _ in 0..16 {
            system_messages.extend(advance.effects.system_messages.iter().cloned());
            if advance.complete {
                break;
            }
            let Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                choices,
                ..
            }) = advance.message.as_ref()
            else {
                panic!("unexpected 藏仙 step: {:?}", advance.message);
            };
            offered_ten |= choices.iter().any(|c| c.id == "exchange:10");
            let (resp_kind, choice_id) = match kind {
                xlqy3_shared::models::DialogueNodeKind::Choice
                | xlqy3_shared::models::DialogueNodeKind::ChoiceTable => {
                    let chosen = choices
                        .iter()
                        .find(|c| answers.iter().any(|a| c.label.contains(a)))
                        .unwrap_or_else(|| panic!("no 魔魄/兑换10个 choice in {choices:?}"));
                    (
                        xlqy3_shared::models::DialogueResponseKind::Choose,
                        chosen.id.clone(),
                    )
                }
                _ => (
                    xlqy3_shared::models::DialogueResponseKind::Continue,
                    String::new(),
                ),
            };
            advance = dialogue
                .respond_with_authoritative_world_runtime_input(
                    interaction_id,
                    node_id,
                    resp_kind,
                    &choice_id,
                    "",
                    &mut player,
                    &game_data.task_objectives,
                    &game_data.items,
                    &game_data.crafting,
                    &game_data.skills,
                    ir,
                    &online,
                    maps,
                    &game_data.source_portals,
                    &game_data.passability,
                    source_drops,
                    &game_data.source_flowers,
                    source_death_scripts,
                )
                .unwrap();
        }
        assert!(offered_ten, "藏仙 must offer 兑换10个 under scripts.fbs");
        assert!(advance.complete);
        assert_eq!(count_held_item(&player, "魔魄"), 0);
        assert_eq!(crate::task_state::source_value(&player, "Day", "魔魄经验"), 10);
        let fixed_exp_lines = system_messages
            .iter()
            .filter(|t| t.contains("魔魄助你修行"))
            .count();
        assert_eq!(fixed_exp_lines, 10);
    }
}
