use super::super::control_timers;
use super::super::enum_maps::*;
use super::super::motion_kinds::*;
use super::super::s2c_kind::S2cKind;
use super::super::snapshot_entity::*;
use super::super::snapshot_social::*;
use super::super::snapshot_world::world_from_snapshot;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::world::*;
use xlqy_core::{PathResponse, SkillPresentation};

pub(super) fn decode(w: p::S2cWrapper<'_>, message_kind: u8) -> S2cKind {
    match w.msg_type() {
        p::AnyS2c::S2cEnterMap => match w.msg_as_s2c_enter_map() {
            Some(enter) => {
                if enter.direction().is_some_and(|value| value > 7) {
                    return S2cKind::Invalid("invalid placement direction".into());
                }
                let mut entities: Vec<Entity> = enter
                    .npcs()
                    .map(|npcs| npcs.iter().map(entity_from_npc_view).collect())
                    .unwrap_or_default();
                entities.extend(
                    enter
                        .items()
                        .map(|items| items.iter().map(floor_item_entity).collect::<Vec<_>>())
                        .unwrap_or_default(),
                );
                S2cKind::EnterMap {
                    map_id: s(enter.map_id()),
                    x: enter.x(),
                    y: enter.y(),
                    direction: enter.direction(),
                    entities,
                    portals: crate::lobby_link::enter_map_portals(&enter),
                    pk_mode: enter.pk_mode(),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cWorldSnapshot => match w.msg_as_s2c_world_snapshot() {
            Some(snap)
                if snap
                    .char()
                    .and_then(|value| value.direction())
                    .is_some_and(|value| value > 7) =>
            {
                S2cKind::Invalid("invalid placement direction".into())
            }
            Some(snap) => S2cKind::World(Box::new(world_from_snapshot(snap))),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cHeartbeat | p::AnyS2c::S2cPong => crate::latency::decode(&w),
        p::AnyS2c::S2cMapPresentation | p::AnyS2c::S2cLevelUp => crate::map_presentation::decode(&w),
        p::AnyS2c::S2cMapResource => match w.msg_as_s2c_map_resource() {
            Some(resource) => {
                S2cKind::MapResource(Box::new(crate::map_resource::map_resource(resource)))
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPathResponse => match w.msg_as_s2c_path_response() {
            Some(response) => {
                let request_id = response.request_id();
                let map = response.map().unwrap_or("");
                if request_id == 0 && map.is_empty() {
                    S2cKind::PathResponse(crate::map_resource::path_response(response))
                } else if request_id != 0 && !map.is_empty() && map.len() <= 128 {
                    S2cKind::CorrelatedPathResponse {
                        request_id,
                        map: map.to_owned(),
                        path: crate::map_resource::path_response(response),
                    }
                } else {
                    S2cKind::Invalid("invalid path response correlation".into())
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cStateUpdate => match w.msg_as_s2c_state_update() {
            Some(state) => S2cKind::StateUpdate {
                life: state.life(),
                life_max: state.life_max(),
                mana: state.mana(),
                mana_max: state.mana_max(),
                thew: state.thew(),
                thew_max: state.thew_max(),
                dander: state.dander(),
                dander_max: state.dander_max(),
                level: state.level(),
                exp: state.exp(),
                speed: state.speed(),
                mounted: state.mounted(),
                dead: state.dead(),
                item_locked: state.item_locked(),
                asc_class: ascension_class(state.asc_class()),
                asc_path: state.asc_path(),
                profession: profession_label(state.profession()),
                on_sale: state.on_sale(),
                sale_ad: s(state.sale_ad()),
                status_effects: state
                    .status_effects()
                    .map(|effects| {
                        effects
                            .iter()
                            .map(|effect| StatusEffect {
                                kind: StatusEffectKind::from_wire(effect.kind()),
                                effect_id: s(effect.effect_id()),
                                level: effect.level(),
                                remaining_seconds: effect.remaining_seconds(),
                                hint: effect
                                    .hint()
                                    .map(|lines| lines.iter().map(str::to_string).collect())
                                    .unwrap_or_default(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                control: control_timers::control_timers(&state),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcVisibility => match w.msg_as_s2c_npc_visibility() {
            // The refresh replaces the whole nearby list, so it must carry the
            // floor items too: without them every refresh (each time the
            // player walks far enough) wiped all drops off the ground.
            Some(visibility) => S2cKind::NpcVisibility(
                visibility
                    .npcs()
                    .into_iter()
                    .flatten()
                    .map(entity_from_npc_view)
                    .chain(
                        visibility
                            .items()
                            .into_iter()
                            .flatten()
                            .map(floor_item_entity),
                    )
                    .collect(),
            ),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcSpawned => match w.msg_as_s2c_npc_spawned() {
            Some(spawned) => match spawned.npc() {
                // Spawn and change share the same typed upsert path after the
                // server's per-session visibility filter has admitted them.
                Some(npc) => S2cKind::NpcChanged(entity_from_npc_view(npc)),
                None => S2cKind::Other(message_kind),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcChanged => match w.msg_as_s2c_npc_changed() {
            Some(changed) => match changed.npc() {
                Some(npc) => S2cKind::NpcChanged(entity_from_npc_view(npc)),
                None => S2cKind::Other(message_kind),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcDespawned => match w.msg_as_s2c_npc_despawned() {
            Some(despawned) => S2cKind::NpcDespawned(s(despawned.id())),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcUpdate => match w.msg_as_s2c_npc_update() {
            Some(update) => S2cKind::NpcUpdate {
                id: s(update.id()),
                hp: update.hp(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcDied => match w.msg_as_s2c_npc_died() {
            Some(died) if died.life_before_death() < 0 => {
                S2cKind::Invalid("negative npc life before death".into())
            }
            Some(died) => S2cKind::NpcDied {
                id: s(died.id()),
                life_before_death: died.life_before_death(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPlayerRun => match w.msg_as_s2c_player_run() {
            Some(run) => S2cKind::PlayerRun {
                id: s(run.id()),
                x: run.x(),
                y: run.y(),
                dest_x: run.dest_x(),
                dest_y: run.dest_y(),
                speed: run.speed(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPlayerStand => match w.msg_as_s2c_player_stand() {
            Some(stand) => S2cKind::PlayerStand {
                id: s(stand.id()),
                x: stand.x(),
                y: stand.y(),
                direction: stand.direction(),
                appearance_action: stand.appearance_action(),
                contact_name: s(stand.contact_name()),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPlayerJump => crate::jump::decode(&w, message_kind),
        p::AnyS2c::S2cPlayerSit => match w.msg_as_s2c_player_sit() {
            Some(sit) => S2cKind::PlayerSit { id: s(sit.id()) },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cMoveAck => match w.msg_as_s2c_move_ack() {
            Some(ack) => S2cKind::MoveAck(MoveAck {
                acked_client_move_seq: ack.acked_client_move_seq(),
                server_move_seq: ack.server_move_seq(),
                server_time_ms: ack.server_time_ms(),
                map_id: s(ack.map_id()),
                kind: move_ack_kind(ack.kind()),
                reason: move_reject_reason(ack.reason()),
                position: move_point(ack.position()),
                direction: ack.direction(),
                speed: ack.speed(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cEntityMovement => match w.msg_as_s2c_entity_movement() {
            Some(movement) => S2cKind::EntityMovement(EntityMovement {
                entity_id: s(movement.entity_id()),
                map_id: s(movement.map_id()),
                server_move_seq: movement.server_move_seq(),
                server_time_ms: movement.server_time_ms(),
                kind: entity_move_kind(movement.kind()),
                from: move_point(movement.from()),
                to: move_point(movement.to()),
                speed: movement.speed(),
                direction: movement.direction(),
                mounted: movement.mounted(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cActorMotionPlan => match w.msg_as_s2c_actor_motion_plan() {
            Some(message) => match message.plan() {
                Some(plan) => S2cKind::ActorMotionPlan(xlqy_core::ActorMotionPlan {
                    movement_id: plan.movement_id(),
                    actor_id: s(plan.actor_id()),
                    map_id: s(plan.map_id()),
                    server_started_at_ms: plan.server_started_at_ms(),
                    from_x: plan.from().map_or(0, |point| point.x()),
                    from_y: plan.from().map_or(0, |point| point.y()),
                    waypoints: plan
                        .waypoints()
                        .map(|points| points.iter().map(|point| (point.x(), point.y())).collect())
                        .unwrap_or_default(),
                    speed: plan.speed(),
                    direction: plan.direction() % 8,
                    mounted: plan.mounted(),
                    source: motion_plan_source(plan.source()),
                    run_id: plan.run_id(),
                    assistant_runtime_revision: plan.assistant_runtime_revision(),
                    requested_destination: plan
                        .requested_destination()
                        .map(|point| (point.x(), point.y())),
                }),
                None => S2cKind::Other(message_kind),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cActorRunReaffirmed => match w.msg_as_s2c_actor_run_reaffirmed() {
            Some(event) => S2cKind::ActorRunReaffirmed(xlqy_core::ActorRunReaffirmed {
                movement_id: event.movement_id(),
                reaffirm_seq: event.reaffirm_seq(),
                actor_id: s(event.actor_id()),
                map_id: s(event.map_id()),
                server_time_ms: event.server_time_ms(),
                x: event.position().map_or(0, |point| point.x()),
                y: event.position().map_or(0, |point| point.y()),
                dest_x: event.destination().map_or(0, |point| point.x()),
                dest_y: event.destination().map_or(0, |point| point.y()),
                speed: event.speed(),
                run_id: event.run_id(),
                assistant_runtime_revision: event.assistant_runtime_revision(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cActorMotionStopped => match w.msg_as_s2c_actor_motion_stopped() {
            Some(stopped) => S2cKind::ActorMotionStopped(xlqy_core::ActorMotionStopped {
                movement_id: stopped.movement_id(),
                actor_id: s(stopped.actor_id()),
                map_id: s(stopped.map_id()),
                server_time_ms: stopped.server_time_ms(),
                x: stopped.position().map_or(0, |point| point.x()),
                y: stopped.position().map_or(0, |point| point.y()),
                direction: stopped.direction() % 8,
                reason: motion_stop_reason(stopped.reason()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cActionResult => match w.msg_as_s2c_action_result() {
            Some(result) => S2cKind::ActionResult(ActionOutcome {
                kind: result.kind().0,
                result: result.result().0,
                actor_id: s(result.actor_id()),
                target_id: s(result.target_id()),
                ability: s(result.ability()),
                item_name: s(result.item_name()),
                quantity: result.quantity(),
                skill_id: s(result.skill_id()),
                client_action_id: result.client_action_id(),
                target_x: result.target_x(),
                target_y: result.target_y(),
                direction: result.direction(),
                target_life: result.target_life(),
                target_life_max: result.target_life_max(),
                critical: result.critical(),
                reason: s(result.reason()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPlayerHit => match w.msg_as_s2c_player_hit() {
            Some(hit) => S2cKind::PlayerHit {
                target: s(hit.target_name()),
                attacker: s(hit.attacker_name()),
                damage: hit.damage(),
                is_crit: hit.is_crit(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cSkillPresentation => match w.msg_as_s2c_skill_presentation() {
            Some(event) => S2cKind::SkillPresentation(SkillPresentation {
                kind: skill_presentation_kind(event.kind()),
                cast_id: s(event.cast_id()),
                geometry_seed: s(event.geometry_seed()),
                actor_id: s(event.actor_id()),
                target_id: s(event.target_id()),
                skill_id: s(event.skill_id()),
                level: event.level(),
                actor_x: event.actor_x(),
                actor_y: event.actor_y(),
                target_x: event.target_x(),
                target_y: event.target_y(),
                direction: event.direction(),
                geometry_phase: event.geometry_phase(),
                retire_x: event.retire_x(),
                retire_y: event.retire_y(),
                explode: event.explode(),
                map_id: s(event.map_id()),
                timer_carry: event.timer_carry(),
                duration_ms: event.duration_ms(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cMoveResult => match w.msg_as_s2c_move_result() {
            Some(result) => S2cKind::MoveResult {
                x: result.x(),
                y: result.y(),
                accepted: result.accepted(),
            },
            None => S2cKind::Other(message_kind),
        },
        _ => S2cKind::Other(message_kind),
    }
}
