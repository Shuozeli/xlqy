//! Compact ordered wire evidence. This is not a second authoritative world.
use super::model::BoundedHistory;
use xlqy_wire::{ActionOutcome, S2cKind};

pub(super) type TransportHistory = BoundedHistory<TransportEvent>;

#[derive(Clone)]
pub(super) enum TransportEvent {
    Action(ActionOutcome),
    Pose {
        id: String,
        pose: &'static str,
        appearance_action: u8,
        raw_dest: Option<(u16, u16)>,
        speed: Option<u8>,
    },
    PoseApplied {
        id: String,
        entity_found: bool,
        appearance_action: Option<u8>,
    },
    MotionPlan {
        id: String,
        map_id: String,
        from: (u16, u16),
        endpoint: Option<(u16, u16)>,
        raw_dest: Option<(u16, u16)>,
        waypoint_count: usize,
        speed: u16,
        movement_id: u64,
        server_time_ms: u64,
        mounted: bool,
    },
    MotionReaffirmed {
        id: String,
        map_id: String,
        movement_id: u64,
        reaffirm_seq: u64,
        speed: u16,
        position: (u16, u16),
        raw_dest: (u16, u16),
        server_time_ms: u64,
    },
    MotionStopped {
        id: String,
        map_id: String,
        position: (u16, u16),
        movement_id: u64,
        server_time_ms: u64,
        reason: &'static str,
    },
    AssistantState {
        source: &'static str,
        run_id: u64,
        runtime_revision: u64,
        phase: u8,
        run_checkbox_checked: bool,
        started_at_server_ms: Option<u64>,
    },
    NpcChanged {
        id: String,
        hp: i64,
        hp_max: i64,
        state: i64,
        on_sale: bool,
        sale_ad: String,
    },
    NpcHealth {
        id: String,
        hp: i32,
    },
    NpcDied {
        id: String,
    },
    NpcDespawned {
        id: String,
    },
    ShopList {
        shop_id: String,
        item_count: usize,
    },
    Resync {
        reason: &'static str,
    },
}

pub(super) fn applied_pose(
    message: &S2cKind,
    world: Option<&xlqy_core::WorldSnapshot>,
) -> Option<TransportEvent> {
    let id = match message {
        S2cKind::PlayerRun { id, .. }
        | S2cKind::PlayerStand { id, .. }
        | S2cKind::PlayerSit { id } => id,
        _ => return None,
    };
    let entity = world.and_then(|world| world.entities.iter().find(|entity| entity.id == *id));
    Some(TransportEvent::PoseApplied {
        id: id.clone(),
        entity_found: entity.is_some(),
        appearance_action: entity.map(|entity| entity.appearance_action),
    })
}

pub(super) fn capture(message: &S2cKind) -> Option<TransportEvent> {
    Some(match message {
        S2cKind::ActionResult(action) => TransportEvent::Action(action.clone()),
        S2cKind::PlayerSit { id } => TransportEvent::Pose {
            id: id.clone(),
            pose: "sit",
            appearance_action: 0,
            raw_dest: None,
            speed: None,
        },
        S2cKind::PlayerStand {
            id,
            appearance_action,
            ..
        } => TransportEvent::Pose {
            id: id.clone(),
            pose: "stand",
            appearance_action: *appearance_action,
            raw_dest: None,
            speed: None,
        },
        S2cKind::PlayerRun {
            id,
            dest_x,
            dest_y,
            speed,
            ..
        } => TransportEvent::Pose {
            id: id.clone(),
            pose: "run",
            appearance_action: 0,
            raw_dest: Some((*dest_x, *dest_y)),
            speed: Some(*speed),
        },
        S2cKind::ActorMotionPlan(plan) => TransportEvent::MotionPlan {
            id: plan.actor_id.clone(),
            map_id: plan.map_id.clone(),
            from: (plan.from_x, plan.from_y),
            endpoint: plan.waypoints.last().copied(),
            raw_dest: plan.requested_destination,
            waypoint_count: plan.waypoints.len(),
            speed: plan.speed,
            movement_id: plan.movement_id,
            server_time_ms: plan.server_started_at_ms,
            mounted: plan.mounted,
        },
        S2cKind::ActorRunReaffirmed(event) => TransportEvent::MotionReaffirmed {
            id: event.actor_id.clone(),
            map_id: event.map_id.clone(),
            movement_id: event.movement_id,
            reaffirm_seq: event.reaffirm_seq,
            speed: event.speed,
            position: (event.x, event.y),
            raw_dest: (event.dest_x, event.dest_y),
            server_time_ms: event.server_time_ms,
        },
        S2cKind::ActorMotionStopped(stop) => TransportEvent::MotionStopped {
            id: stop.actor_id.clone(),
            map_id: stop.map_id.clone(),
            position: (stop.x, stop.y),
            movement_id: stop.movement_id,
            server_time_ms: stop.server_time_ms,
            reason: match stop.reason {
                xlqy_core::MotionStopReason::Arrived => "arrived",
                xlqy_core::MotionStopReason::ManualOverride => "manual_override",
                xlqy_core::MotionStopReason::Replanned => "replanned",
                xlqy_core::MotionStopReason::Blocked => "blocked",
                xlqy_core::MotionStopReason::ActorStateChanged => "actor_state_changed",
                xlqy_core::MotionStopReason::MapChanged => "map_changed",
            },
        },
        S2cKind::AssistantSnapshot(state) => TransportEvent::AssistantState {
            source: "snapshot",
            run_id: state.run_id,
            runtime_revision: state.runtime_revision,
            phase: state.phase,
            run_checkbox_checked: state.run_checkbox_checked,
            started_at_server_ms: state.started_at_server_ms,
        },
        S2cKind::AssistantStateChanged(state) => TransportEvent::AssistantState {
            source: "state_changed",
            run_id: state.run_id,
            runtime_revision: state.runtime_revision,
            phase: state.phase,
            run_checkbox_checked: state.run_checkbox_checked,
            started_at_server_ms: state.started_at_server_ms,
        },
        S2cKind::NpcChanged(npc) => TransportEvent::NpcChanged {
            id: npc.id.clone(),
            hp: npc.hp,
            hp_max: npc.hp_max,
            state: npc.state,
            on_sale: npc.on_sale,
            sale_ad: npc.sale_ad.clone(),
        },
        S2cKind::NpcUpdate { id, hp } => TransportEvent::NpcHealth {
            id: id.clone(),
            hp: *hp,
        },
        S2cKind::NpcDied { id, .. } => TransportEvent::NpcDied { id: id.clone() },
        S2cKind::NpcDespawned(id) => TransportEvent::NpcDespawned { id: id.clone() },
        S2cKind::ShopList(shop) => TransportEvent::ShopList {
            shop_id: shop.shop_id.clone(),
            item_count: shop.items.len(),
        },
        S2cKind::World(_) => TransportEvent::Resync { reason: "world" },
        S2cKind::EnterMap { .. } => TransportEvent::Resync {
            reason: "enter_map",
        },
        S2cKind::NpcVisibility(_) => TransportEvent::Resync {
            reason: "npc_visibility",
        },
        _ => return None,
    })
}
