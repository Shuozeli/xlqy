//! Per-connection hooks for the authenticated game loop.
//!
//! The WebSocket loop (`ws::game_loop`, used by the desktop, Web and native
//! clients over TCP `ws://` or the private Unix socket) is the only game loop;
//! the raw-TCP loop (`session::run_inner`) was retired 2026-11-15. The hooks
//! stay a separate module so per-iteration behaviour lives in one place and
//! cannot drift if another transport is added. `tests` enforces structurally
//! that `ws::game_loop` calls every hook and no hooked primitive directly, and
//! that no second loop reappears in `session.rs`.
//!
//! Per-iteration contract, in order:
//! 1. [`SessionLoopHooks::before_event`] at the top of every loop iteration,
//!    before the deadlines are computed and the next event is selected.
//! 2. [`SessionLoopHooks::effect_tick_ran`] in the one-second effect-tick arm.
//! 3. [`forward_map_events`] for the map broadcast events.
//! 4. [`SessionLoopHooks::retire_on_disconnect`] once the loop has ended, on
//!    every exit path, before the character is parked and the final save.
//! 5. [`SessionLoopHooks::consume_log_request`] for every inbound message
//!    before session handling (日志 pages are answered on the loop).
//!
//! On entry, [`write_entry_motion_plans`] replays active NPC paths for the
//! entities in the login `EnterMap`, and [`task_snapshot`] stamps the task log
//! with the simulation clock.

use std::borrow::Cow;
use std::sync::Arc;

use crate::session::{Out, Outgoing};
use anyhow::Result;
use rand::Rng;
use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::{
    item_preparation, npc_motion, skill_release::SkillCastWatch, source_receipt_context,
    speed_announcement::SpeedAnnouncement,
};
use crate::world::{MapEvent, SessionVisibility, SharedWorld};

mod after_login;
#[cfg(test)]
mod tests;

/// Connection-local state of the shared per-iteration hooks.
pub(crate) struct SessionLoopHooks {
    item_preparation: item_preparation::ItemPreparationWatch,
    item_preparation_tick: bool,
    skill_cast: SkillCastWatch,
    boss_notice_sent: bool,
    speed_announcement: SpeedAnnouncement,
    log_watch: crate::player_log::PlayerLogWatch,
    log_requests: crate::player_log::LogRequestLimiter,
    event_log: crate::player_log::CharacterLog,
    task_marks: crate::npc_task_marks::NpcTaskMarkWatch,
    receipt_context_epoch: u64,
    data: std::sync::Arc<crate::world::GameData>,
}

impl std::fmt::Debug for SessionLoopHooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionLoopHooks")
            .field("item_preparation", &self.item_preparation)
            .field("item_preparation_tick", &self.item_preparation_tick)
            .field("skill_cast", &self.skill_cast)
            .field("boss_notice_sent", &self.boss_notice_sent)
            .field("speed_announcement", &self.speed_announcement)
            .field("log_watch", &self.log_watch)
            .field("log_requests", &self.log_requests)
            .field("task_marks", &self.task_marks)
            .field("receipt_context_epoch", &self.receipt_context_epoch)
            .finish_non_exhaustive()
    }
}

impl SessionLoopHooks {
    /// The login baseline already carried the player's speed and no 聚气
    /// presentation is attached yet. Any legacy v10..=13 entries loaded on
    /// `player.event_log` are imported once into the standalone WAL store and
    /// cleared from `player`.
    pub(crate) async fn new(
        player: &mut PlayerState,
        data: &std::sync::Arc<crate::world::GameData>,
        storage_url: &str,
    ) -> Result<Self> {
        let event_log = {
            let storage_url = storage_url.to_owned();
            crate::runtime::storage_blocking(move || {
                Ok(crate::player_log::EventLogStore::for_storage_url(
                    &storage_url,
                ))
            })
            .await?
        };
        let legacy = player.event_log.drain_entries_after(0);
        let event_log = event_log.open_character(&player.name, legacy).await?;
        Ok(Self {
            item_preparation: item_preparation::ItemPreparationWatch::default(),
            item_preparation_tick: false,
            skill_cast: SkillCastWatch::default(),
            boss_notice_sent: false,
            speed_announcement: SpeedAnnouncement::announced(player),
            log_watch: crate::player_log::PlayerLogWatch::new(player),
            log_requests: crate::player_log::LogRequestLimiter::new(),
            event_log,
            task_marks: crate::npc_task_marks::NpcTaskMarkWatch::new(data.npc_task_marks.clone()),
            receipt_context_epoch: 0,
            data: std::sync::Arc::clone(data),
        })
    }

