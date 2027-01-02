use super::{
    direction_from_delta, hydrate_entity_visuals, hydrate_floor_item_visuals,
    hydrate_player_overlay_metadata, merge_world_snapshot,
    preserve_transport_only_entity_state, update_entity, upsert_entity,
};
use super::super::entity_visuals::hydrate_entity_visual;
use super::super::motion_kinds::{EntityMoveKind, MoveAckKind};
use super::super::s2c_kind::S2cKind;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::world::*;

pub(super) fn try_apply(world: &mut WorldSnapshot, event: &S2cKind) -> Option<bool> {
    if !matches!(
        event,
        S2cKind::World(..)
        | S2cKind::EnterMap { .. }
        | S2cKind::StateUpdate { .. }
        | S2cKind::AttrUpdate { .. }
        | S2cKind::NpcVisibility(..)
        | S2cKind::NpcChanged(..)
        | S2cKind::NpcDespawned(..)
        | S2cKind::NpcUpdate { .. }
        | S2cKind::NpcDied { .. }
        | S2cKind::PlayerRun { .. }
        | S2cKind::PlayerStand { .. }
        | S2cKind::PlayerJump(..)
        | S2cKind::PlayerSit { .. }
        | S2cKind::MoveResult { .. }
        | S2cKind::MoveAck(..)
        | S2cKind::EntityMovement(..)
        | S2cKind::ActorMotionPlan(..)
        | S2cKind::ActorRunReaffirmed(..)
        | S2cKind::ActorMotionStopped(..)
        | S2cKind::ActionResult(..)
    ) {
        return None;
    }
    Some(apply(world, event))
}

