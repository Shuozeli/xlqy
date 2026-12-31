//! XLQY's side of the engine session loop ([`engine_session::drive`]).
//!
//! Each method is one former arm of the `tokio::select!` in
//! `ws::game_loop`, moved verbatim: the engine now owns the waiting (and
//! its priority order), this module owns what happens. The timer order of
//! [`XlqySession::timers`] is the former arm order and must not change.

use std::time::{Duration, Instant};

use engine_clock::SharedSimulationClock;
use engine_session::commands::Phase;
use engine_session::{EventSource, Flow, Io, SessionHandler, Timer};
use xlqy3_shared::encode::decode_c2s;
use xlqy3_shared::item_ledger::{self, Cause, Kind};
use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::{latency_probe, resource_requests, set_locale};
use crate::commands::Handler;
use crate::item_ledger::causes;
use crate::session::saves_gate;
use crate::session::takeover::SessionTakeover;
use crate::session::v3_state::{StateLink, Turn};
use crate::session::world_job::{self, turn};
use crate::session::{Outgoing, SessionChannelEvent, SessionChannels};
use crate::world::{SessionVisibility, SharedWorld};

type MapIo<'a> = Io<'a, Outgoing, crate::world::MapSubscription>;

/// One connected player's state as the handlers see it.
pub(super) struct XlqySession<'a> {
    pub world: &'a SharedWorld,
    pub storage_url: &'a str,
    pub account: &'a str,
    pub session_token: &'a str,
    pub session_locale: &'a xlqy3_shared::i18n::SessionLocale,
    pub takeover: &'a SessionTakeover,
    pub player: &'a mut PlayerState,
    /// The change of the character that `player` is a copy of.
    pub seen: turn::Seen,
    pub revision: &'a mut i64,
    pub visibility: &'a mut SessionVisibility,
    pub loop_hooks: &'a mut crate::session::loop_hooks::SessionLoopHooks,
    /// Set when a newer login of the account took this session over.
    pub taken_over: &'a mut bool,
    pub resource_limiter: resource_requests::ResourceRequestLimiter,
    pub ping_limiter: latency_probe::PingLimiter,
    pub simulation_clock: SharedSimulationClock,
    pub debug_simulation: bool,
    pub assistant_tick_deadline: Instant,
    pub effect_tick_deadline: Instant,
    pub dialogue_timer_epoch: u64,
    pub source_sleep_deadline: Option<Instant>,
    pub screen_fade_deadline: Option<Instant>,
    /// The moments of the timers before `ASSISTANT` in this turn of the loop.
    pub fires_at: [Option<Instant>; ASSISTANT],
    pub idle_timers: super::idle_timer::IdleTimers,
    /// What this client was sent of 3.0's state and the ordinary bag.
    pub v3_state: StateLink,
    /// The operator log of where the character is and what it does.
    pub activity: crate::activity_log::Presence,
}

const ASSISTANT_TICK: Duration = Duration::from_millis(100);
/// An assistant this far behind drops the ticks it missed.
const ASSISTANT_MAX_LAG: Duration = Duration::from_secs(1);

/// The assistant's tick after the one due at `due`. A session that fell far
/// behind goes on from `now`: replaying minutes of missed ticks would keep it
/// behind. A debug clock jumps on purpose, so there every tick runs.
fn next_assistant_tick(due: Instant, now: Instant, debug_simulation: bool) -> Instant {
    let next = due + ASSISTANT_TICK;
    if !debug_simulation && now.saturating_duration_since(next) > ASSISTANT_MAX_LAG {
        return now + ASSISTANT_TICK;
    }
    next
}

/// Timer indices, in priority order.
const ATTACK: usize = 0;
const SKILL: usize = 1;
const SOURCE_SLEEP: usize = 2;
const SCREEN_FADE: usize = 3;
const ASSISTANT: usize = 4;
const EFFECT: usize = 5;
/// What the log calls a turn of each timer.
const TIMER_TURNS: [&str; 6] = [
    "the basic attack's timer",
    "the skill timer",
    "a script's sleep",
    "a screen fade",
    "the assistant's timer",
    "the one-second timer",
];