    /// Run at the top of every loop iteration: after the previous event has
    /// been applied and before the next one is selected.
    pub(crate) async fn before_event(
        &mut self,
        world: &SharedWorld,
        player: &mut PlayerState,
        writer: &mut Out,
    ) -> Result<()> {
        // Once per login, after its baseline.
        if !std::mem::replace(&mut self.boss_notice_sent, true) {
            for message in after_login::messages(world, player).await {
                writer.push(Outgoing::Message(message));
            }
        }
        // Any session event may have changed the authoritative speed; a stale
        // client speed makes every Run fail the RecvSpcRun check.
        if self.speed_announcement.observe(player) {
            writer.push(Outgoing::Message(super::projection::state_update_with(
                player, &self.data,
            )));
        }
        // 准备使用: derive the 聚气 start/cancel from the item timer, and
        // retire a timer orphaned by death or a map change.
        let variant = rand::thread_rng().gen_range(1..=3);
        let interrupted = player.pending_item_use.is_some()
            && crate::session::world_job::run(world, player, |job_world, job_player| {
                crate::session::world_job::with_player(job_world, job_player, |_, player| {
                    self.item_preparation.interrupt_orphaned(player)
                })
            })
            .await;
        let message = self.item_preparation.observe(
            player,
            std::mem::take(&mut self.item_preparation_tick),
            variant,
        );
        if let Some(message) = &message {
            writer.push(Outgoing::Message(message.clone()));
        }
        if interrupted || message.is_some() {
            item_preparation::publish(world, player, message, interrupted).await;
        }
        // A skill preparation that ended without its release: free the client.
        if let Some(message) = self.skill_cast.observe(player) {
            writer.push(Outgoing::Message(message.clone()));
            item_preparation::publish(world, player, Some(message), false).await;
        }
        // RecvSpcGetItem overflow reads AutoForm->IsRunning()/m_ItemLock.
        // Only lease World when an assistant runtime or item_lock actually changed.
        let epoch = crate::assistant::current_epoch();
        if self.receipt_context_epoch != epoch
            || player.inventory.source_receipt_context.item_lock != player.item_lock
        {
            source_receipt_context::refresh(world, player).await;
            self.receipt_context_epoch = epoch;
        }
        // 福利 grants of committed events become reward ledger rows.
        crate::rewards::session::flush_pending_grants(player, world).await;
        // 日志: diff level/death/quests/gold/挂机, then drain committed entries
        // into the standalone WAL store and push live append frames.
        self.log_watch.observe(player);
        let (frame, drained) = self.log_watch.flush_to_store(player, &mut self.event_log);
        if let Some(frame) = frame {
            writer.push(Outgoing::Encoded(frame));
        }
        if drained {
            let name = player.name.clone();
            crate::session::world_job::on_world(world, |job_world| {
                if let Some(online) = job_world.online.get_mut(&name) {
                    online.event_log.clear_entries();
                }
            })
            .await;
        }
        // ! / ? over task NPCs: one complete list per map/level/task change.
        if let Some(frame) = self.task_marks.take_frame(player) {
            writer.push(Outgoing::Encoded(frame));
        }
        // NPC_JUMP ends at its flight deadline (OnJump frame 0 → Stand).
        Box::pin(super::jump::expire_overdue(player, world, writer)).await?;
        Ok(())
    }

    /// Answer a `C2sPlayerLogRequest` with a page; true when `msg` was one
    /// and must not reach session handling.
    pub(crate) async fn consume_log_request(
        &mut self,
        msg: &xlqy3_shared::models::C2sMsg,
        player: &PlayerState,
        writer: &mut Out,
    ) -> Result<bool> {
        let Some(frame) = self
            .log_requests
            .answer_with_store(msg, &player.name, self.event_log.store())
            .await
        else {
            return Ok(false);
        };
        writer.push(Outgoing::Encoded(frame));
        Ok(true)
    }

    /// The one-second effect tick ran (it advances `m_ItemTimer`).
    pub(crate) fn effect_tick_ran(&mut self) {
        self.item_preparation_tick = true;
    }

    /// A closing connection can never finish a delayed item use: clear the
    /// timer and cancel its 聚气 effect for every viewer on that map.
    pub(crate) async fn retire_on_disconnect(
        &mut self,
        world: &SharedWorld,
        player: &mut PlayerState,
    ) {
        let message = crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(job_world, job_player, |_, player| {
                self.item_preparation.retire_on_disconnect(player)
            })
        })
        .await;
        if message.is_some() {
            item_preparation::publish(world, player, message, true).await;
        }
        self.log_watch.observe(player);
        let _ = self.log_watch.flush_to_store(player, &mut self.event_log);
    }
}

