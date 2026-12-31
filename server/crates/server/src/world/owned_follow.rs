//! Close follow for owned pets and summons.
//!
//! The owner asked (2026-12-11) that a pet which is not fighting stay right
//! beside its owner wherever the owner goes, instead of waiting until the
//! owner is far away. This is a deliberate deviation from the original
//! `KmNpc::ProcessAI` TYPE_PET/TYPE_SMN rule, which only ran toward the owner
//! (to a random point within 64 x 32 of it, once a second) when the owner was
//! more than 400 x 300 away, and flew to the owner beyond 800 x 600.
//!
//! The decision runs on the 40 ms movement frame, for maps with players
//! only, and does work only when the owner's reported position or run changes.
//! The slot is the original `FlyToSpc` landing beside a point (one 64 x 32
//! cell to the side, snapped to a cell centre) for the owner's heading. The
//! server learns a running owner's position once per waypoint, so the point is
//! up to two cells ahead of it, never past the run's destination: the
//! companion starts with its owner, always has a route in hand when the next
//! waypoint report comes in, and ends beside the destination. A still owner
//! leaves the slot, and so the companion, still and silent. Combat
//! ([`super::companion_fight`]), the owner's Shift orders and the one-second
//! owned-AI pass keep their own rules.
use super::{
    chase_npc_to_position,
    npc_navigation::{motion_stopped, NoWay},
    npc_view, MapInstance, SOURCE_OWNED_FOLLOW_X, SOURCE_OWNED_FOLLOW_Y,
};
use crate::passability::PassabilityMap;
use std::collections::HashMap;
use xlqy3_shared::models::{EntityKind, EntityState, MotionStopReason, NpcInstance, S2cMsg};

/// `KmNpc::FlyToSpc` side offsets by owner direction (`0=south`, clockwise).
const SOURCE_SIDE_OFFSETS: [(i32, i32); 8] = [
    (64, 0),
    (64, 32),
    (0, 32),
    (-64, 23),
    (-64, 0),
    (-64, 32),
    (0, -32),
    (-64, -32),
];

/// The other sides to try when the preferred side is a wall, nearest first.
const SIDE_FALLBACK_ORDER: [u8; 8] = [0, 1, 7, 2, 6, 3, 5, 4];

/// A follower already this close to its slot is settled there.
pub(crate) const FOLLOW_SETTLE_X: u16 = 32;
pub(crate) const FOLLOW_SETTLE_Y: u16 = 16;

/// How many cells ahead of a running owner's last reported position to walk.
const LOOKAHEAD_CELLS: i32 = 2;
/// Extra speed per this much distance to the slot beyond the first: a detour
/// or a turn is made up instead of kept as a lasting gap.
const CATCH_UP_X: u16 = 160;
const CATCH_UP_Y: u16 = 80;
/// Most extra speed while catching up.
const CATCH_UP_MAX: u16 = 2;

/// What the follow pass needs of an owner on the map.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FollowOwner {
    pub x: u16,
    pub y: u16,
    /// The owner's facing, used until the owner first moves.
    pub direction: u8,
    /// Where a running owner is heading.
    pub dest: Option<(u16, u16)>,
    /// The owner's authoritative speed (mounts and speed effects included).
    pub speed: u8,
}

/// Per-follower memory.
#[derive(Debug, Clone)]
pub(in crate::world) struct OwnedFollow {
    template_id: String,
    /// The template speed before following changed it to the owner's.
    base_speed: u8,
    owner_at: (u16, u16),
    owner_dest: Option<(u16, u16)>,
    heading: u8,
    /// The slot the follower was last sent to or settled at; `None` while
    /// fighting, so the end of a fight sends it back.
    slot: Option<(u16, u16)>,
    /// The owner moved or changed its run since `slot` was chosen.
    stale: bool,
    /// A Shift order moved it; it stays there until the owner moves.
    parked: bool,
    /// The owner has just given a Shift order; until this time (Unix ms) its
    /// route may still be on the way from a worker.
    order_until_ms: u64,
    /// Its fight ([`super::companion_fight`]).
    pub(in crate::world) fight: super::companion_fight::CompanionFight,
}

impl OwnedFollow {
    fn new(npc: &NpcInstance, owner: &FollowOwner) -> Self {
        Self {
            template_id: npc.template.template_id.clone(),
            base_speed: npc.template.speed,
            owner_at: (owner.x, owner.y),
            owner_dest: owner.dest,
            heading: owner.direction % 8,
            slot: None,
            stale: true,
            parked: false,
            order_until_ms: 0,
            fight: Default::default(),
        }
    }

    pub(in crate::world) fn awaits_order(&self, now_ms: u64) -> bool {
        now_ms < self.order_until_ms
    }
}

/// Longer than any worker may take for the tries of one order.
const ORDER_WAIT_MS: u64 = 10_000;

/// One cell (or what is left) from the owner toward its destination.
fn run_step(owner: &FollowOwner) -> Option<(i32, i32)> {
    let dest = owner.dest?;
    let dx = i32::from(dest.0) - i32::from(owner.x);
    let dy = i32::from(dest.1) - i32::from(owner.y);
    (dx.abs() >= 32 || dy.abs() >= 16).then(|| (dx.clamp(-64, 64), dy.clamp(-32, 32)))
}