/// Why a turn of each timer changes something, for the item ledger.
fn timer_cause(index: usize) -> Cause {
    let kind = match index {
        ATTACK | SKILL => Kind::Fight,
        SOURCE_SLEEP | SCREEN_FADE => Kind::Script,
        _ => Kind::Timer,
    };
    Cause {
        assistant: index == ASSISTANT,
        ..Cause::new(kind)
    }
}

/// A script's timer goes on with something that the player did.
fn timer_turn(index: usize) -> Turn {
    match index {
        SOURCE_SLEEP | SCREEN_FADE => Turn::Other,
        _ => Turn::ByItself,
    }
}

/// A session's map subscription is a marker the session checks deliveries
/// against (stage 3c): the world delivers map events on the session's
/// `map_events` lane, so the subscription itself yields nothing.
impl EventSource for crate::world::MapSubscription {
    type Event = S2cMsg;

    async fn recv(&mut self) -> Option<S2cMsg> {
        std::future::pending().await
    }
}

impl EventSource for SessionChannels {
    type Event = SessionChannelEvent;

    async fn recv(&mut self) -> Option<SessionChannelEvent> {
        SessionChannels::recv(self).await
    }
}

impl SessionHandler for XlqySession<'_> {
    type Message = Outgoing;
    type MapEvent = S2cMsg;
    type MapEvents = crate::world::MapSubscription;
    type Event = SessionChannelEvent;

    async fn before_event(&mut self, io: &mut MapIo<'_>) -> anyhow::Result<()> {
        #[cfg(test)]
        super::session_guard::test_hooks::panic_if_armed(&self.player.name);
        // Another player may have changed the character since the last turn.
        turn::refresh(self.world, self.player, &mut self.seen, self.revision);
        // Shared hooks: speed, 聚气 preparation, receipt context.
        let hooks = turn::in_one_go(
            "the hooks before a turn",
            self.loop_hooks
                .before_event(self.world, self.player, &mut *io.send),
        )
        .await;
        self.settle(io, Turn::Other);
        hooks
    }

    async fn timers(&mut self) -> Vec<Timer> {
        let epoch = crate::world::task_dialogues::timer_epoch();
        if self.dialogue_timer_epoch != epoch {
            let (sleep, fade) =
                crate::world::task_dialogues::next_deadlines(self.world, &self.player.name).await;
            self.source_sleep_deadline = sleep;
            self.screen_fade_deadline = fade;
            self.dialogue_timer_epoch = epoch;
        }
        let mut timers = vec![Timer::simulation(None); 6];
        timers[ATTACK] = Timer::simulation(crate::session::next_basic_attack_deadline(self.player));
        timers[SKILL] = Timer::simulation(crate::session::next_skill_deadline(self.player));
        timers[SOURCE_SLEEP] = Timer::wall(self.source_sleep_deadline);
        timers[SCREEN_FADE] = Timer::wall(self.screen_fade_deadline);
        self.fires_at = std::array::from_fn(|index| timers[index].at);
        timers[ASSISTANT] = Timer::simulation(Some(self.assistant_tick_deadline));
        timers[EFFECT] = Timer::simulation(Some(self.effect_tick_deadline));
        timers
    }

    async fn on_takeover(&mut self, io: &mut MapIo<'_>) -> Flow {
        if self.takeover_is_restart() {
            // Server restart: save and leave; the close frame tells the
            // client to reconnect quietly.
            tracing::info!("[ws] '{}' saving for a server restart", self.player.name);
            return Flow::Leave;
        }
        // A newer login of this account took over: tell this client why,
        // then leave; the character waits for the newer login (stage 3a).
        tracing::info!("[ws] '{}' taken over by a newer login", self.player.name);
        *self.taken_over = true;
        let kick = S2cMsg::Kick {
            reason: crate::session::takeover::TAKEN_OVER.into(),
        };
        io.send.push(Outgoing::Message(kick));
        Flow::Leave
    }

    async fn on_frame(&mut self, io: &mut MapIo<'_>, buf: Vec<u8>) -> Flow {
        if self.world.open().saving_has_failed() {
            // Whatever it asks for could not be saved.
            io.send.push(Outgoing::Message(saves_gate::farewell()));
            return Flow::Leave;
        }
        let msg = match decode_c2s(&buf) {
            Err(e) => {
                tracing::warn!("[ws] decode: {e}");
                return Flow::Leave;
            }
            Ok(msg) => msg,
        };
        let handler = match super::command_handler(&msg, Phase::InWorld) {
            engine_session::lobby::Gate::Run(handler) => handler,
            engine_session::lobby::Gate::Ignore => return Flow::Continue,
            engine_session::lobby::Gate::Disconnect => return Flow::Leave,
        };
        // Requests that do not touch the game are answered outside a turn:
        // some wait for storage or for the log.
        if !matches!(handler, Handler::World) {
            let flow = self.answer_request(io, &buf, msg, handler).await;
            self.settle(io, Turn::Other);
            return flow;
        }
        let kind = Turn::of_message(&msg);
        let flow = turn::in_one_go("a client frame", async {
            turn::begin(
                self.world,
                self.player,
                &mut self.seen,
                self.revision,
                self.visibility,
                io.map_events,
            );
            item_ledger::work_starts(&self.player.name, causes::of_message(&msg));
            let answer_waits = saves_gate::answer_waits(&self.world.open(), self.player, &msg);
            let flow = Box::pin(self.play(io, msg)).await;
            if answer_waits {
                self.world.open().answer_once_saved(&self.player.name);
            }
            turn::end(
                self.world,
                self.player,
                self.revision,
                self.visibility,
                io.map_events,
            );
            flow
        })
        .await;
        self.once_saved(io, kind, flow).await
    }

    async fn on_event(&mut self, io: &mut MapIo<'_>, event: SessionChannelEvent) -> Flow {
        if matches!(event, SessionChannelEvent::Stalled) {
            if self.world.open().saving_has_failed() {
                io.send.push(Outgoing::Message(saves_gate::farewell()));
            }
            tracing::warn!(character = %self.player.name, "[ws] session lanes closed; ending the link");
            return Flow::Leave;
        }
        // Map events change the character only inside world jobs, and their
        // handler takes and rests the view inside the same lease. Every
        // other event is a turn like a frame.
        if let SessionChannelEvent::MapEvents(deliveries) = event {
            crate::session::loop_hooks::forward_map_event_deliveries_with_view(
                self.world,
                self.player,
                self.visibility,
                io.map_events,
                &mut *io.send,
                deliveries,
            )
            .await;
            self.settle(io, Turn::Other);
            return Flow::Continue;
        }
        let flow = turn::in_one_go("a session event", async {
            turn::begin(
                self.world,
                self.player,
                &mut self.seen,
                self.revision,
                self.visibility,
                io.map_events,
            );
            item_ledger::work_starts(&self.player.name, causes::of_event(&event));
            let answer_waits = saves_gate::event_waits(&event);
            let flow = Box::pin(self.event_without_view_swap(io, event)).await;
            if answer_waits {
                self.world.open().answer_once_saved(&self.player.name);
            }
            turn::end(
                self.world,
                self.player,
                self.revision,
                self.visibility,
                io.map_events,
            );
            flow
        })
        .await;
        self.once_saved(io, Turn::Other, flow).await
    }

    async fn on_map_event(&mut self, io: &mut MapIo<'_>, ev: S2cMsg) -> Flow {
        if let S2cMsg::NpcChanged { npc } = &ev {
            tracing::debug!(
                viewer = %self.player.name,
                actor = %npc.name,
                on_sale = npc.on_sale,
                "WebSocket received map player projection"
            );
        }
        crate::session::loop_hooks::forward_map_events(
            self.world,
            self.player,
            self.visibility,
            &mut *io.send,
            vec![ev],
        )
        .await;
        self.settle(io, Turn::Other);
        Flow::Continue
    }

    async fn on_timer(&mut self, io: &mut MapIo<'_>, index: usize) -> Flow {
        let flow = turn::in_one_go(TIMER_TURNS[index], async {
            turn::begin(
                self.world,
                self.player,
                &mut self.seen,
                self.revision,
                self.visibility,
                io.map_events,
            );
            item_ledger::work_starts(&self.player.name, timer_cause(index));
            let answer_waits = saves_gate::timer_waits(self.player);
            let flow = Box::pin(self.timer(io, index)).await;
            if answer_waits {
                self.world.open().answer_once_saved(&self.player.name);
            }
            turn::end(
                self.world,
                self.player,
                self.revision,
                self.visibility,
                io.map_events,
            );
            flow
        })
        .await;
        self.once_saved(io, timer_turn(index), flow).await
    }

    fn on_idle(&mut self, idle: Duration) {
        tracing::info!(
            "[ws] '{}' sent nothing for {} s; closing the idle connection",
            self.player.name,
            idle.as_secs()
        );
    }

    async fn on_heartbeat(&mut self, io: &mut MapIo<'_>, sequence: u32) -> Flow {
        // Transport liveness is wall-clock infrastructure, not game
        // simulation. It must continue while debug time is paused.
        io.send
            .push(Outgoing::Encoded(crate::snapshot::encode_heartbeat_at(
                sequence,
                (*self.revision).max(0) as u64,
                self.simulation_clock.unix_time_ms(),
            )));
        self.settle(io, Turn::ByItself);
        // The operator's presence line rides the same wall-clock beat.
        if let Some(line) = self.activity.due(self.player, Instant::now()) {
            crate::activity_log::log(&line);
        }
        Flow::Continue
    }
}