/// Apply map broadcasts to the owner, oldest first, and forward their visible
/// projections, each followed by the active motion plans of any entity it
/// introduces. One lease covers the whole batch.
pub(crate) async fn forward_map_events(
    world: &SharedWorld,
    player: &mut PlayerState,
    visibility: &mut SessionVisibility,
    writer: &mut Out,
    events: Vec<S2cMsg>,
) {
    let events = events.into_iter().map(MapEvent::new).map(Arc::new);
    crate::session::world_job::on_world(world, |world| {
        for event in events {
            forward_map_event_in(world, player, visibility, writer, event);
        }
    })
    .await;
}

/// Take the resting session view, filter `deliveries` by its subscription,
/// forward the batch, and rest the view back in a single world lease.
pub(crate) async fn forward_map_event_deliveries_with_view(
    world: &SharedWorld,
    player: &mut PlayerState,
    visibility: &mut SessionVisibility,
    map_rx: &mut Option<crate::world::MapSubscription>,
    writer: &mut Out,
    deliveries: Vec<crate::world::MapEventDelivery>,
) {
    crate::session::world_job::on_world(world, |w| {
        let had_resting_view = w
            .take_session_view(&player.name)
            .map(|view| {
                *visibility = view.visibility;
                *map_rx = view.subscription;
            })
            .is_some();
        if let Some(subscription) = map_rx.as_ref() {
            for delivery in deliveries {
                if subscription.accepts(&delivery) {
                    forward_map_event_in(w, player, visibility, writer, delivery.event);
                }
            }
        }
        // Only rest the view back when the session actually keeps its view in
        // `World::session_views` (the WS loop calls `start_view` on login;
        // scenario drivers own `visibility` and `map_rx` directly).
        if had_resting_view {
            let view = crate::world::SessionView::rest(player, visibility, map_rx);
            w.rest_session_view(&player.name, view);
        }
    })
    .await;
}

fn forward_map_event_in(
    world: &mut crate::world::World,
    player: &mut PlayerState,
    visibility: &mut SessionVisibility,
    writer: &mut Out,
    event: Arc<MapEvent>,
) {
    let player_changed = super::authoritative_event_concerns_player(player, &event) && {
        let stats = crate::effects::effective_player_stats(player, &world.data.skills);
        crate::session::world_job::run_leased(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(job_world, job_player, |_, player| {
                super::apply_authoritative_event_to_player_with_stats(player, &event, stats)
            })
        })
    };
    let Some(told) = visibility.filter_map_event_in(&event, &player.map, player.x, player.y, world)
    else {
        return;
    };
    if let S2cMsg::NpcChanged { npc } = &*told {
        tracing::debug!(
            viewer = %player.name,
            actor = %npc.name,
            on_sale = npc.on_sale,
            "forwarding visible player projection"
        );
    }
    let plans = npc_motion::plans_in(world, &player.map, &told);
    writer.push(match told {
        Cow::Borrowed(_) => Outgoing::MapEvent(event),
        Cow::Owned(message) => Outgoing::Message(message),
    });
    for plan in plans {
        writer.push(Outgoing::Message(plan));
    }
    if player_changed {
        writer.push(Outgoing::Message(super::projection::state_update_with(
            player,
            &world.data,
        )));
    }
}

/// Replay the active NPC paths for the entities of the login `EnterMap`.
///
/// The WebSocket client drops incremental events that precede its
/// `WorldSnapshot`, so the WS loop calls this after the baseline.
pub(crate) async fn write_entry_motion_plans(
    world: &SharedWorld,
    player: &PlayerState,
    writer: &mut Out,
    enter_map: &S2cMsg,
) -> Result<()> {
    crate::session::world_job::on_world(world, |job_world| {
        write_entry_motion_plans_in(&mut *job_world, player, writer, enter_map)
    })
    .await
}

/// [`write_entry_motion_plans`] on the world itself (inside a world job).
pub(crate) fn write_entry_motion_plans_in(
    world: &mut crate::world::World,
    player: &PlayerState,
    writer: &mut Out,
    enter_map: &S2cMsg,
) -> Result<()> {
    let plans = npc_motion::plans_in(world, &player.map, enter_map);
    super::write_s2c_messages(writer, &plans)
}

/// Login task-log snapshot stamped with the (debug-controllable) simulation
/// clock rather than the wall clock.
pub(crate) fn task_snapshot(
    player: &PlayerState,
    data: &crate::world::GameData,
    clock: &dyn engine_clock::SimulationClock,
) -> S2cMsg {
    crate::task_state::snapshot_at(
        player,
        data,
        i64::try_from(clock.unix_time_ms() / 1_000).unwrap_or(i64::MAX),
    )
}
