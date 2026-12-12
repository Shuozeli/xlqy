use super::model::{PlanBlend, PlannedMotion, PLAN_BLEND_MAX};
use super::RemotePresentation;
use crate::{
    ActorMotionPlan, ActorMotionStopped, ActorMotionTrack, ActorRunReaffirmed, MapCoord,
    MotionStopReason, RemoteMotionPoint, RemoteMotionTrack,
};

impl RemotePresentation {
    pub fn reset(&mut self, map_id: &str) {
        self.map_id = map_id.into();
        self.observed.clear();
        self.planned.clear();
        self.manual.clear();
        self.jumps.clear();
        self.replanned_from.clear();
    }

    pub fn set_map(&mut self, map_id: &str) {
        if self.map_id != map_id {
            self.reset(map_id);
        }
    }

    pub fn apply_plan(&mut self, plan: ActorMotionPlan, local_started_at_ms: u64) {
        self.apply_plan_at(plan, local_started_at_ms, None);
    }

    /// `apply_plan` for a renderer that is drawing the actor at `now_ms`: a
    /// replacing plan that starts within `PLAN_BLEND_MAX` of the drawn
    /// position fades the gap out instead of jumping (a chasing monster
    /// re-plans often, and network jitter moves each plan's start a little).
    pub fn apply_plan_blended(
        &mut self,
        plan: ActorMotionPlan,
        local_started_at_ms: u64,
        now_ms: u64,
    ) {
        self.apply_plan_at(plan, local_started_at_ms, Some(now_ms));
    }

    fn drawn_position(&self, actor_id: &str, now_ms: u64) -> Option<RemoteMotionPoint> {
        if let Some((drawn, stopped_ms)) = self.replanned_from.get(actor_id) {
            if *stopped_ms == now_ms {
                return Some(*drawn);
            }
        }
        if let Some(planned) = self.planned.get(actor_id) {
            let position = planned.track.sample(now_ms).position;
            return Some(
                planned
                    .blend
                    .map_or(position, |blend| blend.apply(position, now_ms)),
            );
        }
        if let Some(manual) = self.manual.get(actor_id) {
            return Some(manual.sample(now_ms).position);
        }
        self.observed
            .get(actor_id)
            .map(|track| track.position_at(now_ms))
    }

    fn apply_plan_at(
        &mut self,
        plan: ActorMotionPlan,
        local_started_at_ms: u64,
        now_ms: Option<u64>,
    ) {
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
            let blend = now_ms.and_then(|now_ms| {
                let drawn = self.drawn_position(&id, now_ms)?;
                let start = track.sample(now_ms).position;
                let offset = RemoteMotionPoint {
                    x: drawn.x - start.x,
                    y: drawn.y - start.y,
                };
                let small =
                    offset.x.abs() <= PLAN_BLEND_MAX.0 && offset.y.abs() <= PLAN_BLEND_MAX.1;
                let visible = offset.x.abs() >= 0.5 || offset.y.abs() >= 0.5;
                (small && visible).then_some(PlanBlend {
                    offset,
                    started_ms: now_ms,
                })
            });
            self.replanned_from.remove(&id);
            self.manual.remove(&id);
            self.planned.insert(
                id,
                PlannedMotion {
                    track,
                    mounted,
                    deferred_manual: None,
                    blend,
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
        // The new plan follows in the same batch. Blend it from where the
        // actor is drawn, not from the stop point: a companion that follows
        // its owner re-plans at every waypoint of the owner's.
        if stop.reason == MotionStopReason::Replanned {
            if let Some(drawn) = self.drawn_position(&stop.actor_id, now_ms) {
                self.replanned_from
                    .insert(stop.actor_id.clone(), (drawn, now_ms));
            }
        } else {
            self.replanned_from.remove(&stop.actor_id);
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
