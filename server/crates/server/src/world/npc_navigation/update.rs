use super::{NavigationFrame, NpcNavigationRoute, NpcNavigationState};
use crate::passability::{PassabilityMap, SourcePath};
use crate::world::route_planning::{NextRoute, RouteQuestion};
use xlqy3_shared::models::{EntityKind, EntityState};

fn approach(value: u16, target: u16, amount: u16) -> u16 {
    if value < target {
        value.saturating_add(amount).min(target)
    } else {
        value.saturating_sub(amount).max(target)
    }
}

impl NpcNavigationRoute {
    /// Whether this actor walks at all.
    pub(crate) fn walks(actor: &NpcNavigationState) -> bool {
        matches!(
            actor.entity_kind,
            EntityKind::Enemy | EntityKind::Pet | EntityKind::Summon
        ) && actor.speed > 0
            && actor.state != EntityState::Dead
    }

    /// Plan and start in one step, for tests without a world.
    #[cfg(test)]
    pub(crate) fn start(
        actor: &mut NpcNavigationState,
        map_name: &str,
        destination: (u16, u16),
        passability: &PassabilityMap,
    ) -> Option<Self> {
        if !Self::walks(actor) {
            return None;
        }
        let question = RouteQuestion {
            map: map_name.into(),
            from: (actor.x, actor.y),
            to: destination,
            over_low: actor.flying,
        };
        Self::follow(actor, map_name, destination, question.answer(passability))
    }

    /// `KmNpc::DoRun` with its path: enter Run, without advancing time.
    /// Without a way the actor stands.
    pub(crate) fn follow(
        actor: &mut NpcNavigationState,
        map_name: &str,
        destination: (u16, u16),
        path: Option<SourcePath>,
    ) -> Option<Self> {
        let Some(path) = path else {
            actor.state = EntityState::Stand;
            return None;
        };
        let first = path.waypoints[0];
        actor.direction = crate::movement::source_direction_from_vector(
            i32::from(first.0) - i32::from(actor.x),
            i32::from(first.1) - i32::from(actor.y),
        );
        actor.state = EntityState::Run;
        Some(Self {
            map_name: map_name.into(),
            waypoints: path.waypoints,
            waypoint_index: 0,
            requested_destination: destination,
            pending_destination: None,
            next_route: None,
            revision: 0,
            expected: *actor,
            terminal: None,
        })
    }

    /// One and only one `KmNpc::OnRun` activation (40 ms). The caller owns
    /// elapsed time; this primitive never sleeps or reads a wall clock.
    pub(crate) fn advance_frame(
        &mut self,
        actor: &mut NpcNavigationState,
        map_name: &str,
        passability: &PassabilityMap,
    ) -> NavigationFrame {
        if let Some(terminal) = self.terminal {
            return terminal;
        }
        // A teleport, attack, death, turn, speed/flying change or different
        // map invalidates this cursor. Never restore old state over that event.
        if map_name != self.map_name || *actor != self.expected {
            self.terminal = Some(NavigationFrame::Interrupted);
            return NavigationFrame::Interrupted;
        }
        let reached_waypoint = self.waypoints.get(self.waypoint_index) == Some(&(actor.x, actor.y));
        if reached_waypoint {
            // Source checks the current path point's obstacle before advancing
            // its cursor, even if a different destination is pending.
            if !passability.is_source_route_step_passable(
                map_name,
                (actor.x, actor.y),
                (actor.x, actor.y),
                (actor.x, actor.y),
                actor.flying,
            ) {
                return self.stop(actor, NavigationFrame::Blocked);
            }
            self.waypoint_index += 1;
            // OnRun stops at the old final point before considering m_Dest.
            if self.waypoint_index >= self.waypoints.len() {
                return self.stop(actor, NavigationFrame::Arrived);
            }
            // OnRun checks an obstructed final old point before its m_Dest
            // comparison; that check applies even to a flying actor.
            if self.waypoint_index + 1 == self.waypoints.len() {
                let end = self.waypoints[self.waypoint_index];
                if !passability.is_passable(map_name, end.0, end.1, false) {
                    return self.stop(actor, NavigationFrame::Blocked);
                }
            }
            if let Some(destination) = self.pending_destination {
                let question = RouteQuestion {
                    map: map_name.into(),
                    from: (actor.x, actor.y),
                    to: destination,
                    over_low: actor.flying,
                };
                // Not ready yet: walk on along the old route, and ask again
                // from the waypoint after this one.
                if let Ok(path) = NextRoute::take(&mut self.next_route, &question, passability) {
                    let revision = self.revision.saturating_add(1);
                    let Some(mut replacement) = Self::follow(actor, map_name, destination, path)
                    else {
                        return self.stop(actor, NavigationFrame::Blocked);
                    };
                    replacement.revision = revision;
                    *self = replacement;
                }
            }
        }
        let Some(waypoint) = self.waypoints.get(self.waypoint_index).copied() else {
            return self.stop(actor, NavigationFrame::Arrived);
        };
        let next = (
            approach(actor.x, waypoint.0, u16::from(actor.speed) * 2),
            approach(actor.y, waypoint.1, u16::from(actor.speed)),
        );
        if !passability.is_source_route_step_passable(
            map_name,
            (actor.x, actor.y),
            next,
            waypoint,
            actor.flying,
        ) {
            return self.stop(actor, NavigationFrame::Blocked);
        }
        if reached_waypoint {
            actor.direction = crate::movement::source_direction_from_vector(
                i32::from(waypoint.0) - i32::from(actor.x),
                i32::from(waypoint.1) - i32::from(actor.y),
            );
        }
        actor.x = next.0;
        actor.y = next.1;
        self.expected = *actor;
        NavigationFrame::Moved
    }

    /// The route wanted from the waypoint this actor walks to, for a
    /// destination that has changed.
    pub(super) fn next_question(&self) -> Option<RouteQuestion> {
        let to = self.pending_destination?;
        Some(RouteQuestion {
            map: self.map_name.clone(),
            from: *self.waypoints.get(self.waypoint_index)?,
            to,
            over_low: self.expected.flying,
        })
    }

    fn stop(&mut self, actor: &mut NpcNavigationState, result: NavigationFrame) -> NavigationFrame {
        actor.state = EntityState::Stand;
        self.expected = *actor;
        self.terminal = Some(result);
        result
    }
}
