//! Map-owned movement lifecycle. AI requests routes; only the 40ms scheduler
//! advances positions. All publications use existing typed wire messages.
use super::{NavigationFrame, NpcNavigationRoute, NpcNavigationState};
use crate::passability::PassabilityMap;
use crate::world::{npc_view, MapInstance};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use xlqy3_shared::models::{
    ActorMotionPlan, EntityState, MotionPlanSource, MotionStopReason, MovePoint, NpcInstance,
    S2cMsg,
};

#[derive(Debug, Clone)]
pub(in crate::world) struct NpcMotion {
    pub(super) route: NpcNavigationRoute,
    pub(super) plan: ActorMotionPlan,
    advanced_at: Instant,
}

impl From<&NpcInstance> for NpcNavigationState {
    fn from(npc: &NpcInstance) -> Self {
        Self {
            entity_kind: npc.entity_kind,
            x: npc.x,
            y: npc.y,
            direction: npc.direction,
            state: npc.state,
            speed: npc.template.speed,
            flying: npc.template.flying,
        }
    }
}

fn stopped(motion: &NpcMotion, npc: &NpcInstance, now_ms: u64, reason: MotionStopReason) -> S2cMsg {
    S2cMsg::ActorMotionStopped {
        movement_id: motion.plan.movement_id,
        actor_id: npc.id.clone(),
        map_id: motion.plan.map_id.clone(),
        server_time_ms: now_ms,
        position: MovePoint { x: npc.x, y: npc.y },
        direction: npc.direction,
        reason,
    }
}

impl MapInstance {
    /// Read-only debug barrier: a browser snapshot must not treat a stale
    /// waypoint projection as the actor's position before this map has run
    /// its movement pass for the current controlled logical timestamp.
    pub(crate) fn debug_last_npc_movement_pass_ms(&self) -> u64 {
        self.last_npc_movement_pass_ms
    }

    pub(in crate::world) fn install_npc_route(&mut self, id: String, route: NpcNavigationRoute) {
        self.install_npc_route_with_source(id, route, MotionPlanSource::Scripted);
    }

    pub(in crate::world) fn install_npc_route_with_source(
        &mut self,
        id: String,
        route: NpcNavigationRoute,
        source: MotionPlanSource,
    ) {
        let Some(npc) = self.find_npc(&id) else {
            return;
        };
        if NpcNavigationState::from(npc) != route.expected {
            return;
        }
        let from = MovePoint { x: npc.x, y: npc.y };
        let view = npc_view(npc);
        if let Some(old) = self.npc_routes.get(&id) {
            self.broadcast(stopped(
                old,
                npc,
                self.motion_time_ms,
                MotionStopReason::Replanned,
            ));
        }
        self.next_npc_motion_id = self.next_npc_motion_id.saturating_add(1);
        let plan = ActorMotionPlan {
            movement_id: self.next_npc_motion_id,
            actor_id: id.clone(),
            map_id: self.name.clone(),
            server_started_at_ms: self.motion_time_ms,
            from,
            waypoints: route
                .waypoints
                .iter()
                .map(|&(x, y)| MovePoint { x, y })
                .collect(),
            speed: u16::from(route.expected.speed),
            direction: route.expected.direction,
            mounted: false,
            source,
            run_id: 0,
            assistant_runtime_revision: 0,
            requested_destination: Some(MovePoint {
                x: route.requested_destination.0,
                y: route.requested_destination.1,
            }),
        };
        self.npc_routes.insert(
            id,
            NpcMotion {
                route,
                plan: plan.clone(),
                advanced_at: self.motion_clock,
            },
        );
        // Run projection after any previous Stop, and before the new plan.
        self.broadcast(S2cMsg::NpcChanged { npc: view });
        self.broadcast(S2cMsg::ActorMotionPlan { plan });
    }

    /// The same immutable plan can accompany a late introduction. Its server
    /// timestamp lets a new observer sample the current point, not replay it.
    pub(crate) fn npc_motion_plan(&self, id: &str) -> Option<S2cMsg> {
        let motion = self.npc_routes.get(id)?;
        let npc = self.find_npc(id)?;
        (npc.hp > 0 && NpcNavigationState::from(npc) == motion.route.expected).then(|| {
            S2cMsg::ActorMotionPlan {
                plan: motion.plan.clone(),
            }
        })
    }

