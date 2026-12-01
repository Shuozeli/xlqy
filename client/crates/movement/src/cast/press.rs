//! The quick-skill press decision (`KmGame::UseQuickSkill`).
//!
//! Source `KmGame::UseQuickSkill` (GameClient GameMain.cpp:2279-2315) casts
//! only from NPC_STAND. While NPC_RUN it shortens the path to end at its
//! next point (`m_Path.m_Length = m_Index + 1`) and casts nothing; in any
//! other state (jump, magic) the press is ignored. `KmSpc::UseSkill`
//! (blade2 KmSpc.cpp:195-338) also refuses while NPC_MAGIC or while the
//! skill cools down, and `KmNpc::DoMagic` (KmNpc.cpp:371-413) faces the aim
//! point as it enters NPC_MAGIC.
//!
//! Sending a cast while the local Run continued made the server stand the
//! hero at its last accepted checkpoint and drop every later position, so
//! the hero ran on to the confirmation leash and froze there, out of step
//! with the server. The remake keeps one deliberate difference: a cast may
//! interrupt the server's repeating basic attack (the server owns that).

use crate::Walker;

/// What a press does locally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickSkillPress {
    /// Send the cast; `predict` starts the local 法术 opening.
    Cast { predict: bool },
    /// NPC_RUN: the Run ends at its next path point and nothing is sent now.
    /// The source (desktop) press ends there; a client whose policy is
    /// [`RunningPress::AutoCast`] keeps the cast and sends it once the hero
    /// stands (one press).
    StopThenCast,
    /// Not NPC_STAND (jump, magic): nothing happens.
    Ignored,
}

/// What a press while running does after the stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunningPress {
    /// Source rule: the first press only stops; a second press casts.
    #[default]
    Source,
    /// Mobile rule (owner decision 2026-11-29): one press stops, then casts.
    AutoCast,
}

/// The local state a quick-skill press is decided from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuickSkillState {
    pub running: bool,
    pub jumping: bool,
    pub casting: bool,
    pub server_route: bool,
    pub mounted: bool,
    pub cooling: bool,
    pub swinging: bool,
}

impl QuickSkillState {
    /// The walker's part of the state; `mounted`, `cooling` and `casting`
    /// come from the world and the client's cast lifecycle.
    pub fn of(walker: &Walker, mounted: bool, cooling: bool, casting: bool) -> Self {
        Self {
            running: walker.is_running(),
            jumping: walker.jump.is_some(),
            casting,
            server_route: walker.server_motion.is_some(),
            mounted,
            cooling,
            swinging: !walker.act.is_empty(),
        }
    }
}

pub fn decide(state: QuickSkillState) -> QuickSkillPress {
    if state.jumping || state.casting {
        return QuickSkillPress::Ignored;
    }
    // A server-owned (assistant/script) route is the server's to stop.
    if state.running && !state.server_route {
        return QuickSkillPress::StopThenCast;
    }
    QuickSkillPress::Cast {
        predict: !state.running && !state.mounted && !state.cooling && !state.swinging,
    }
}

/// Source `m_Path.m_Length = m_Index + 1`: keep the current path point as
/// the last one, so the Run stands there.
pub fn stop_at_next_point(walker: &mut Walker) {
    walker.waypoints.clear();
    walker.pending_source_destination = None;
    walker.pending = None;
    walker.pending_target = None;
    walker.pending_unrouted = false;
    if walker.target.is_none() {
        // Still waiting for its path: the Run never left this point.
        walker.path_waiting = false;
        walker.route_destination = None;
        walker.route_request = None;
    }
}
