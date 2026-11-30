use super::super::{
    source_distance_in_range, ActivityKind, Intent, Phase, PlayerObservation, Runtime,
    TargetObservation,
};

impl Runtime {
    pub(in crate::assistant) fn drive_pickup(
        &mut self,
        player: &PlayerObservation,
        target: &TargetObservation,
    ) -> Vec<Intent> {
        if self.pending_action_id.is_some() || self.pending_navigation_id.is_some() {
            return Vec::new();
        }
        if !source_distance_in_range(player.x, player.y, target.x, target.y, 200) {
            let mut intent = self.navigate(ActivityKind::Pickup, &target.entity_id, 200, 100);
            if let Intent::NavigateToEntity {
                desired_distance, ..
            } = &mut intent
            {
                *desired_distance = Some(200);
            }
            return vec![intent];
        }
        // Source records the ID before SendPickItem. A rejected request must
        // not retry every second or hide another eligible item of the same name.
        self.pickup_state.attempted.insert(target.entity_id.clone());
        self.record_activity_attempt(ActivityKind::Pickup);
        self.next_action_id = self.next_action_id.saturating_add(1).max(1);
        self.pending_action_id = Some(self.next_action_id);
        self.phase = Phase::AwaitingAction;
        vec![Intent::PickupItem {
            run_id: self.run_id,
            revision: self.revision,
            action_id: self.next_action_id,
            drop_id: target.entity_id.clone(),
        }]
    }
}