    pub(crate) fn advance_npc_routes(
        &mut self,
        now: Instant,
        now_ms: u64,
        passability: &PassabilityMap,
        owners_in_map: &HashSet<String>,
    ) {
        self.motion_time_ms = now_ms;
        self.motion_clock = now;
        if self.npc_routes.is_empty() {
            self.last_npc_movement_pass_ms = now_ms;
            return;
        }
        // Bound catch-up after a lock stall or clock jump so a >2s stall never
        // snowballs into an unbounded NPC catch-up storm + broadcast flood.
        const MAX_CATCHUP_WINDOW: Duration = Duration::from_millis(160);
        let npc_indices: HashMap<String, usize> = if self.npc_routes.len() > 2 {
            self.npcs
                .iter()
                .enumerate()
                .map(|(idx, npc)| (npc.id.clone(), idx))
                .collect()
        } else {
            HashMap::new()
        };
        let mut events = Vec::new();
        self.npc_routes.retain(|id, motion| {
            let npc = if !npc_indices.is_empty() {
                npc_indices.get(id).and_then(|&idx| self.npcs.get_mut(idx))
            } else {
                self.npcs.iter_mut().find(|npc| npc.id == *id)
            };
            let Some(npc) = npc else {
                // Despawn/map transfer owns its own publication. No ghost stop
                // may recreate an actor which is already absent from this map.
                return false;
            };
            let disabled = npc.effects.timers[crate::effects::TIMER_FIXUP] > 0
                || npc.effects.timers[crate::effects::TIMER_FAINT] > 0
                || npc.template.speed == 0
                || (!npc.owner_name.is_empty() && !owners_in_map.contains(&npc.owner_name));
            if disabled && npc.state == EntityState::Run {
                npc.state = EntityState::Stand;
            }
            let mut actor = NpcNavigationState::from(&*npc);
            if npc.hp <= 0 || actor != motion.route.expected {
                events.push(stopped(
                    motion,
                    npc,
                    now_ms,
                    MotionStopReason::ActorStateChanged,
                ));
                // Stop must not leave an Attack/Dead/teleported actor as Stand.
                events.push(S2cMsg::NpcChanged { npc: npc_view(npc) });
                return false;
            }
            if let Some(lag) = now.checked_duration_since(motion.advanced_at) {
                if lag > MAX_CATCHUP_WINDOW {
                    motion.advanced_at = now - MAX_CATCHUP_WINDOW;
                }
            }
            while now
                .checked_duration_since(motion.advanced_at)
                .unwrap_or_default()
                >= Duration::from_millis(40)
            {
                motion.advanced_at += Duration::from_millis(40);
                let old_index = motion.route.waypoint_index;
                let old_revision = motion.route.revision;
                let origin = actor;
                let result = motion
                    .route
                    .advance_frame(&mut actor, &self.name, passability);
                npc.x = actor.x;
                npc.y = actor.y;
                npc.direction = actor.direction;
                npc.state = actor.state;
                if result != NavigationFrame::Moved {
                    let reason = match result {
                        NavigationFrame::Arrived => MotionStopReason::Arrived,
                        NavigationFrame::Blocked => MotionStopReason::Blocked,
                        _ => MotionStopReason::ActorStateChanged,
                    };
                    let frame_ms = now_ms
                        .saturating_sub(now.duration_since(motion.advanced_at).as_millis() as u64);
                    events.push(stopped(motion, npc, frame_ms, reason));
                    events.push(S2cMsg::NpcChanged { npc: npc_view(npc) });
                    return false;
                }
                if old_revision != motion.route.revision {
                    let frame_ms = now_ms
                        .saturating_sub(now.duration_since(motion.advanced_at).as_millis() as u64);
                    let (stop, plan) =
                        motion.renew_plan(&mut self.next_npc_motion_id, origin, frame_ms);
                    events.push(stop);
                    events.push(S2cMsg::NpcChanged { npc: npc_view(npc) });
                    events.push(plan);
                } else if old_index != motion.route.waypoint_index {
                    events.push(S2cMsg::NpcChanged { npc: npc_view(npc) });
                }
            }
            true
        });
        for event in events {
            self.broadcast(event);
        }
        self.last_npc_movement_pass_ms = now_ms;
    }
}
