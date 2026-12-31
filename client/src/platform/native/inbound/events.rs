use crate::{
    MovementTransportEvent, MOVEMENT_TRANSPORT_INBOX, MOVE_INBOX, SCREEN_FADE_INBOX,
    SKILL_PRESENTATION_INBOX, UI_INBOX,
};

use super::{action, assistant, movement, ranking, world};

pub(super) fn dispatch(event: xlqy_wire::S2cKind) {
    match event {
        xlqy_wire::S2cKind::ActionResult(outcome) => action::dispatch(outcome),
        xlqy_wire::S2cKind::RankingList { category, rows } => ranking::receive(category, rows),
        xlqy_wire::S2cKind::RankingFailed { category, reason } => ranking::failed(category, reason),
        xlqy_wire::S2cKind::AssistantSnapshot(state) => assistant::snapshot(state),
        xlqy_wire::S2cKind::AssistantStateChanged(state) => assistant::state_changed(state),
        xlqy_wire::S2cKind::AssistantControlResult(result) => assistant::control_result(result),
        xlqy_wire::S2cKind::AssistantConfigChanged {
            config_revision,
            config_version,
            validated_config,
        } => assistant::config_changed(config_revision, config_version, validated_config),
        event @ (xlqy_wire::S2cKind::PlayerRun { .. }
        | xlqy_wire::S2cKind::PlayerStand { .. }
        | xlqy_wire::S2cKind::PlayerSit { .. }) => movement::dispatch(&event),
        event @ xlqy_wire::S2cKind::EnterMap { .. } => {
            if world::apply(&event) {
                crate::runtime::inbox::begin_placement();
            }
        }
        xlqy_wire::S2cKind::PlayerJump(jump) => {
            world::apply(&xlqy_wire::S2cKind::PlayerJump(jump.clone()));
            crate::runtime::inbox::REMOTE_JUMP_INBOX.lock().unwrap().push(jump);
        }
        xlqy_wire::S2cKind::MoveResult { x, y, accepted } => {
            world::apply(&xlqy_wire::S2cKind::MoveResult { x, y, accepted });
            MOVE_INBOX.lock().unwrap().push((x, y, accepted));
        }
        xlqy_wire::S2cKind::MoveAck(ack) => {
            let accepted = matches!(
                ack.kind,
                xlqy_wire::MoveAckKind::Ack | xlqy_wire::MoveAckKind::Stale
            );
            world::apply(&xlqy_wire::S2cKind::MoveAck(ack.clone()));
            MOVE_INBOX
                .lock()
                .unwrap()
                .push((ack.position.x, ack.position.y, accepted));
        }
        xlqy_wire::S2cKind::ActorMotionPlan(plan) => {
            if world::apply(&xlqy_wire::S2cKind::ActorMotionPlan(plan.clone())) {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Plan(plan),
                    ));
            }
        }
        xlqy_wire::S2cKind::ActorRunReaffirmed(reaffirmed) => {
            if world::apply(&xlqy_wire::S2cKind::ActorRunReaffirmed(reaffirmed.clone())) {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Reaffirmed(reaffirmed),
                    ));
            }
        }
        xlqy_wire::S2cKind::ActorMotionStopped(stopped) => {
            if world::apply(&xlqy_wire::S2cKind::ActorMotionStopped(stopped.clone())) {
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
        | xlqy_wire::S2cKind::LevelUp { .. }) => crate::runtime::inbox::route_map_presentation(event),
        xlqy_wire::S2cKind::Heartbeat { server_time_ms, .. } => {
            crate::runtime::latency::heartbeat_received(
                server_time_ms,
                super::super::try_send_bytes,
            );
        }
        xlqy_wire::S2cKind::Pong { nonce } => crate::runtime::latency::receive_pong(nonce),
        xlqy_wire::S2cKind::TaskPanel {
            kind,
            value,
            npc_id,
        } => match kind {
            xlqy_core::TaskPanelKind::Shop if !value.is_empty() => {
                super::super::send_bytes(&xlqy_wire::encode_client_command(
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
        xlqy_wire::S2cKind::Invalid(error) => {
            eprintln!("native FlatBuffers receive rejected: {error}");
        }
        other => {
            world::apply(&other);
        }
    }
}
