use super::super::{
    source_distance_in_range, ActivityKind, PlayerObservation, Runtime, TargetObservation,
};

/// `AutoPickItem` skips while `m_CarryItem.GetCount() > 40` (Assistant.cpp:1032),
/// where 40 is the whole original carry bag (Equip.cpp:154). The gate is "more
/// entries than the bag holds", so it scales with the ordinary bag.
const SOURCE_BAG_GATE: usize = xlqy3_shared::models::Inventory::BAG_SLOTS;

impl Runtime {
    /// AutoPickItem reaches its modulo clear only after enabled/bag guards.
    /// The caller has already applied MainLoop's dead/cast/protection guards.
    pub(in crate::assistant) fn prepare_pickup_callback(
        &mut self,
        player: &PlayerObservation,
        counter: Option<u64>,
    ) {
        let enabled = self.config.as_ref().is_some_and(|config| {
            config
                .activities
                .iter()
                .any(|activity| activity.enabled && activity.kind == ActivityKind::Pickup)
        });
        if enabled
            && player.occupied_bag_slots <= SOURCE_BAG_GATE
            && counter.is_some_and(|counter| counter > 0 && counter % 600 == 0)
        {
            self.pickup_state.attempted.clear();
        }
    }

    pub(in crate::assistant) fn pickup_candidate_allowed(
        &self,
        player: &PlayerObservation,
        kind: ActivityKind,
        target: &TargetObservation,
    ) -> bool {
        kind != ActivityKind::Pickup
            || (player.occupied_bag_slots <= SOURCE_BAG_GATE
                && !self.pickup_state.attempted.contains(&target.entity_id)
                && !self.has_no_way_to(&target.entity_id)
                && source_distance_in_range(player.x, player.y, target.x, target.y, 400))
    }
}
