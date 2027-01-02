//! Shared S2C FlatBuffers inbound dispatcher for both Web (`wasm32`) and Native
//! desktop adapters.
//!
//! Transport-specific concerns (WebSocket vs tungstenite, socket path
//! correlation, auto-login character selection, browser logging) stay in
//! `platform/web` and `platform/native`; every gameplay state mutation and
//! presentation queue projection runs here once so the two targets never drift.

mod action;
mod assistant;
mod movement;
mod world;

use crate::runtime::inbox::{
    self, MovementTransportEvent, MOVEMENT_TRANSPORT_INBOX, MOVE_INBOX, SCREEN_FADE_INBOX,
    SESSION_INBOX, SKILL_PRESENTATION_INBOX, UI_INBOX,
};

/// Transport hooks supplied by the active platform adapter (Web or Native).
pub(crate) struct InboundTransport {
    /// Send a follow-up C2S frame (e.g. `OpenShop`, workshop auto-refresh).
    pub send: fn(&[u8]),
    /// Fallible send used by RTT latency ping probes on heartbeat.
    pub try_send: fn(&[u8]) -> Result<(), &'static str>,
    /// Optional diagnostic log sink (browser console / native stderr).
    pub log: fn(&str),
    /// Called when a `World` snapshot or `Heartbeat` confirms the link is live.
    pub on_live: fn(),
    /// Source meditation action name applied on local `PlayerSit`.
    pub sit_action: &'static str,
}

/// Push a session-flow event using the mapping shared with every client.
pub(crate) fn push_session_event(event: &xlqy_wire::S2cKind) {
    if let Some(event) = xlqy_wire::session_link::session_event(event) {
        SESSION_INBOX.lock().unwrap().push(event);
    }
}

/// Apply a full `S2cKind::World` snapshot hydrated from `FBS_CATALOGUE`.
pub(crate) fn apply_world_snapshot(
    incoming: Box<xlqy_core::WorldSnapshot>,
    first_world: bool,
    on_live: fn(),
) {
    world::snapshot(incoming, first_world, on_live);
}

