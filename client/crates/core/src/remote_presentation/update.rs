use super::{model::PlannedMotion, RemotePresentation};
use crate::{
    ActorMotionPlan, ActorMotionStopped, ActorMotionTrack, ActorRunReaffirmed, MapCoord,
    RemoteMotionPoint, RemoteMotionTrack,
};

impl RemotePresentation {
    pub fn reset(&mut self, map_id: &str) {
        self.map_id = map_id.into();
        self.observed.clear();
        self.planned.clear();
        self.manual.clear();
        self.jumps.clear();
    }

    pub fn set_map(&mut self, map_id: &str) {
        if self.map_id != map_id {
            self.reset(map_id);
        }
    }

    pub fn apply_plan(&mut self, plan: ActorMotionPlan, local_started_at_ms: u64) {
        if plan.map_id != self.map_id
            || self
                .planned
                .get(&plan.actor_id)
                .is_some_and(|current| current.track.movement_id() >= plan.movement_id)
        {
            return;
        }
        let id = plan.actor_id.clone();
        let mounted = plan.mounted;
        if let Some(track) = ActorMotionTrack::new(plan, local_started_at_ms) {
            self.manual.remove(&id);
            self.planned.insert(
                id,
                PlannedMotion {
                    track,
                    mounted,
                    deferred_manual: None,
                },
            );
        }
    }

    pub fn apply_reaffirm(&mut self, event: &ActorRunReaffirmed, now_ms: u64) -> bool {
        if event.map_id != self.map_id {
            return false;
        }
        self.planned
            .get_mut(&event.actor_id)
            .is_some_and(|current| {
                if !current.track.apply_reaffirm(event, now_ms) {
                    return false;
                }
                let destination = (event.dest_x, event.dest_y);
                if destination == current.track.requested_destination() {
                    current.deferred_manual = None;
                } else if let Some(pending) = current.deferred_manual.as_mut() {
                    pending.destination = MapCoord {
                        x: i32::from(destination.0),
                        y: i32::from(destination.1),
                    };
                    pending.speed = event.speed as u8;
                }
                true
            })
    }

    pub fn apply_stop(&mut self, stop: &ActorMotionStopped, now_ms: u64) {
        if stop.map_id != self.map_id
            || self
                .planned
                .get(&stop.actor_id)
                .is_some_and(|current| current.track.movement_id() > stop.movement_id)
        {
            return;
        }
        self.planned.remove(&stop.actor_id);
        self.observed.insert(
            stop.actor_id.clone(),
            RemoteMotionTrack::new(
                RemoteMotionPoint {
                    x: f32::from(stop.x),
                    y: f32::from(stop.y),
                },
                now_ms,
            ),
        );
    }
}
