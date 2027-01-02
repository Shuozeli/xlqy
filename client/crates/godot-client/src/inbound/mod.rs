//! Authoritative S2C FlatBuffers receive pipeline for the native Godot client.

mod assistant;
mod movement;
mod world;

pub use world::catalogue;

use std::sync::atomic::Ordering;

use assistant::{apply_assistant_config, dispatch_assistant_snapshot};
use movement::{dispatch_action, dispatch_movement};
use world::{apply_world, snapshot};

use crate::{
    MovementTransportEvent, ASSISTANT_SERVER_VIEW, FBS_WORLD, FBS_WORLD_REVISION, MAP_INBOX,
    MOVEMENT_TRANSPORT_INBOX, MOVE_INBOX, PATH_INBOX, SCREEN_FADE_INBOX, SERVER_TIME_INBOX,
    SESSION_INBOX, SKILL_PRESENTATION_INBOX, UI_INBOX,
};

fn dispatch_session(event: &xlqy_wire::S2cKind) {
    if let Some(ev) = xlqy_wire::session_link::session_event(event) {
        SESSION_INBOX.lock().unwrap().push(ev);
    }
}

pub fn dispatch_s2c(frame: &[u8]) {
    if crate::runtime::reconnect::receive_token(frame) {
        return;
    }
    let event = xlqy_wire::decode_s2c(frame);
    match event {
        event @ (xlqy_wire::S2cKind::LoginOk(_)
        | xlqy_wire::S2cKind::CreateCharResult { .. }
        | xlqy_wire::S2cKind::LoginFail(_)
        | xlqy_wire::S2cKind::SelectCharFail(_)
        | xlqy_wire::S2cKind::DeleteCharResult { .. }
        | xlqy_wire::S2cKind::Kick(_)) => dispatch_session(&event),
        xlqy_wire::S2cKind::Catalogue(items, skills, visuals, query, recipes) => {
            if let Some(names) = xlqy_wire::i18n_link::display_names_of_frame(frame) {
                xlqy_core::i18n::install_display_names(names);
            }
            catalogue(items, skills, visuals, query, recipes);
        }
        xlqy_wire::S2cKind::World(w) => snapshot(w),
        xlqy_wire::S2cKind::MapResource(res) => {
            if MAP_INBOX.lock().unwrap().is_none() {
                *MAP_INBOX.lock().unwrap() = Some(*res);
            }
        }
        xlqy_wire::S2cKind::PathResponse(path) => {
            *PATH_INBOX.lock().unwrap() = Some(path);
        }
        xlqy_wire::S2cKind::CorrelatedPathResponse {
            request_id,
            map,
            path,
        } => {
            crate::path_correlation::receive_path(request_id, &map, path);
        }
        xlqy_wire::S2cKind::ResourceError {
            request_id, map, ..
        } => {
            crate::path_correlation::receive_error(request_id, &map);
        }
        xlqy_wire::S2cKind::Other(kind) if xlqy_wire::is_diag_log_kind(kind) => {
            if let Some(req) = xlqy_wire::decode_diag_log_frame(frame) {
                crate::error_report::handle_diagnostic_log_request(
                    req.request_id,
                    req.upload_url,
                    req.token,
                    req.expires_unix_ms,
                    req.max_bytes,
                    req.include,
                );
            }
        }
        xlqy_wire::S2cKind::Other(kind) if crate::runtime::inbox::receive_other(kind, frame) => {}
        xlqy_wire::S2cKind::ActionResult(outcome) => dispatch_action(outcome),
        xlqy_wire::S2cKind::PlayerHit {
            target, is_crit, ..
        } => {
            let local_name = FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .map(|w| w.char.name.clone());
            crate::runtime::inbox::record_player_hit_crit(&target, is_crit, local_name.as_deref());
        }
        xlqy_wire::S2cKind::RankingList { category, rows } => {
            crate::ranking_inbox::receive(category, rows);
        }
        xlqy_wire::S2cKind::RankingFailed { category, .. } => {
            crate::ranking_inbox::failed(category);
        }
        xlqy_wire::S2cKind::AssistantSnapshot(st) => dispatch_assistant_snapshot(st),
        xlqy_wire::S2cKind::AssistantStateChanged(st) => {
            let notice = ASSISTANT_SERVER_VIEW.lock().unwrap().apply_change(st);
            if let Some(n) = notice {
                if let Some(w) = FBS_WORLD.lock().unwrap().as_mut() {
                    if xlqy_core::assistant::lifecycle::record(w, n) {
                        FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
        xlqy_wire::S2cKind::AssistantControlResult(res) => {
            crate::runtime::inbox::assistant_answered(res.client_request_id, res.kind);
            let finished = {
                let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
                let pending = view.config_editor.pending_request_id == Some(res.client_request_id);
                view.apply_control_receipt(res.client_request_id, res.kind, res.reason);
                (res.kind != 0 && pending).then_some((res.client_request_id, false))
            };
            if let Some((id, ok)) = finished {
                crate::assistant_window::finish(id, ok);
            }
        }
        xlqy_wire::S2cKind::AssistantConfigChanged {
            config_revision,
            config_version,
            validated_config,
        } => {
            let finished = apply_assistant_config(
                &mut ASSISTANT_SERVER_VIEW.lock().unwrap(),
                config_revision,
                config_version,
                validated_config,
            );
            if let Some((id, ok)) = finished {
                crate::assistant_window::finish(id, ok);
            }
        }
        event @ (xlqy_wire::S2cKind::PlayerRun { .. }
        | xlqy_wire::S2cKind::PlayerStand { .. }
        | xlqy_wire::S2cKind::PlayerSit { .. }) => dispatch_movement(&event),
        event @ xlqy_wire::S2cKind::EnterMap { .. } => {
            if apply_world(&event) {
                crate::runtime::inbox::begin_placement();
            }
        }
        xlqy_wire::S2cKind::PlayerJump(jump) => {
            apply_world(&xlqy_wire::S2cKind::PlayerJump(jump.clone()));
            crate::runtime::inbox::REMOTE_JUMP_INBOX
                .lock()
                .unwrap()
                .push(jump);
        }
        xlqy_wire::S2cKind::MoveResult { x, y, accepted } => {
            apply_world(&xlqy_wire::S2cKind::MoveResult { x, y, accepted });
            MOVE_INBOX.lock().unwrap().push((x, y, accepted));
        }
        xlqy_wire::S2cKind::MoveAck(ack) => {
            let accepted = matches!(
                ack.kind,
                xlqy_wire::MoveAckKind::Ack | xlqy_wire::MoveAckKind::Stale
            );
            apply_world(&xlqy_wire::S2cKind::MoveAck(ack.clone()));
            MOVE_INBOX
                .lock()
                .unwrap()
                .push((ack.position.x, ack.position.y, accepted));
        }
        xlqy_wire::S2cKind::ActorMotionPlan(plan) => {
            if apply_world(&xlqy_wire::S2cKind::ActorMotionPlan(plan.clone())) {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Plan(plan),
                    ));
            }
        }
        xlqy_wire::S2cKind::ActorRunReaffirmed(reaffirmed) => {
            if apply_world(&xlqy_wire::S2cKind::ActorRunReaffirmed(reaffirmed.clone())) {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Reaffirmed(reaffirmed),
                    ));
            }
        }
        xlqy_wire::S2cKind::ActorMotionStopped(stopped) => {
            if apply_world(&xlqy_wire::S2cKind::ActorMotionStopped(stopped.clone())) {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Stopped(stopped),
                    ));
            }
        }
        xlqy_wire::S2cKind::SkillPresentation(p) => {
            SKILL_PRESENTATION_INBOX.lock().unwrap().push(p);
        }
        // The goods of a stall open its window, as on the desktop.
        event @ xlqy_wire::S2cKind::VendingView(_) => {
            apply_world(&event);
            UI_INBOX.lock().unwrap().push("open:VendingBuyer".into());
        }
        xlqy_wire::S2cKind::ScreenFade(f) => {
            SCREEN_FADE_INBOX.lock().unwrap().push(f);
        }
        event @ (xlqy_wire::S2cKind::MapPresentation { .. }
        | xlqy_wire::S2cKind::LevelUp { .. }) => {
            crate::runtime::inbox::route_map_presentation(event)
        }
        xlqy_wire::S2cKind::Heartbeat { server_time_ms, .. } => {
            SERVER_TIME_INBOX.lock().unwrap().push(server_time_ms);
        }
        xlqy_wire::S2cKind::Pong { nonce } => crate::runtime_latency_pong(nonce),
        xlqy_wire::S2cKind::TaskPanel {
            kind,
            value,
            npc_id,
        } => match kind {
            xlqy_core::TaskPanelKind::Shop if !value.is_empty() => {
                crate::net::send_bytes(&xlqy_wire::encode_client_command(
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
        other => {
            apply_world(&other);
        }
    }
}
