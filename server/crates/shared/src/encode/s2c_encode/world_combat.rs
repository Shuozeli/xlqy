//! World, auth, movement, NPC, combat, and presentation S2C encoders.

use super::super::enum_maps::*;
use super::super::payload_helpers::*;
use crate::map_key::base_map_name as client_map_name;
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

pub(super) fn build_s2c<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    msg: &S2cMsg,
) -> (AnyS2c, WIPOffset<UnionWIPOffset>) {
    match msg {
        S2cMsg::LoginOk { chars } => {
            let char_offs = build_char_briefs(fbb, chars);
            let chars_vec = fbb.create_vector(&char_offs);
            let inner = S2cLoginOk::create(
                fbb,
                &S2cLoginOkArgs {
                    chars: Some(chars_vec),
                },
            );
            (AnyS2c::S2cLoginOk, inner.as_union_value())
        }
        S2cMsg::LoginFail { reason } => {
            let r = fbb.create_string(reason);
            let inner = S2cLoginFail::create(fbb, &S2cLoginFailArgs { reason: Some(r) });
            (AnyS2c::S2cLoginFail, inner.as_union_value())
        }
        S2cMsg::EnterMap {
            map_id,
            x,
            y,
            direction,
            npcs,
            items,
            pk_mode,
            portals,
        } => {
            let npc_offs = build_npc_views(fbb, npcs);
            let item_offs = build_floor_items(fbb, items);
            let npcs_vec = fbb.create_vector(&npc_offs);
            let items_vec = fbb.create_vector(&item_offs);
            let portal_offs = portals
                .iter()
                .map(|portal| {
                    let to = fbb.create_string(&portal.to);
                    assistant_gen::MapPortalView::create(
                        fbb,
                        &assistant_gen::MapPortalViewArgs {
                            x: portal.x,
                            y: portal.y,
                            to: Some(to),
                        },
                    )
                })
                .collect::<Vec<_>>();
            let portals_vec = fbb.create_vector(&portal_offs);
            let map_s = fbb.create_string(client_map_name(map_id));
            let inner = S2cEnterMap::create(
                fbb,
                &S2cEnterMapArgs {
                    map_id: Some(map_s),
                    x: *x,
                    y: *y,
                    direction: *direction,
                    npcs: Some(npcs_vec),
                    items: Some(items_vec),
                    pk_mode: *pk_mode,
                    portals: Some(portals_vec),
                },
            );
            (AnyS2c::S2cEnterMap, inner.as_union_value())
        }
        S2cMsg::MapPkMode { map_id, pk_mode } => {
            let map_id = fbb.create_string(client_map_name(map_id));
            let inner = S2cMapPkMode::create(
                fbb,
                &S2cMapPkModeArgs {
                    map_id: Some(map_id),
                    pk_mode: *pk_mode,
                },
            );
            (AnyS2c::S2cMapPkMode, inner.as_union_value())
        }
        S2cMsg::StateUpdate {
            life,
            life_max,
            mana,
            mana_max,
            thew,
            thew_max,
            dander,
            dander_max,
            level,
            exp,
            speed,
            mounted,
            mount_id,
            dead,
            item_locked,
            on_sale,
            sale_ad,
            asc_class,
            asc_path,
            profession,
            recover_life,
            recover_thew,
            recover_mana,
            recover_dander,
            status_effects,
            control,
        } => {
            let sale_ad = fbb.create_string(sale_ad);
            let status_effect_offsets = build_status_effects(fbb, status_effects);
            let status_effects = fbb.create_vector(&status_effect_offsets);
            let inner = S2cStateUpdate::create(
                fbb,
                &S2cStateUpdateArgs {
                    life: *life,
                    life_max: *life_max,
                    mana: *mana,
                    mana_max: *mana_max,
                    thew: *thew,
                    thew_max: *thew_max,
                    dander: *dander,
                    dander_max: *dander_max,
                    level: *level,
                    exp: *exp,
                    speed: *speed,
                    mounted: *mounted,
                    mount_id: *mount_id,
                    dead: *dead,
                    item_locked: *item_locked,
                    on_sale: *on_sale,
                    sale_ad: Some(sale_ad),
                    asc_class: ascension_class_to_gen(*asc_class),
                    asc_path: *asc_path as u8,
                    profession: *profession as u8,
                    recover_life: *recover_life,
                    recover_thew: *recover_thew,
                    recover_mana: *recover_mana,
                    recover_dander: *recover_dander,
                    // Retired slot (离线托管 is gone).
                    manage_time_seconds: 0,
                    status_effects: Some(status_effects),
                    speed_seconds: control.speed_seconds,
                    fixup_seconds: control.fixup_seconds,
                    faint_seconds: control.faint_seconds,
                    hide_seconds: control.hide_seconds,
                    find_hide_seconds: control.find_hide_seconds,
                    immunity_seconds: control.immunity_seconds,
                    speed_change: control.speed_change,
                },
            );
            (AnyS2c::S2cStateUpdate, inner.as_union_value())
        }
        S2cMsg::MoveResult { x, y, accepted } => {
            let inner = S2cMoveResult::create(
                fbb,
                &S2cMoveResultArgs {
                    x: *x,
                    y: *y,
                    accepted: *accepted,
                    kind: if *accepted {
                        MoveResultKind::Ack
                    } else {
                        MoveResultKind::Correction
                    },
                },
            );
            (AnyS2c::S2cMoveResult, inner.as_union_value())
        }
        S2cMsg::MoveAck { ack } => {
            let map_id = fbb.create_string(client_map_name(&ack.map_id));
            let position = build_move_point(fbb, ack.position);
            let inner = S2cMoveAck::create(
                fbb,
                &S2cMoveAckArgs {
                    acked_client_move_seq: ack.acked_client_move_seq,
                    server_move_seq: ack.server_move_seq,
                    server_time_ms: ack.server_time_ms,
                    map_id: Some(map_id),
                    kind: move_ack_kind_to_gen(ack.kind),
                    reason: move_reject_reason_to_gen(ack.reason),
                    position: Some(position),
                    direction: ack.direction,
                    speed: ack.speed,
                },
            );
            (AnyS2c::S2cMoveAck, inner.as_union_value())
        }
        S2cMsg::AttrUpdate {
            strength,
            celerity,
            body,
            soul,
            base_pts,
            phys_atk,
            magic_atk,
            phys_def,
            accuracy,
            dodge,
            life_max,
            mana_max,
            thew_max,
            magic_def,
            fight_pts,
            live_pts,
            numen,
            pk,
            fame,
            honor,
            rank,
            flower,
            married,
            partner,
            favor,
            master,
            prentice,
            attack_wu_xing,
            defend_wu_xing,
            fire_atk,
            lightning_atk,
            ice_atk,
            poison_atk,
            fire_def,
            lightning_def,
            ice_def,
            poison_def,
        } => {
            let flower = fbb.create_string(flower);
            let partner = fbb.create_string(partner);
            let master = fbb.create_string(master);
            let prentice = fbb.create_string(prentice);
            let inner = S2cAttrUpdate::create(
                fbb,
                &S2cAttrUpdateArgs {
                    strength: *strength,
                    celerity: *celerity,
                    body: *body,
                    soul: *soul,
                    base_pts: *base_pts,
                    phys_atk: *phys_atk,
                    magic_atk: *magic_atk,
                    phys_def: *phys_def,
                    accuracy: *accuracy,
                    dodge: *dodge,
                    life_max: *life_max,
                    mana_max: *mana_max,
                    thew_max: *thew_max,
                    magic_def: *magic_def,
                    fight_pts: *fight_pts,
                    live_pts: *live_pts,
                    numen: *numen,
                    pk: *pk,
                    fame: *fame,
                    honor: *honor,
                    rank: *rank,
                    flower: Some(flower),
                    married: *married,
                    partner: Some(partner),
                    favor: *favor,
                    master: Some(master),
                    prentice: Some(prentice),
                    attack_wu_xing: wu_xing_to_gen(attack_wu_xing),
                    defend_wu_xing: wu_xing_to_gen(defend_wu_xing),
                    fire_atk: *fire_atk,
                    lightning_atk: *lightning_atk,
                    ice_atk: *ice_atk,
                    poison_atk: *poison_atk,
                    fire_def: *fire_def,
                    lightning_def: *lightning_def,
                    ice_def: *ice_def,
                    poison_def: *poison_def,
                },
            );
            (AnyS2c::S2cAttrUpdate, inner.as_union_value())
        }
        S2cMsg::NpcUpdate { id, hp } => {
            let id = fbb.create_string(id);
            let inner = S2cNpcUpdate::create(
                fbb,
                &S2cNpcUpdateArgs {
                    id: Some(id),
                    hp: *hp,
                },
            );
            (AnyS2c::S2cNpcUpdate, inner.as_union_value())
        }
        S2cMsg::NpcDied {
            id,
            name,
            drops,
            life_before_death,
        } => {
            let mut drop_offs = Vec::with_capacity(drops.len());
            for d in drops {
                drop_offs.push(fbb.create_string(d));
            }
            let drops_vec = fbb.create_vector(&drop_offs);
            let id = fbb.create_string(id);
            let name = fbb.create_string(name);
            let inner = S2cNpcDied::create(
                fbb,
                &S2cNpcDiedArgs {
                    id: Some(id),
                    name: Some(name),
                    drops: Some(drops_vec),
                    life_before_death: *life_before_death,
                },
            );
            (AnyS2c::S2cNpcDied, inner.as_union_value())
        }
        S2cMsg::NpcSpawned { npc } => {
            let npc = build_npc_views(fbb, std::slice::from_ref(npc))
                .pop()
                .expect("single NPC view");
            let inner = S2cNpcSpawned::create(fbb, &S2cNpcSpawnedArgs { npc: Some(npc) });
            (AnyS2c::S2cNpcSpawned, inner.as_union_value())
        }
        S2cMsg::NpcVisibility {
            map_id,
            origin_x,
            origin_y,
            npcs,
            items,
        } => {
            let npc_offs = build_npc_views(fbb, npcs);
            let npcs_vec = fbb.create_vector(&npc_offs);
            let item_offs = build_floor_items(fbb, items);
            let items_vec = fbb.create_vector(&item_offs);
            let map_id = fbb.create_string(client_map_name(map_id));
            let inner = S2cNpcVisibility::create(
                fbb,
                &S2cNpcVisibilityArgs {
                    map_id: Some(map_id),
                    origin_x: *origin_x,
                    origin_y: *origin_y,
                    npcs: Some(npcs_vec),
                    items: Some(items_vec),
                },
            );
            (AnyS2c::S2cNpcVisibility, inner.as_union_value())
        }
        S2cMsg::NpcChanged { npc } => {
            let npc = build_npc_views(fbb, std::slice::from_ref(npc))
                .pop()
                .expect("single NPC view");
            let inner = S2cNpcChanged::create(fbb, &S2cNpcChangedArgs { npc: Some(npc) });
            (AnyS2c::S2cNpcChanged, inner.as_union_value())
        }
        S2cMsg::NpcDespawned { id } => {
            let id = fbb.create_string(id);
            let inner = S2cNpcDespawned::create(fbb, &S2cNpcDespawnedArgs { id: Some(id) });
            (AnyS2c::S2cNpcDespawned, inner.as_union_value())
        }
        S2cMsg::PlayerRun {
            id,
            x,
            y,
            dest_x,
            dest_y,
            speed,
        } => {
            let id = fbb.create_string(id);
            let inner = S2cPlayerRun::create(
                fbb,
                &S2cPlayerRunArgs {
                    id: Some(id),
                    x: *x,
                    y: *y,
                    dest_x: *dest_x,
                    dest_y: *dest_y,
                    speed: *speed,
                },
            );
            (AnyS2c::S2cPlayerRun, inner.as_union_value())
        }
        S2cMsg::PlayerJump {
            entity_id,
            from_x,
            from_y,
            to_x,
            to_y,
        } => crate::jump::encode_s2c(fbb, entity_id, (*from_x, *from_y), (*to_x, *to_y)),
        S2cMsg::StageCleared {
            activity,
            stage,
            stages,
            finished,
            title,
        } => crate::stage_clear::encode_s2c(fbb, *activity, *stage, *stages, *finished, title),
        S2cMsg::PlayerStand {
            id,
            x,
            y,
            direction,
            appearance_action,
            contact_name,
        } => {
            let id = fbb.create_string(id);
            let contact_name = fbb.create_string(contact_name);
            let inner = S2cPlayerStand::create(
                fbb,
                &S2cPlayerStandArgs {
                    id: Some(id),
                    x: *x,
                    y: *y,
                    direction: *direction,
                    appearance_action: *appearance_action,
                    contact_name: Some(contact_name),
                },
            );
            (AnyS2c::S2cPlayerStand, inner.as_union_value())
        }
        S2cMsg::EntityMovement { movement } => {
            let entity_id = fbb.create_string(&movement.entity_id);
            let map_id = fbb.create_string(client_map_name(&movement.map_id));
            let from = build_move_point(fbb, movement.from);
            let to = build_move_point(fbb, movement.to);
            let inner = S2cEntityMovement::create(
                fbb,
                &S2cEntityMovementArgs {
                    entity_id: Some(entity_id),
                    map_id: Some(map_id),
                    server_move_seq: movement.server_move_seq,
                    server_time_ms: movement.server_time_ms,
                    kind: entity_move_kind_to_gen(movement.kind),
                    from: Some(from),
                    to: Some(to),
                    speed: movement.speed,
                    direction: movement.direction,
                    mounted: movement.mounted,
                },
            );
            (AnyS2c::S2cEntityMovement, inner.as_union_value())
        }
        S2cMsg::ActorMotionPlan { plan } => {
            let actor_id = fbb.create_string(&plan.actor_id);
            let map_id = fbb.create_string(client_map_name(&plan.map_id));
            let from = build_move_point(fbb, plan.from);
            let mut waypoint_offsets = Vec::with_capacity(plan.waypoints.len());
            for point in &plan.waypoints {
                waypoint_offsets.push(build_move_point(fbb, *point));
            }
            let waypoints = fbb.create_vector(&waypoint_offsets);
            let requested_destination = plan
                .requested_destination
                .map(|point| build_move_point(fbb, point));
            let plan = assistant_gen::ActorMotionPlan::create(
                fbb,
                &assistant_gen::ActorMotionPlanArgs {
                    movement_id: plan.movement_id,
                    actor_id: Some(actor_id),
                    map_id: Some(map_id),
                    server_started_at_ms: plan.server_started_at_ms,
                    from: Some(from),
                    waypoints: Some(waypoints),
                    speed: plan.speed,
                    direction: plan.direction,
                    mounted: plan.mounted,
                    source: motion_plan_source_to_gen(plan.source),
                    run_id: plan.run_id,
                    assistant_runtime_revision: plan.assistant_runtime_revision,
                    requested_destination,
                },
            );
            let inner = assistant_gen::S2cActorMotionPlan::create(
                fbb,
                &assistant_gen::S2cActorMotionPlanArgs { plan: Some(plan) },
            );
            (AnyS2c::S2cActorMotionPlan, inner.as_union_value())
        }
        S2cMsg::ActorRunReaffirmed { reaffirmed } => {
            let actor_id = fbb.create_string(&reaffirmed.actor_id);
            let map_id = fbb.create_string(client_map_name(&reaffirmed.map_id));
            let position = build_move_point(fbb, reaffirmed.position);
            let destination = build_move_point(fbb, reaffirmed.destination);
            let inner = assistant_gen::S2cActorRunReaffirmed::create(
                fbb,
                &assistant_gen::S2cActorRunReaffirmedArgs {
                    movement_id: reaffirmed.movement_id,
                    reaffirm_seq: reaffirmed.reaffirm_seq,
                    actor_id: Some(actor_id),
                    map_id: Some(map_id),
                    server_time_ms: reaffirmed.server_time_ms,
                    position: Some(position),
                    destination: Some(destination),
                    speed: reaffirmed.speed,
                    run_id: reaffirmed.run_id,
                    assistant_runtime_revision: reaffirmed.assistant_runtime_revision,
                },
            );
            (AnyS2c::S2cActorRunReaffirmed, inner.as_union_value())
        }
        S2cMsg::ActorMotionStopped {
            movement_id,
            actor_id,
            map_id,
            server_time_ms,
            position,
            direction,
            reason,
        } => {
            let actor_id = fbb.create_string(actor_id);
            let map_id = fbb.create_string(client_map_name(map_id));
            let position = build_move_point(fbb, *position);
            let inner = assistant_gen::S2cActorMotionStopped::create(
                fbb,
                &assistant_gen::S2cActorMotionStoppedArgs {
                    movement_id: *movement_id,
                    actor_id: Some(actor_id),
                    map_id: Some(map_id),
                    server_time_ms: *server_time_ms,
                    position: Some(position),
                    direction: *direction,
                    reason: motion_stop_reason_to_gen(*reason),
                },
            );
            (AnyS2c::S2cActorMotionStopped, inner.as_union_value())
        }
        S2cMsg::PlayerSit { id } => {
            let id = fbb.create_string(id);
            let inner = S2cPlayerSit::create(fbb, &S2cPlayerSitArgs { id: Some(id) });
            (AnyS2c::S2cPlayerSit, inner.as_union_value())
        }
        S2cMsg::ActionResult {
            kind,
            result,
            actor_id,
            target_id,
            ability,
            actor_x,
            actor_y,
            target_x,
            target_y,
            direction,
            damage,
            target_life,
            target_life_max,
            critical,
            item_name,
            quantity,
            map_id,
            reason,
            skill_id,
            client_action_id,
        } => {
            let actor_id = fbb.create_string(actor_id);
            let target_id = fbb.create_string(target_id);
            let ability = fbb.create_string(ability);
            let item_name = fbb.create_string(item_name);
            let map_id = fbb.create_string(client_map_name(map_id));
            let reason = fbb.create_string(reason);
            let skill_id = fbb.create_string(skill_id);
            let inner = S2cActionResult::create(
                fbb,
                &S2cActionResultArgs {
                    kind: GenActionKind(*kind as u8),
                    result: GenActionResult(*result as u8),
                    actor_id: Some(actor_id),
                    target_id: Some(target_id),
                    ability: Some(ability),
                    actor_x: *actor_x,
                    actor_y: *actor_y,
                    target_x: *target_x,
                    target_y: *target_y,
                    direction: *direction,
                    damage: *damage,
                    target_life: *target_life,
                    target_life_max: *target_life_max,
                    critical: *critical,
                    item_name: Some(item_name),
                    quantity: *quantity,
                    map_id: Some(map_id),
                    reason: Some(reason),
                    skill_id: Some(skill_id),
                    client_action_id: *client_action_id,
                },
            );
            (AnyS2c::S2cActionResult, inner.as_union_value())
        }
        S2cMsg::SkillPresentation {
            kind,
            cast_id,
            geometry_seed,
            actor_id,
            target_id,
            skill_id,
            level,
            actor_x,
            actor_y,
            target_x,
            target_y,
            direction,
            geometry_phase,
            retire_x,
            retire_y,
            explode,
            map_id,
            timer_carry,
            duration_ms,
        } => {
            let cast_id = fbb.create_string(cast_id);
            let geometry_seed = fbb.create_string(geometry_seed);
            let actor_id = fbb.create_string(actor_id);
            let target_id = fbb.create_string(target_id);
            let skill_id = fbb.create_string(skill_id);
            let map_id = fbb.create_string(client_map_name(map_id));
            let inner = S2cSkillPresentation::create(
                fbb,
                &S2cSkillPresentationArgs {
                    kind: GenSkillPresentationKind(*kind as u8),
                    cast_id: Some(cast_id),
                    geometry_seed: Some(geometry_seed),
                    actor_id: Some(actor_id),
                    target_id: Some(target_id),
                    skill_id: Some(skill_id),
                    level: *level,
                    actor_x: *actor_x,
                    actor_y: *actor_y,
                    target_x: *target_x,
                    target_y: *target_y,
                    direction: *direction,
                    geometry_phase: *geometry_phase,
                    retire_x: *retire_x,
                    retire_y: *retire_y,
                    explode: *explode,
                    map_id: Some(map_id),
                    timer_carry: *timer_carry,
                    duration_ms: *duration_ms,
                },
            );
            (AnyS2c::S2cSkillPresentation, inner.as_union_value())
        }
        S2cMsg::ScreenFade {
            interaction_id,
            fade_id,
            sequence,
            from_level,
            target_level,
            step_ms,
            first_step_immediate,
            requires_completion,
        } => {
            let interaction_id = fbb.create_string(interaction_id);
            let fade_id = fbb.create_string(fade_id);
            let sequence = fbb.create_string(sequence);
            let inner = S2cScreenFade::create(
                fbb,
                &S2cScreenFadeArgs {
                    interaction_id: Some(interaction_id),
                    fade_id: Some(fade_id),
                    sequence: Some(sequence),
                    from_level: *from_level,
                    target_level: *target_level,
                    step_ms: *step_ms,
                    first_step_immediate: *first_step_immediate,
                    requires_completion: *requires_completion,
                },
            );
            (AnyS2c::S2cScreenFade, inner.as_union_value())
        }
        S2cMsg::MapPresentation {
            event_id,
            map_id,
            kind,
            definition_id,
        } => {
            let event_id = fbb.create_string(event_id);
            let map_id = fbb.create_string(client_map_name(map_id));
            let definition_id = fbb.create_string(definition_id);
            let inner = S2cMapPresentation::create(
                fbb,
                &S2cMapPresentationArgs {
                    event_id: Some(event_id),
                    map_id: Some(map_id),
                    kind: GenMapPresentationKind(*kind as u8),
                    definition_id: Some(definition_id),
                },
            );
            (AnyS2c::S2cMapPresentation, inner.as_union_value())
        }
        S2cMsg::Kick { reason } => {
            let r = fbb.create_string(reason);
            let inner = S2cKick::create(fbb, &S2cKickArgs { reason: Some(r) });
            (AnyS2c::S2cKick, inner.as_union_value())
        }
        S2cMsg::PkUpdate {
            pk,
            honor,
            fame,
            feud_lock_remaining_ms,
            is_red,
        } => {
            let inner = S2cPkUpdate::create(
                fbb,
                &S2cPkUpdateArgs {
                    pk: *pk,
                    honor: *honor,
                    fame: *fame,
                    feud_lock_remaining_ms: *feud_lock_remaining_ms,
                    is_red: *is_red,
                },
            );
            (AnyS2c::S2cPkUpdate, inner.as_union_value())
        }
        S2cMsg::PlayerHit {
            target,
            attacker,
            damage,
            element,
            is_crit,
            is_miss,
        } => {
            let target = fbb.create_string(target);
            let attacker = fbb.create_string(attacker);
            let inner = S2cPlayerHit::create(
                fbb,
                &S2cPlayerHitArgs {
                    target_name: Some(target),
                    attacker_name: Some(attacker),
                    damage: *damage,
                    element: wu_xing_to_gen(element),
                    is_crit: *is_crit,
                    is_miss: *is_miss,
                },
            );
            (AnyS2c::S2cPlayerHit, inner.as_union_value())
        }
        S2cMsg::CreateCharResult {
            ok,
            reason,
            character,
        } => {
            let character = character
                .as_ref()
                .map(|character| build_char_brief(fbb, character));
            let reason = fbb.create_string(reason);
            let inner = S2cCreateCharResult::create(
                fbb,
                &S2cCreateCharResultArgs {
                    ok: *ok,
                    reason: Some(reason),
                    character,
                },
            );
            (AnyS2c::S2cCreateCharResult, inner.as_union_value())
        }
        S2cMsg::DeleteCharResult { ok, reason, name } => {
            let reason = fbb.create_string(reason);
            let name = fbb.create_string(name);
            let inner = S2cDeleteCharResult::create(
                fbb,
                &S2cDeleteCharResultArgs {
                    ok: *ok,
                    reason: Some(reason),
                    name: Some(name),
                },
            );
            (AnyS2c::S2cDeleteCharResult, inner.as_union_value())
        }
        S2cMsg::DiagnosticLogRequest {
            request_id,
            upload_url,
            token,
            expires_unix_ms,
            max_bytes,
            include,
        } => {
            let request_id = fbb.create_string(request_id);
            let upload_url = fbb.create_string(upload_url);
            let token = fbb.create_string(token);
            let include = fbb.create_string(include);
            let inner = S2cDiagnosticLogRequest::create(
                fbb,
                &S2cDiagnosticLogRequestArgs {
                    request_id: Some(request_id),
                    upload_url: Some(upload_url),
                    token: Some(token),
                    expires_unix_ms: *expires_unix_ms,
                    max_bytes: *max_bytes,
                    include: Some(include),
                },
            );
            (AnyS2c::S2cDiagnosticLogRequest, inner.as_union_value())
        }
        S2cMsg::SelectCharFail { reason } => {
            let reason = fbb.create_string(reason);
            let inner = S2cSelectCharFail::create(
                fbb,
                &S2cSelectCharFailArgs {
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cSelectCharFail, inner.as_union_value())
        }
        S2cMsg::PlayerRenamed {
            old_name,
            new_name,
            self_renamed,
        } => {
            let old_name = fbb.create_string(old_name);
            let new_name = fbb.create_string(new_name);
            let inner = S2cPlayerRenamed::create(
                fbb,
                &S2cPlayerRenamedArgs {
                    old_name: Some(old_name),
                    new_name: Some(new_name),
                    self_renamed: *self_renamed,
                },
            );
            (AnyS2c::S2cPlayerRenamed, inner.as_union_value())
        }
        S2cMsg::SkillList {
            skills,
            quick_skill_ids,
        } => {
            let skill_offsets = build_skill_entries(fbb, skills);
            let skills = fbb.create_vector(&skill_offsets);
            let quick_skill_offsets: Vec<_> = quick_skill_ids
                .iter()
                .map(|skill_id| fbb.create_string(skill_id))
                .collect();
            let quick_skill_ids = fbb.create_vector(&quick_skill_offsets);
            let inner = S2cSkillList::create(
                fbb,
                &S2cSkillListArgs {
                    skills: Some(skills),
                    quick_skill_ids: Some(quick_skill_ids),
                },
            );
            (AnyS2c::S2cSkillList, inner.as_union_value())
        }
        S2cMsg::LevelUp { level, base_pts } => {
            let inner = S2cLevelUp::create(
                fbb,
                &S2cLevelUpArgs {
                    level: *level,
                    base_pts: *base_pts,
                },
            );
            (AnyS2c::S2cLevelUp, inner.as_union_value())
        }
        S2cMsg::DuelResult { winner, loser } => {
            let winner = fbb.create_string(winner);
            let loser = fbb.create_string(loser);
            let inner = S2cDuelResult::create(
                fbb,
                &S2cDuelResultArgs {
                    winner: Some(winner),
                    loser: Some(loser),
                },
            );
            (AnyS2c::S2cDuelResult, inner.as_union_value())
        }
        _ => unreachable!("dispatched by s2c_encode::build_s2c_into"),
    }
}