/// The point the slot lies beside: ahead of a running owner, as far as the
/// line is clear; otherwise the owner itself.
fn anchor(map_name: &str, owner: &FollowOwner, passability: &PassabilityMap) -> (u16, u16) {
    let here = (owner.x, owner.y);
    let (Some((step_x, step_y)), Some(dest)) = (run_step(owner), owner.dest) else {
        return here;
    };
    let toward = |from: u16, step: i32, dest: u16| {
        let next = i32::from(from) + step;
        let dest = i32::from(dest);
        let next = if step >= 0 {
            next.min(dest)
        } else {
            next.max(dest)
        };
        u16::try_from(next).unwrap_or(from)
    };
    (1..=LOOKAHEAD_CELLS)
        .rev()
        .map(|cells| {
            (
                toward(here.0, step_x * cells, dest.0),
                toward(here.1, step_y * cells, dest.1),
            )
        })
        .find(|ahead| clear_line(map_name, here, *ahead, passability))
        .unwrap_or(here)
}

/// No wall between two nearby points. Low obstacles count as clear: a mounted
/// owner may stand on one.
fn clear_line(
    map_name: &str,
    from: (u16, u16),
    to: (u16, u16),
    passability: &PassabilityMap,
) -> bool {
    passability.is_segment_passable(map_name, from.0, from.1, to.0, to.1, true)
}

fn snapped_side(owner_x: u16, owner_y: u16, direction: u8) -> Option<(u16, u16)> {
    let (offset_x, offset_y) = SOURCE_SIDE_OFFSETS[usize::from(direction % 8)];
    let raw_x = i32::from(owner_x) + offset_x;
    let raw_y = i32::from(owner_y) + offset_y;
    if raw_x < 0 || raw_y < 0 {
        return None;
    }
    let x = u16::try_from(raw_x - raw_x % 64 + 32).ok()?;
    let y = u16::try_from(raw_y - raw_y % 32 + 16).ok()?;
    Some((x, y))
}

/// The follow slot beside an owner walking with `heading`: the `FlyToSpc`
/// cell for that heading, or the nearest other side when it is a wall or
/// behind one.
/// Only cheap single-cell checks; never a whole-map search.
pub(crate) fn follow_slot(
    map_name: &str,
    owner_x: u16,
    owner_y: u16,
    heading: u8,
    flying: bool,
    passability: &PassabilityMap,
) -> Option<(u16, u16)> {
    SIDE_FALLBACK_ORDER.iter().find_map(|step| {
        snapped_side(owner_x, owner_y, heading.wrapping_add(*step) % 8).filter(|&(x, y)| {
            passability.is_passable(map_name, x, y, flying)
                && clear_line(map_name, (owner_x, owner_y), (x, y), passability)
        })
    })
}

fn land(npc: &mut NpcInstance, (x, y): (u16, u16)) {
    npc.x = x;
    npc.y = y;
    npc.home_x = x;
    npc.home_y = y;
    npc.state = EntityState::Stand;
}

