//! Authoritative S2C FlatBuffers receive pipeline for the native Godot client.

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use glam::Vec2;
use xlqy_core::{MapCoord, WorldSnapshot};

use crate::{
    MovementTransportEvent, PendingActorAction, ASSISTANT_SERVER_VIEW, FBS_CATALOGUE, FBS_WORLD,
    FBS_WORLD_REVISION, LAST_ACTION_OUTCOME, LAST_ACTION_OUTCOME_SEQ, MAP_INBOX,
    MOVEMENT_TRANSPORT_INBOX, MOVE_INBOX, PATH_INBOX, PENDING_ANIM, SCREEN_FADE_INBOX,
    SERVER_TIME_INBOX, SESSION_INBOX, SKILL_PRESENTATION_INBOX, UI_INBOX,
};

pub fn catalogue(
    items: Vec<crate::ui::ItemDef>,
    skills: Vec<crate::ui::SkillDef>,
    visuals: HashMap<String, crate::ui::Sprite>,
    query: Vec<crate::ui::QueryRow>,
    recipes: Vec<crate::ui::CraftRecipeDef>,
) {
    crate::runtime::inbox::install_catalogue((items, skills, visuals, query, recipes));
}

fn snapshot(mut incoming: Box<crate::ui::WorldSnapshot>) {
    if let Some(cat) = FBS_CATALOGUE.lock().unwrap().as_ref() {
        xlqy_wire::session_link::hydrate_from_catalogue(&mut incoming, cat);
    }
    let placement_baseline =
        xlqy_wire::session_link::merge_baseline(&mut FBS_WORLD.lock().unwrap(), *incoming);
    FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
    if placement_baseline {
        crate::runtime::inbox::begin_placement();
    }
    crate::runtime_send_gate::set_in_world(true);
    SESSION_INBOX
        .lock()
        .unwrap()
        .push(xlqy_app::SessionEvent::EnteredGame);
}

fn apply_world(event: &xlqy_wire::S2cKind) -> bool {
    crate::runtime::inbox::record_npc_death(event);
    let mut ouyezi_step = None;
    let mut daily_step = None;
    let mut auto_select = None;
    let mut refresh = None;
    let mut refine_refresh = None;
    let mut inlay_refresh = None;
    let mut recycle_refresh = None;
    let changed = FBS_WORLD.lock().unwrap().as_mut().is_some_and(|world| {
        let changed = xlqy_wire::apply_s2c_to_world(world, event);
        ouyezi_step = xlqy_core::equipment_workshop::take_ouyezi_shortcut(world);
        // 每日日常 answers its 活动大使 page silently.
        daily_step = xlqy_core::daily_panel::take_ambassador_step(world);
        auto_select = xlqy_core::equipment_workshop::take_auto_select(world);
        refresh = world.equipment_upgrade.take_refresh();
        refine_refresh = world.equipment_refine.take_refresh();
        inlay_refresh = world.equipment_inlay.take_refresh();
        recycle_refresh = world.equipment_recycle.take_refresh();
        changed
    });
    if changed {
        FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
    }
    if let Some(step) = ouyezi_step {
        let (kind, choice_id) = match step.choice_id {
            Some(id) => (xlqy_app::DialogueResponseKind::Choose, id),
            None => (xlqy_app::DialogueResponseKind::Continue, String::new()),
        };
        crate::net::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::DialogueResponse {
                interaction_id: step.interaction_id,
                node_id: step.node_id,
                kind,
                choice_id,
                input_value: String::new(),
            },
        ));
    }
    if let Some(step) = daily_step {
        crate::net::send_bytes(&xlqy_wire::encode_client_command(&step.into()));
    }
    if let Some(action) = auto_select {
        if let Ok(command) = xlqy_app::ClientCommand::try_from(action) {
            crate::net::send_bytes(&xlqy_wire::encode_client_command(&command));
        }
    }
    if let Some(req) = refresh {
        crate::net::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentUpgrade(req),
        ));
    }
    if let Some(req) = refine_refresh {
        crate::net::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentRefine(req),
        ));
    }
    if let Some(req) = inlay_refresh {
        crate::net::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentInlay(req),
        ));
    }
    if let Some(req) = recycle_refresh {
        crate::net::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentRecycle(req),
        ));
    }
    changed
}

fn apply_without_screen_revision(event: &xlqy_wire::S2cKind) -> bool {
    let changed = FBS_WORLD
        .lock()
        .unwrap()
        .as_mut()
        .is_some_and(|world| xlqy_wire::apply_s2c_to_world(world, event));
    if changed {
        FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
    }
    changed
}

fn dispatch_session(event: &xlqy_wire::S2cKind) {
    if let Some(ev) = xlqy_wire::session_link::session_event(event) {
        SESSION_INBOX.lock().unwrap().push(ev);
    }
}