/// Dispatch one decoded S2C gameplay event that is not transport-specific
/// (`MapResource`, `PathResponse`, `CorrelatedPathResponse`, `ResourceError`,
/// `LoginOk`, and `World` are handled by the platform adapter or helpers above).
pub(crate) fn dispatch_event(
    event: xlqy_wire::S2cKind,
    raw_frame: &[u8],
    transport: &InboundTransport,
) {
    match event {
        xlqy_wire::S2cKind::Catalogue(items, skills, visuals, query, recipes) => {
            world::catalogue(items, skills, visuals, query, recipes);
        }
        xlqy_wire::S2cKind::ActionResult(outcome) => action::dispatch(outcome, transport.send),
        xlqy_wire::S2cKind::PlayerHit {
            target, is_crit, ..
        } => {
            let local_name = inbox::FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .map(|w| w.char.name.clone());
            inbox::record_player_hit_crit(&target, is_crit, local_name.as_deref());
        }
        xlqy_wire::S2cKind::RankingList { category, rows } => {
            crate::ranking_inbox::receive(category, rows);
        }
        xlqy_wire::S2cKind::RankingFailed { category, reason } => {
            (transport.log)(&format!("[fbs] ranking request failed: {reason}"));
            crate::ranking_inbox::failed(category);
        }
        xlqy_wire::S2cKind::AssistantSnapshot(state) => assistant::snapshot(state),
        xlqy_wire::S2cKind::AssistantStateChanged(state) => assistant::state_changed(state),
        xlqy_wire::S2cKind::AssistantControlResult(result) => {
            assistant::control_result(result, transport.log);
        }
        xlqy_wire::S2cKind::AssistantConfigChanged {
            config_revision,
            config_version,
            validated_config,
        } => assistant::config_changed(config_revision, config_version, validated_config),
        event @ (xlqy_wire::S2cKind::PlayerRun { .. }
        | xlqy_wire::S2cKind::PlayerStand { .. }
        | xlqy_wire::S2cKind::PlayerSit { .. }) => movement::dispatch(&event, transport.sit_action),
        event @ xlqy_wire::S2cKind::EnterMap { .. } => {
            if world::apply(&event, transport.send) {
                inbox::begin_placement();
            }
        }
        xlqy_wire::S2cKind::PlayerJump(jump) => {
            world::apply_without_screen_revision(&xlqy_wire::S2cKind::PlayerJump(jump.clone()));
            inbox::REMOTE_JUMP_INBOX.lock().unwrap().push(jump);
        }
        xlqy_wire::S2cKind::MoveResult { x, y, accepted } => {
            world::apply_without_screen_revision(&xlqy_wire::S2cKind::MoveResult {
                x,
                y,
                accepted,
            });
            MOVE_INBOX.lock().unwrap().push((x, y, accepted));
        }
        xlqy_wire::S2cKind::MoveAck(ack) => {
            let accepted = matches!(
                ack.kind,
                xlqy_wire::MoveAckKind::Ack | xlqy_wire::MoveAckKind::Stale
            );
            world::apply_without_screen_revision(&xlqy_wire::S2cKind::MoveAck(ack.clone()));
            MOVE_INBOX
                .lock()
                .unwrap()
                .push((ack.position.x, ack.position.y, accepted));
        }
        xlqy_wire::S2cKind::ActorMotionPlan(plan) => {
            if world::apply_without_screen_revision(&xlqy_wire::S2cKind::ActorMotionPlan(
                plan.clone(),
            )) {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Plan(plan),
                    ));
            }
        }
        xlqy_wire::S2cKind::ActorRunReaffirmed(reaffirmed) => {
            if world::apply_without_screen_revision(&xlqy_wire::S2cKind::ActorRunReaffirmed(
                reaffirmed.clone(),
            )) {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Reaffirmed(reaffirmed),
                    ));
            }
        }
        xlqy_wire::S2cKind::ActorMotionStopped(stopped) => {
            if world::apply(
                &xlqy_wire::S2cKind::ActorMotionStopped(stopped.clone()),
                transport.send,
            ) {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Stopped(stopped),
                    ));
            }
        }
        xlqy_wire::S2cKind::SkillPresentation(presentation) => {
            SKILL_PRESENTATION_INBOX.lock().unwrap().push(presentation);
        }
        xlqy_wire::S2cKind::ScreenFade(fade) => {
            SCREEN_FADE_INBOX.lock().unwrap().push(fade);
        }
        event @ (xlqy_wire::S2cKind::MapPresentation { .. }
        | xlqy_wire::S2cKind::LevelUp { .. }) => inbox::route_map_presentation(event),
        xlqy_wire::S2cKind::Heartbeat { server_time_ms, .. } => {
            crate::runtime::latency::heartbeat_received(server_time_ms, transport.try_send);
            (transport.on_live)();
        }
        xlqy_wire::S2cKind::Pong { nonce } => crate::runtime::latency::receive_pong(nonce),
        xlqy_wire::S2cKind::TaskPanel {
            kind,
            value,
            npc_id,
        } => match kind {
            xlqy_core::TaskPanelKind::Shop if !value.is_empty() => {
                (transport.send)(&xlqy_wire::encode_client_command(
                    &xlqy_app::ClientCommand::OpenShop {
                        shop_id: value,
                        npc_id,
                    },
                ));
            }
            xlqy_core::TaskPanelKind::Store => {
                UI_INBOX.lock().unwrap().push("open:Storage".into());
                UI_INBOX.lock().unwrap().push("open:Inventory".into());
            }
            xlqy_core::TaskPanelKind::TopTen => crate::ranking_inbox::open(),
            _ => {}
        },
        xlqy_wire::S2cKind::Other(kind) => {
            let _ = inbox::receive_other(kind, raw_frame);
        }
        xlqy_wire::S2cKind::Invalid(error) => {
            (transport.log)(&format!("[fbs] invalid s2c: {error}"));
        }
        other => {
            world::apply(&other, transport.send);
        }
    }
}