impl XlqySession<'_> {
    /// The end of a turn: what it did with other players goes out once it is
    /// in storage. If that cannot be done, the player hears why instead and
    /// leaves.
    async fn once_saved(&mut self, io: &mut MapIo<'_>, turn: Turn, flow: Flow) -> Flow {
        self.settle(io, turn);
        if self.world.answer_may_go(&self.player.name).await {
            return flow;
        }
        *io.send = Default::default();
        io.send.push(Outgoing::Message(saves_gate::farewell()));
        Flow::Leave
    }

    /// 3.0's state goes out behind the answers of the turn, if it has to.
    fn settle(&mut self, io: &mut MapIo<'_>, turn: Turn) {
        self.v3_state
            .settle(self.world, self.player, turn, Instant::now(), io.send);
    }

    /// A session event (see `on_event`) where the caller already manages the
    /// resting view (or the event arm does so within a single world lease).
    async fn event_without_view_swap(
        &mut self,
        io: &mut MapIo<'_>,
        event: SessionChannelEvent,
    ) -> Flow {
        let delivered = crate::session::deliver_session_channel_event(
            event,
            self.account,
            self.revision,
            self.player,
            self.world,
            self.storage_url,
            &mut *io.send,
            io.map_events,
            self.visibility,
        )
        .await;
        if let Err(error) = delivered {
            tracing::warn!("[ws] session channel: {error:#}");
            return Flow::Leave;
        }
        Flow::Continue
    }

    /// Answer a request that does not touch the game (see `on_frame`).
    async fn answer_request(
        &mut self,
        io: &mut MapIo<'_>,
        buf: &[u8],
        msg: xlqy3_shared::models::C2sMsg,
        handler: Handler,
    ) -> Flow {
        match handler {
            Handler::Ping => {
                if let Err(e) =
                    latency_probe::consume(&mut *io.send, &msg, &mut self.ping_limiter).await
                {
                    tracing::warn!("[ws] pong: {e}");
                    return Flow::Leave;
                }
            }
            Handler::PlayerLog => {
                if let Err(e) = self
                    .loop_hooks
                    .consume_log_request(&msg, self.player, &mut *io.send)
                    .await
                {
                    tracing::warn!("[ws] player log page: {e}");
                    return Flow::Leave;
                }
            }
            Handler::Locale => {
                let before = self.session_locale.get();
                if let Err(e) = set_locale::respond(
                    &msg,
                    xlqy3_shared::catalogue_asset::requested_hash(buf),
                    &mut *io.send,
                    self.session_locale,
                    self.world,
                    self.player,
                    self.simulation_clock.as_ref(),
                )
                .await
                {
                    tracing::warn!("[ws] set locale: {e}");
                    return Flow::Leave;
                }
                if self.session_locale.get() != before {
                    self.v3_state.start_over();
                }
            }
            Handler::Resource => {
                if let Some(frame) = resource_requests::respond(
                    &msg,
                    self.player,
                    self.world,
                    &mut self.resource_limiter,
                ) {
                    io.send.push(Outgoing::Encoded(frame));
                }
            }
            Handler::RevokeResume => {
                super::revoke_remembered_login(&msg, self.storage_url).await;
            }
            Handler::World | Handler::Login | Handler::Lobby => {}
        }
        Flow::Continue
    }

    /// A game command, as a turn (see `on_frame`).
    async fn play(&mut self, io: &mut MapIo<'_>, msg: xlqy3_shared::models::C2sMsg) -> Flow {
        self.activity.command(msg.name());
        if let Err(e) = crate::session::handle_authenticated_msg(
            msg,
            self.account,
            self.revision,
            self.player,
            self.world,
            self.storage_url,
            &mut *io.send,
            io.map_events,
            self.visibility,
        )
        .await
        {
            if engine_net::disconnect::is_expected_close(&e) {
                tracing::info!("[ws] '{}' left: {e}", self.player.name);
            } else {
                tracing::warn!("[ws] handler: {e}");
            }
            return Flow::Leave;
        }
        Flow::Continue
    }

    /// The dialogue's timer waits, or the script ends and its player is told.
    async fn dialogue_timer_failed(&mut self, io: &mut MapIo<'_>) {
        let messages =
            crate::world::task_dialogues::timer_failed(self.world, &self.player.name).await;
        for message in messages {
            io.send.push(Outgoing::Message(message));
        }
    }

    /// The timer `index` fires without end and without effect: what it
    /// belongs to is given up.
    async fn stop_timer(&mut self, io: &mut MapIo<'_>, index: usize) {
        tracing::error!(
            character = %self.player.name,
            "[ws] {} fired again and again without any effect; it is stopped",
            TIMER_TURNS[index]
        );
        if matches!(index, SOURCE_SLEEP | SCREEN_FADE) {
            let told =
                crate::world::task_dialogues::timer_without_effect(self.world, &self.player.name)
                    .await;
            for message in told {
                io.send.push(Outgoing::Message(message));
            }
            return;
        }
        world_job::run(self.world, self.player, |world, name| {
            world_job::with_player(world, name, |_, player| match index {
                ATTACK => crate::player_targets::clear_basic_attack(player),
                _ => {
                    player.pending_skill_cast = None;
                    player.skill_release_tail = None;
                    player.pending_skill_impacts.clear();
                }
            });
        })
        .await;
    }

    /// A timer that fired, as a turn (see `on_timer`).
    async fn timer(&mut self, io: &mut MapIo<'_>, index: usize) -> Flow {
        let moment = self.fires_at.get(index).copied().flatten();
        if self.idle_timers.fired(index, moment) {
            self.stop_timer(io, index).await;
            return Flow::Continue;
        }
        match index {
            ATTACK => {
                if let Err(error) = crate::session::advance_basic_attack(
                    self.account,
                    self.revision,
                    self.player,
                    self.world,
                    self.storage_url,
                    &mut *io.send,
                )
                .await
                {
                    tracing::warn!("[ws] attack timer: {error}");
                    return Flow::Leave;
                }
            }
            SKILL => {
                if let Err(error) = crate::session::advance_skill_deadline(
                    self.account,
                    self.revision,
                    self.player,
                    self.world,
                    self.storage_url,
                    &mut *io.send,
                    io.map_events,
                    self.visibility,
                )
                .await
                {
                    tracing::warn!("[ws] skill timer: {error}");
                    return Flow::Leave;
                }
            }
            SOURCE_SLEEP => {
                if let Err(error) = crate::session::handle_source_sleep_timer(
                    self.account,
                    self.revision,
                    self.player,
                    self.world,
                    self.storage_url,
                    &mut *io.send,
                    io.map_events,
                    self.visibility,
                )
                .await
                {
                    tracing::warn!("[ws] source Sleep timer: {error}");
                    self.dialogue_timer_failed(io).await;
                }
            }
            SCREEN_FADE => {
                if let Err(error) = crate::session::handle_screen_fade_timer(
                    self.account,
                    self.revision,
                    self.player,
                    self.world,
                    self.storage_url,
                    &mut *io.send,
                    io.map_events,
                    self.visibility,
                )
                .await
                {
                    tracing::warn!("[ws] source screen-fade timer: {error}");
                    self.dialogue_timer_failed(io).await;
                }
            }
            ASSISTANT => {
                self.assistant_tick_deadline = next_assistant_tick(
                    self.assistant_tick_deadline,
                    self.simulation_clock.now(),
                    self.debug_simulation,
                );
                let assistant_poll_ms = self
                    .debug_simulation
                    .then(|| self.simulation_clock.unix_time_ms());
                if let Err(error) = crate::session::handle_assistant_tick(
                    self.account,
                    self.revision,
                    self.player,
                    self.world,
                    self.storage_url,
                    &mut *io.send,
                    io.map_events,
                    self.visibility,
                )
                .await
                {
                    tracing::warn!("[ws] assistant tick: {error}");
                    return Flow::Leave;
                }
                if let Some(assistant_poll_ms) = assistant_poll_ms {
                    let mut world = self.world.lease().await;
                    if let Some(poll) = world
                        .debug_assistant_poll_phase
                        .get_mut(&self.player.name)
                        .filter(|poll| poll.session_token == self.session_token)
                    {
                        poll.last_poll_ms = Some(assistant_poll_ms);
                        poll.next_deadline = self.assistant_tick_deadline;
                    }
                }
            }
            EFFECT => {
                self.effect_tick_deadline += Duration::from_secs(1);
                self.loop_hooks.effect_tick_ran();
                if let Err(error) = crate::session::advance_effect_tick(
                    self.account,
                    self.revision,
                    self.player,
                    self.world,
                    self.storage_url,
                    &mut *io.send,
                    io.map_events,
                    self.visibility,
                )
                .await
                {
                    tracing::warn!("[ws] effect timer: {error}");
                    return Flow::Leave;
                }
            }
            _ => {}
        }
        Flow::Continue
    }

    fn takeover_is_restart(&self) -> bool {
        self.takeover.is_restart()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_assistant_slightly_behind_runs_every_tick() {
        // Arrange
        let due = Instant::now();

        // Act
        let next = next_assistant_tick(due, due + Duration::from_millis(500), false);

        // Assert
        assert_eq!(next, due + ASSISTANT_TICK);
    }

    #[test]
    fn an_assistant_far_behind_goes_on_from_now() {
        // Arrange
        let due = Instant::now();
        let now = due + Duration::from_secs(60);

        // Act
        let next = next_assistant_tick(due, now, false);

        // Assert
        assert_eq!(next, now + ASSISTANT_TICK);
    }

    #[test]
    fn a_debug_clock_jump_runs_every_tick() {
        // Arrange
        let due = Instant::now();

        // Act
        let next = next_assistant_tick(due, due + Duration::from_secs(60), true);

        // Assert
        assert_eq!(next, due + ASSISTANT_TICK);
    }
}