fn dispatch_movement(event: &xlqy_wire::S2cKind) {
    let projection = FBS_WORLD.lock().unwrap().as_ref().map(|world: &WorldSnapshot| {
        let local_id = format!("entity/player/{}", world.char.name);
        let animation = match event {
            xlqy_wire::S2cKind::PlayerSit { id } if id == &local_id => Some(PendingActorAction {
                action: "打坐".into(),
                direction: None,
            }),
            xlqy_wire::S2cKind::PlayerRun { id, .. }
            | xlqy_wire::S2cKind::PlayerStand { id, .. }
                if id == &local_id =>
            {
                Some(PendingActorAction {
                    action: String::new(),
                    direction: None,
                })
            }
            _ => None,
        };
        let movement = match event {
            xlqy_wire::S2cKind::PlayerRun {
                id, dest_x, dest_y, ..
            } if id == &local_id => Some(MovementTransportEvent::LocalRun {
                destination: Vec2::new(f32::from(*dest_x), f32::from(*dest_y)),
            }),
            xlqy_wire::S2cKind::PlayerRun {
                id,
                dest_x,
                dest_y,
                speed,
                ..
            } => crate::peer_manual_run_event(
                world,
                id,
                MapCoord {
                    x: i32::from(*dest_x),
                    y: i32::from(*dest_y),
                },
                *speed,
            )
            .map(MovementTransportEvent::PeerManual),
            xlqy_wire::S2cKind::PlayerStand { id, x, y, .. } => crate::peer_manual_stand_event(
                world,
                id,
                MapCoord {
                    x: i32::from(*x),
                    y: i32::from(*y),
                },
            )
            .map(MovementTransportEvent::PeerManual),
            _ => None,
        };
        (animation, movement)
    });
    if let Some((animation, movement)) = projection {
        if let Some(anim) = animation {
            *PENDING_ANIM.lock().unwrap() = Some(anim);
        }
        apply_without_screen_revision(event);
        if let Some(mov) = movement {
            MOVEMENT_TRANSPORT_INBOX.lock().unwrap().push(mov);
        }
    }
}

fn dispatch_action(outcome: xlqy_wire::ActionOutcome) {
    crate::runtime::inbox::record_combat_outcome(&outcome);
    let local_anim = {
        let world = FBS_WORLD.lock().unwrap();
        world.as_ref().and_then(|w| {
            let local_id = format!("entity/player/{}", w.char.name);
            if outcome.actor_id != local_id {
                return None;
            }
            let anim = if outcome.kind == 1 {
                crate::runtime::inbox::reconcile_swing(
                    &mut crate::runtime::inbox::LOCAL_SWING.lock().unwrap(),
                    &local_id,
                    &outcome,
                )
            } else if outcome.result == 1 && outcome.kind == 3 && !outcome.ability.is_empty() {
                Some(PendingActorAction {
                    action: outcome.ability.clone(),
                    direction: Some(outcome.direction),
                })
            } else {
                None
            };
            let delay = w
                .entities
                .iter()
                .find(|e| e.id == outcome.target_id)
                .map_or(0, |e| e.resource_delay_seconds);
            Some((anim, delay))
        })
    };

    if let Some((_, delay)) = local_anim.as_ref() {
        *LAST_ACTION_OUTCOME.lock().unwrap() = Some(outcome.clone());
        LAST_ACTION_OUTCOME_SEQ.fetch_add(1, Ordering::Relaxed);
        crate::enqueue_resource_or_item_prep(&outcome, u32::from(*delay));
    }

    crate::assistant_messages::sync_world();
    apply_world(&xlqy_wire::S2cKind::ActionResult(outcome));
    if let Some((Some(anim), _)) = local_anim {
        *PENDING_ANIM.lock().unwrap() = Some(anim);
    }
}

fn dispatch_assistant_snapshot(state: xlqy_wire::AssistantServerState) {
    let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
    let applied = view.apply_runtime(
        state.run_id,
        state.runtime_revision,
        state.config_revision,
        state.phase,
        state.run_checkbox_checked,
        state.reason,
        state.target_entity_id,
        state.current_skill_id,
    );
    if let Some(stats) = state.statistics {
        view.apply_statistics(state.run_id, stats);
    }
    if !applied {
        return;
    }
    view.observe_snapshot_start(state.run_id, state.started_at_server_ms);
    if let Some(cfg) = state.validated_config {
        let finished = apply_assistant_config(&mut view, state.config_revision, state.config_version, cfg);
        drop(view);
        if let Some((req_id, ok)) = finished {
            crate::assistant_window::finish(req_id, ok);
        }
    }
}

fn apply_assistant_config(
    view: &mut crate::assistant::AssistantServerStatus,
    revision: u64,
    version: u32,
    config: xlqy_wire::AssistantConfigState,
) -> Option<(u64, bool)> {
    if revision < view.config_revision || revision < view.config_editor.server_revision {
        return None;
    }
    view.config_revision = revision;
    let pending = view.config_editor.pending_request_id;
    view.config_editor.apply_server(version, revision, config);
    pending
        .filter(|_| !view.config_editor.saving)
        .map(|req| (req, !view.config_editor.dirty && !view.config_editor.conflict))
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
        xlqy_wire::S2cKind::ActionResult(ref outcome)
            if outcome.kind == xlqy_wire::session_link::ACTION_KIND_TRUST_MANAGE =>
        {
            dispatch_session(&event);
        }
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
        xlqy_wire::S2cKind::Other(kind) if crate::runtime::inbox::receive_other(kind, frame) => {}
        xlqy_wire::S2cKind::ActionResult(outcome) => dispatch_action(outcome),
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
            crate::runtime::inbox::REMOTE_JUMP_INBOX.lock().unwrap().push(jump);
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
        xlqy_wire::S2cKind::ScreenFade(f) => {
            SCREEN_FADE_INBOX.lock().unwrap().push(f);
        }
        event @ (xlqy_wire::S2cKind::MapPresentation { .. }
        | xlqy_wire::S2cKind::LevelUp { .. }) => crate::runtime::inbox::route_map_presentation(event),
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
