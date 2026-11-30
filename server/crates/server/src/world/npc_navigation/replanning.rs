use super::{NpcMotion, NpcNavigationRoute, NpcNavigationState};
use xlqy3_shared::models::{MotionStopReason, MovePoint, NpcInstance, S2cMsg};

impl NpcNavigationRoute {
    /// DoRun while Run changes only m_Dest. Do not find a path or turn until
    /// OnRun consumes the current waypoint. A later request replaces this one.
    pub(crate) fn defer_destination(
        &mut self,
        actor: &NpcNavigationState,
        map_name: &str,
        destination: (u16, u16),
    ) -> bool {
        if self.terminal.is_some() || self.map_name != map_name || self.expected != *actor {
            return false;
        }
        self.pending_destination =
            (destination != self.requested_destination).then_some(destination);
        true
    }
}

impl NpcMotion {
    pub(in crate::world) fn retarget(
        &mut self,
        npc: &NpcInstance,
        map_name: &str,
        destination: (u16, u16),
    ) -> bool {
        self.route
            .defer_destination(&npc.into(), map_name, destination)
    }

    /// A changed route gets a new immutable plan. This activation has already
    /// advanced one source step, so its origin is anchored one 40ms frame back.
    /// Never reset advanced_at: AI updates do not restart the movement clock.
    pub(super) fn renew_plan(
        &mut self,
        next_id: &mut u64,
        origin: NpcNavigationState,
        frame_ms: u64,
    ) -> (S2cMsg, S2cMsg) {
        let from = MovePoint {
            x: origin.x,
            y: origin.y,
        };
        let stop = S2cMsg::ActorMotionStopped {
            movement_id: self.plan.movement_id,
            actor_id: self.plan.actor_id.clone(),
            map_id: self.plan.map_id.clone(),
            server_time_ms: frame_ms,
            position: from,
            direction: origin.direction,
            reason: MotionStopReason::Replanned,
        };
        *next_id = next_id.saturating_add(1);
        self.plan.movement_id = *next_id;
        self.plan.server_started_at_ms = frame_ms.saturating_sub(40);
        self.plan.from = from;
        self.plan.direction = self.route.expected.direction;
        self.plan.waypoints = self
            .route
            .waypoints
            .iter()
            .map(|&(x, y)| MovePoint { x, y })
            .collect();
        self.plan.requested_destination = Some(MovePoint {
            x: self.route.requested_destination.0,
            y: self.route.requested_destination.1,
        });
        (
            stop,
            S2cMsg::ActorMotionPlan {
                plan: self.plan.clone(),
            },
        )
    }
}