fn apply(world: &mut WorldSnapshot, event: &S2cKind) -> bool {
    match event {
        S2cKind::World(snapshot) => {
            merge_world_snapshot(world, snapshot.as_ref().clone());
            true
        }
        S2cKind::EnterMap {
            map_id,
            x,
            y,
            direction,
            entities,
            portals,
            pk_mode,
        } => {
            world.char.map.clone_from(map_id);
            world.map_pk_mode = *pk_mode;
            world.motion_versions.clear();
            world.char.x = i64::from(*x);
            world.char.y = i64::from(*y);
            world.char.direction = *direction;
            world.entities.clone_from(entities);
            hydrate_entity_visuals(&mut world.entities, &world.entity_visuals);
            hydrate_floor_item_visuals(&mut world.entities, &world.item_defs);
            // EnterMap is the authoritative boundary for map-local state.  It
            // intentionally preserves character, inventory, skill, and task
            // domains while invalidating overlays owned by the old map.
            world.portals.clone_from(portals);
            world.nearby.clear();
            world.combat = None;
            world.convo = None;
            true
        }
        S2cKind::StateUpdate {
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
            dead,
            item_locked,
            asc_class,
            asc_path,
            profession,
            on_sale,
            sale_ad,
            status_effects,
            control,
        } => {
            world.char.life = [i64::from(*life), i64::from(*life_max)];
            world.char.mana = [i64::from(*mana), i64::from(*mana_max)];
            world.char.thew = [i64::from(*thew), i64::from(*thew_max)];
            world.char.dander = [i64::from(*dander), i64::from(*dander_max)];
            world.char.level = i64::from(*level);
            world.char.exp = *exp;
            world.char.speed = i64::from(*speed);
            world.char.mount = *mounted;
            world.char.dead = *dead;
            world.item_locked = *item_locked;
            world.char.asc_class = *asc_class;
            world.char.asc_path = *asc_path;
            world.char.prof.clone_from(profession);
            world.on_sale = *on_sale;
            world.sale_ad.clone_from(sale_ad);
            // A complete server projection, not a delta: an empty vector
            // clears effects which expired since the previous update.
            world.status_effects.clone_from(status_effects);
            world.control = *control;
            true
        }
        S2cKind::AttrUpdate {
            strength,
            celerity,
            body,
            soul,
            base_pts,
            phys_atk,
            magic_atk,
            phys_def,
            magic_def,
            accuracy,
            dodge,
            life_max,
            mana_max,
            thew_max,
            fight_pts,
            live_pts,
            numen,
            fame,
            honor,
            rank,
            married,
            rota,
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
            world.char.str_ = i64::from(*strength);
            world.char.cel = i64::from(*celerity);
            world.char.body = i64::from(*body);
            world.char.soul = i64::from(*soul);
            world.char.base_pts = i64::from(*base_pts);
            world.char.phys = [i64::from(*phys_atk), i64::from(*phys_def)];
            world.char.magic = [i64::from(*magic_atk), i64::from(*magic_def)];
            world.char.accuracy = i64::from(*accuracy);
            world.char.dodge = i64::from(*dodge);
            world.char.life[1] = i64::from(*life_max);
            world.char.mana[1] = i64::from(*mana_max);
            world.char.thew[1] = i64::from(*thew_max);
            world.char.fight_pts = i64::from(*fight_pts);
            world.char.live_pts = i64::from(*live_pts);
            world.char.numen = i64::from(*numen);
            world.char.fame = i64::from(*fame);
            world.char.honor = i64::from(*honor);
            world.char.rank = i64::from(*rank);
            world.char.married = *married;
            world.char.rota = rota.clone();
            world.char.partner = partner.clone();
            world.char.favor = i64::from(*favor);
            world.char.master = master.clone();
            world.char.prentice = prentice.clone();
            world.char.attack_wu_xing = *attack_wu_xing;
            world.char.defend_wu_xing = *defend_wu_xing;
            world.char.fire = [i64::from(*fire_atk), i64::from(*fire_def)];
            world.char.thunder = [i64::from(*lightning_atk), i64::from(*lightning_def)];
            world.char.ice = [i64::from(*ice_atk), i64::from(*ice_def)];
            world.char.poison = [i64::from(*poison_atk), i64::from(*poison_def)];
            true
        }
        S2cKind::NpcVisibility(entities) => {
            let mut entities = entities.clone();
            for entity in &mut entities {
                if let Some(existing) = world
                    .entities
                    .iter()
                    .find(|existing| existing.id == entity.id)
                {
                    preserve_transport_only_entity_state(existing, entity);
                }
            }
            world.entities = entities;
            crate::motion_application::retain_known(world);
            hydrate_entity_visuals(&mut world.entities, &world.entity_visuals);
            hydrate_floor_item_visuals(&mut world.entities, &world.item_defs);
            true
        }
        S2cKind::NpcChanged(entity) => {
            let mut entity = entity.clone();
            let previous_kind = world
                .entities
                .iter()
                .find(|existing| existing.id == entity.id)
                .map(|existing| existing.kind.clone());
            hydrate_entity_visual(&mut entity, &world.entity_visuals, previous_kind.as_deref());
            upsert_entity(world, entity);
            true
        }
        S2cKind::NpcDespawned(id) => {
            let old_len = world.entities.len();
            world.entities.retain(|entity| entity.id != *id);
            if world
                .combat
                .as_ref()
                .is_some_and(|combat| combat.target_id == *id)
            {
                world.combat = None;
            }
            crate::motion_application::retain_known(world);
            world.entities.len() != old_len
        }
        S2cKind::NpcUpdate { id, hp } => {
            update_entity(world, id, |entity| {
                entity.hp = i64::from(*hp);
            });
            if *hp <= 0
                && world
                    .combat
                    .as_ref()
                    .is_some_and(|combat| combat.target_id == *id)
            {
                world.combat = None;
            }
            true
        }
        S2cKind::NpcDied { id, .. } => {
            update_entity(world, id, |entity| {
                entity.hp = 0;
                entity.state = 8;
            });
            if world
                .combat
                .as_ref()
                .is_some_and(|combat| combat.target_id == *id)
            {
                world.combat = None;
            }
            true
        }
        S2cKind::PlayerRun { id, .. } => {
            update_entity(world, id, |entity| {
                // The source remote client runs a local path from its current
                // Mpc position. A Run packet is not an authoritative teleport
                // or a straight-line position update; presentation resolves
                // the typed path independently and fails closed if it cannot.
                // Facing also comes from the first waypoint, not a diagonal
                // toward the raw destination across unknown obstacles.
                entity.appearance_action = 0;
            });
            true
        }
        S2cKind::PlayerStand {
            id,
            x,
            y,
            direction,
            appearance_action,
            contact_name: _,
        } => {
            update_entity(world, id, |entity| {
                entity.x = i64::from(*x);
                entity.y = i64::from(*y);
                entity.direction = i64::from(*direction);
                // The source Mpc keeps its mount across DoStand and picks
                // the mounted standing action from that retained appearance.
                entity.state = if matches!(entity.state, 4 | 5) { 4 } else { 1 };
                entity.appearance_action = *appearance_action;
            });
            true
        }
        S2cKind::PlayerJump(jump) => crate::jump::apply(world, jump),
        S2cKind::PlayerSit { id } => {
            update_entity(world, id, |entity| {
                entity.state = 3;
                entity.appearance_action = 0;
            });
            true
        }
        S2cKind::MoveResult { x, y, accepted } => {
            if *accepted {
                false
            } else {
                world.char.x = i64::from(*x);
                world.char.y = i64::from(*y);
                true
            }
        }
        event if event.is_stale_placement(&world.char.map) => false,
        S2cKind::MoveAck(ack) => match ack.kind {
            MoveAckKind::Ack | MoveAckKind::Stale => false,
            MoveAckKind::Correction | MoveAckKind::Resync | MoveAckKind::Rejected => {
                world.char.x = i64::from(ack.position.x);
                world.char.y = i64::from(ack.position.y);
                true
            }
        },
        S2cKind::EntityMovement(movement) => {
            update_entity(world, &movement.entity_id, |entity| {
                entity.x = i64::from(movement.to.x);
                entity.y = i64::from(movement.to.y);
                entity.direction = i64::from(movement.direction);
                entity.state = match movement.kind {
                    EntityMoveKind::Start | EntityMoveKind::Checkpoint => 2,
                    EntityMoveKind::Stop => 1,
                    EntityMoveKind::Teleport => entity.state,
                    EntityMoveKind::Despawn => 8,
                };
            });
            true
        }
        S2cKind::ActorMotionPlan(plan) => crate::motion_application::apply_plan(world, plan),
        S2cKind::ActorRunReaffirmed(event) => {
            crate::motion_application::apply_reaffirm(world, event)
        }
        S2cKind::ActorMotionStopped(stopped) => {
            crate::motion_application::apply_stop(world, stopped)
        }
        S2cKind::ActionResult(result) if result.result == p::ActionResult::Rejected.0 => {
            if result.kind == p::ActionKind::Interact.0 {
                xlqy_core::action_feedback::record_interaction_rejection(
                    world,
                    &result.actor_id,
                    &result.skill_id,
                    &result.ability,
                    &result.reason,
                )
            } else {
                xlqy_core::action_feedback::record_rejection(
                    world,
                    &result.actor_id,
                    &result.reason,
                )
            }
        }
        S2cKind::ActionResult(result)
            if result.kind == p::ActionKind::BasicAttack.0
                && result.result != p::ActionResult::Rejected.0 =>
        {
            let Some(target) = world
                .entities
                .iter()
                .find(|entity| entity.id == result.target_id)
            else {
                if world
                    .combat
                    .as_ref()
                    .is_some_and(|combat| combat.target_id == result.target_id)
                {
                    world.combat = None;
                }
                return false;
            };
            if result.target_life <= 0
                || target.state == 8
                || target.kind == "corpse"
                || (target.kind == "enemy" && target.hp_max > 0 && target.hp <= 0)
            {
                world.combat = None;
                return true;
            }
            world.combat = Some(Combat {
                target_id: result.target_id.clone(),
                name: target.name.clone(),
                hp: i64::from(result.target_life.max(0)),
            });
            true
        }
        _ => false,
    }
}
