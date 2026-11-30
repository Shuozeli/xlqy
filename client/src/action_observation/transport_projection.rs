use super::{
    projection::{action_view, ActionView},
    transport::{TransportEvent, TransportHistory},
};
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct TransportView<'a> {
    schema_version: u8,
    epoch: u32,
    after: u32,
    latest: u32,
    gap: bool,
    events: Vec<ObservedTransport<'a>>,
}

#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum ObservedTransport<'a> {
    Pose {
        seq: u32,
        id: &'a str,
        pose: &'static str,
        appearance_action: u8,
        raw_dest: Option<(u16, u16)>,
        speed: Option<u8>,
    },
    PoseApplied {
        seq: u32,
        id: &'a str,
        entity_found: bool,
        appearance_action: Option<u8>,
    },
    MotionPlan {
        seq: u32,
        id: &'a str,
        map_id: &'a str,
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
        seq: u32,
        id: &'a str,
        map_id: &'a str,
        movement_id: u64,
        reaffirm_seq: u64,
        speed: u16,
        position: (u16, u16),
        raw_dest: (u16, u16),
        server_time_ms: u64,
    },
    MotionStopped {
        seq: u32,
        id: &'a str,
        map_id: &'a str,
        position: (u16, u16),
        movement_id: u64,
        server_time_ms: u64,
        reason: &'static str,
    },
    AssistantState {
        seq: u32,
        source: &'static str,
        run_id: u64,
        runtime_revision: u64,
        phase: u8,
        run_checkbox_checked: bool,
        started_at_server_ms: Option<u64>,
    },
    Action {
        seq: u32,
        #[serde(flatten)]
        action: ActionView<'a>,
    },
    NpcChanged {
        seq: u32,
        id: &'a str,
        hp: i64,
        hp_max: i64,
        state: i64,
        on_sale: bool,
        sale_ad: &'a str,
    },
    NpcHealth {
        seq: u32,
        id: &'a str,
        hp: i32,
    },
    NpcDied {
        seq: u32,
        id: &'a str,
    },
    NpcDespawned {
        seq: u32,
        id: &'a str,
    },
    ShopList {
        seq: u32,
        shop_id: &'a str,
        item_count: usize,
    },
    Resync {
        seq: u32,
        reason: &'static str,
    },
}

pub(super) fn report(history: &TransportHistory, after: u32) -> TransportView<'_> {
    TransportView {
        schema_version: 1,
        epoch: history.epoch,
        after,
        latest: history.latest,
        gap: history.gap_after(after),
        events: history
            .events
            .iter()
            .filter(|(seq, _)| *seq > after)
            .map(|(seq, event)| {
                let seq = *seq;
                match event {
                    TransportEvent::Pose {
                        id,
                        pose,
                        appearance_action,
                        raw_dest,
                        speed,
                    } => ObservedTransport::Pose {
                        seq,
                        id,
                        pose,
                        appearance_action: *appearance_action,
                        raw_dest: *raw_dest,
                        speed: *speed,
                    },
                    TransportEvent::PoseApplied {
                        id,
                        entity_found,
                        appearance_action,
                    } => ObservedTransport::PoseApplied {
                        seq,
                        id,
                        entity_found: *entity_found,
                        appearance_action: *appearance_action,
                    },
                    TransportEvent::MotionPlan {
                        id,
                        map_id,
                        from,
                        endpoint,
                        raw_dest,
                        waypoint_count,
                        speed,
                        movement_id,
                        server_time_ms,
                        mounted,
                    } => ObservedTransport::MotionPlan {
                        seq,
                        id,
                        map_id,
                        from: *from,
                        endpoint: *endpoint,
                        raw_dest: *raw_dest,
                        waypoint_count: *waypoint_count,
                        speed: *speed,
                        movement_id: *movement_id,
                        server_time_ms: *server_time_ms,
                        mounted: *mounted,
                    },
                    TransportEvent::MotionReaffirmed {
                        id,
                        map_id,
                        movement_id,
                        reaffirm_seq,
                        speed,
                        position,
                        raw_dest,
                        server_time_ms,
                    } => ObservedTransport::MotionReaffirmed {
                        seq,
                        id,
                        map_id,
                        movement_id: *movement_id,
                        reaffirm_seq: *reaffirm_seq,
                        speed: *speed,
                        position: *position,
                        raw_dest: *raw_dest,
                        server_time_ms: *server_time_ms,
                    },
                    TransportEvent::MotionStopped {
                        id,
                        map_id,
                        position,
                        movement_id,
                        server_time_ms,
                        reason,
                    } => ObservedTransport::MotionStopped {
                        seq,
                        id,
                        map_id,
                        position: *position,
                        movement_id: *movement_id,
                        server_time_ms: *server_time_ms,
                        reason,
                    },
                    TransportEvent::AssistantState {
                        source,
                        run_id,
                        runtime_revision,
                        phase,
                        run_checkbox_checked,
                        started_at_server_ms,
                    } => ObservedTransport::AssistantState {
                        seq,
                        source,
                        run_id: *run_id,
                        runtime_revision: *runtime_revision,
                        phase: *phase,
                        run_checkbox_checked: *run_checkbox_checked,
                        started_at_server_ms: *started_at_server_ms,
                    },
                    TransportEvent::Action(action) => ObservedTransport::Action {
                        seq,
                        action: action_view(action),
                    },
                    TransportEvent::NpcChanged {
                        id,
                        hp,
                        hp_max,
                        state,
                        on_sale,
                        sale_ad,
                    } => ObservedTransport::NpcChanged {
                        seq,
                        id,
                        hp: *hp,
                        hp_max: *hp_max,
                        state: *state,
                        on_sale: *on_sale,
                        sale_ad,
                    },
                    TransportEvent::NpcHealth { id, hp } => {
                        ObservedTransport::NpcHealth { seq, id, hp: *hp }
                    }
                    TransportEvent::NpcDied { id } => ObservedTransport::NpcDied { seq, id },
                    TransportEvent::NpcDespawned { id } => {
                        ObservedTransport::NpcDespawned { seq, id }
                    }
                    TransportEvent::ShopList {
                        shop_id,
                        item_count,
                    } => ObservedTransport::ShopList {
                        seq,
                        shop_id,
                        item_count: *item_count,
                    },
                    TransportEvent::Resync { reason } => ObservedTransport::Resync { seq, reason },
                }
            })
            .collect(),
    }
}