impl MapInstance {
    /// One 40 ms follow decision for every owned pet and summon whose owner
    /// is on this map. Routes start only when a follower's slot changes.
    pub(in crate::world) fn follow_owners(
        &mut self,
        owners: &HashMap<&str, FollowOwner>,
        passability: &PassabilityMap,
    ) {
        let mut owned = 0_usize;
        let mut routes = Vec::new();
        let mut changed = Vec::new();
        let mut warped = Vec::new();
        for npc in &mut self.npcs {
            if !matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
                || npc.owner_name.is_empty()
            {
                continue;
            }
            owned += 1;
            let Some(owner) = owners.get(npc.owner_name.as_str()) else {
                continue;
            };
            let follow = match self.owned_follow.get_mut(&npc.id) {
                Some(follow) if follow.template_id == npc.template.template_id => follow,
                _ => {
                    self.owned_follow
                        .insert(npc.id.clone(), OwnedFollow::new(npc, owner));
                    self.owned_follow.get_mut(&npc.id).expect("just inserted")
                }
            };
            let moved = (owner.x, owner.y) != follow.owner_at;
            if moved || owner.dest != follow.owner_dest {
                if let Some((dx, dy)) = run_step(owner) {
                    follow.heading = crate::movement::source_direction_from_vector(dx, dy);
                } else if moved && owner.dest.is_none() {
                    follow.heading = crate::movement::source_direction_from_vector(
                        i32::from(owner.x) - i32::from(follow.owner_at.0),
                        i32::from(owner.y) - i32::from(follow.owner_at.1),
                    );
                }
                follow.owner_at = (owner.x, owner.y);
                follow.owner_dest = owner.dest;
                follow.stale = true;
                follow.parked &= !moved;
            }
            if npc.hp <= 0 || npc.state == EntityState::Dead || follow.base_speed == 0 {
                follow.slot = None;
                continue;
            }
            let route = self.npc_routes.get(&npc.id);
            if !npc.owned_target_id.is_empty()
                || matches!(npc.state, EntityState::Attack | EntityState::Magic)
            {
                // Fighting: the owned-AI pass owns it, at its own speed once
                // any follow run has ended.
                follow.slot = None;
                if route.is_none() && npc.template.speed != follow.base_speed {
                    npc.template_mut().speed = follow.base_speed;
                    changed.push(npc_view(npc));
                }
                continue;
            }
            if route.is_some_and(|motion| motion.is_manual())
                || self.motion_time_ms < follow.order_until_ms
            {
                follow.parked = true;
                follow.slot = None;
                continue;
            }
            if follow.parked {
                continue;
            }
            // Frozen or stunned: send it again once it can move.
            if npc.effects.timers[crate::effects::TIMER_FIXUP] > 0
                || npc.effects.timers[crate::effects::TIMER_FAINT] > 0
            {
                follow.slot = None;
                continue;
            }
            let left_behind = npc.x.abs_diff(owner.x) > SOURCE_OWNED_FOLLOW_X
                || npc.y.abs_diff(owner.y) > SOURCE_OWNED_FOLLOW_Y;
            if !follow.stale && follow.slot.is_some() && !left_behind {
                continue;
            }
            follow.stale = false;
            let beside = if left_behind {
                (owner.x, owner.y)
            } else {
                anchor(&self.name, owner, passability)
            };
            let Some(slot) = follow_slot(
                &self.name,
                beside.0,
                beside.1,
                follow.heading,
                npc.template.flying,
                passability,
            ) else {
                continue;
            };
            if left_behind {
                // A teleport or a wall left it behind: land beside the owner.
                land(npc, slot);
                follow.slot = Some(slot);
                warped.push(npc.id.clone());
                continue;
            }
            if follow.slot == Some(slot) {
                continue;
            }
            follow.slot = Some(slot);
            if route.is_none()
                && npc.x.abs_diff(slot.0) <= FOLLOW_SETTLE_X
                && npc.y.abs_diff(slot.1) <= FOLLOW_SETTLE_Y
            {
                continue;
            }
            // Walk at the owner's pace (a mount included), so it neither
            // falls behind nor runs ahead and stops; a little faster only to
            // close a gap.
            let gap = (npc.x.abs_diff(slot.0) / CATCH_UP_X)
                .max(npc.y.abs_diff(slot.1) / CATCH_UP_Y)
                .min(CATCH_UP_MAX) as u8;
            let speed = owner
                .speed
                .saturating_add(gap)
                .clamp(1, crate::movement::SOURCE_MAX_SPEED);
            if npc.template.speed != speed {
                npc.template_mut().speed = speed;
            }
            match chase_npc_to_position(npc, &self.name, slot.0, slot.1, 0, 0, None) {
                // No way there on foot (the owner jumped or rode over it):
                // it lands there too.
                Some(route) => routes.push(route.or(NoWay::Land(slot))),
                None => {
                    land(npc, slot);
                    warped.push(npc.id.clone());
                }
            }
        }
        if self.owned_follow.len() > owned {
            let npcs = &self.npcs;
            self.owned_follow
                .retain(|id, _| npcs.iter().any(|npc| npc.id == *id));
        }
        for id in warped {
            self.publish_landed(&id);
        }
        for view in changed {
            self.broadcast(S2cMsg::NpcChanged { npc: view });
        }
        self.want_routes(routes, passability);
    }

    /// Tell everyone that the companion was put somewhere else.
    fn publish_landed(&mut self, id: &str) {
        let Some(npc) = self.npcs.iter().find(|npc| npc.id == id) else {
            return;
        };
        if let Some(motion) = self.npc_routes.remove(id) {
            self.broadcast(motion_stopped(
                &motion,
                npc,
                self.motion_time_ms,
                MotionStopReason::ActorStateChanged,
            ));
        }
        self.broadcast(S2cMsg::NpcChanged { npc: npc_view(npc) });
    }

    /// There is no way to `slot` on foot: the companion lands there.
    pub(in crate::world) fn land_beside_owner(&mut self, id: &str, slot: (u16, u16)) {
        if let Some(npc) = self.npcs.iter_mut().find(|npc| npc.id == id) {
            land(npc, slot);
            self.publish_landed(id);
        }
    }

    /// Follow nobody while the order's route is being planned.
    pub(in crate::world) fn order_waits_for_route(&mut self, id: &str) {
        if let Some(follow) = self.owned_follow.get_mut(id) {
            follow.order_until_ms = self.motion_time_ms.saturating_add(ORDER_WAIT_MS);
        }
    }

    pub(in crate::world) fn order_has_answer(&mut self, id: &str) {
        if let Some(follow) = self.owned_follow.get_mut(id) {
            if std::mem::take(&mut follow.order_until_ms) > 0 {
                follow.parked = false;
            }
        }
    }

    /// The companion did not set out: decide again in the next follow pass.
    pub(in crate::world) fn forget_follow_slot(&mut self, id: &str) {
        if let Some(follow) = self.owned_follow.get_mut(id) {
            follow.slot = None;
        }
    }
}

#[cfg(test)]
#[path = "owned_follow_tests.rs"]
mod tests;
