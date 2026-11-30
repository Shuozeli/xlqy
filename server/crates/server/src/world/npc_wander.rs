//! Idle monster wander, the client `KmGame::NpcRandomRun` folded into server
//! authority.
//!
//! Every 4 s each original client walked the map NPC list and, for each NPC
//! within 400x300 of its player that was standing, had no target and was not
//! a talk, item, dig or gather object, rolled `GmRandom(1, 10) == 1`. A hit
//! picked `X + GmRandom(-300, 300)`, `Y + GmRandom(-200, 200)`, snapped it
//! to the 64x32 cell centre, and ran the NPC there when the cell had no
//! obstacle, and the walk stopped at the first NPC that ran (GameClient/Src/GameMain.cpp:3776-3805, called
//! every 100 ticks at 2545). `RecvNpcRun` accepted one such move per player
//! per 4 s (`m_Check[8]`, GameServer/Src/GameMain.cpp:4259-4294). There is no
//! leash: the roll is relative to the NPC's current cell, and aggro/loss rules
//! are unchanged because only target-free NPCs move.
//!
//! The server owns the roll and the route here, so the 4 s per-player rate is
//! kept by calling [`MapInstance::source_npc_random_run`] once per player on
//! the 4 s world boundary.

use super::{chase_npc_to_position, MapInstance};
use crate::passability::PassabilityMap;
use rand::Rng;
use xlqy3_shared::models::{EntityKind, EntityState, MotionPlanSource, NpcInstance};

/// Seconds between source `NpcRandomRun` calls (`m_EventTimer % 100`).
pub(crate) const SOURCE_NPC_RANDOM_RUN_SECONDS: u8 = 4;
const VIEW_X: u16 = 400;
const VIEW_Y: u16 = 300;
const RANGE_X: i32 = 300;
const RANGE_Y: i32 = 200;

/// `NpcRandomRun` eligibility, plus the server's `RecvNpcRun` speed check.
fn eligible(npc: &NpcInstance, player_x: u16, player_y: u16) -> bool {
    npc.owner_name.is_empty()
        && npc.entity_kind == EntityKind::Enemy
        // Source ACT_TALK=0, ACT_ITEM=3, ACT_DIG=4, ACT_GET=5 never wander.
        && !matches!(npc.source_action, 0 | 3 | 4 | 5)
        && npc.state == EntityState::Stand
        && npc.is_alive()
        && npc.target_player.is_empty()
        && npc.template.speed > 0
        && npc.x.abs_diff(player_x) < VIEW_X
        && npc.y.abs_diff(player_y) < VIEW_Y
}

/// The source cell for a roll: `X - X % 64 + 32`, `Y - Y % 32 + 16`, with C
/// truncating remainder semantics. Off-map results are rejected.
pub(crate) fn source_wander_cell(x: u16, y: u16, dx: i32, dy: i32) -> Option<(u16, u16)> {
    let x = i32::from(x) + dx;
    let y = i32::from(y) + dy;
    let x = x - x % 64 + 32;
    let y = y - y % 32 + 16;
    Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
}

impl MapInstance {
    /// One source `NpcRandomRun` call for a player at `(player_x, player_y)`.
    /// Returns the id of the NPC that started to wander, if any.
    pub(crate) fn source_npc_random_run(
        &mut self,
        player_x: u16,
        player_y: u16,
        passability: &PassabilityMap,
        rng: &mut impl Rng,
    ) -> Option<String> {
        let map_name = self.name.clone();
        for index in 0..self.npcs.len() {
            let npc = &self.npcs[index];
            if self.npc_routes.contains_key(&npc.id) || !eligible(npc, player_x, player_y) {
                continue;
            }
            if rng.gen_range(1..=10) != 1 {
                continue;
            }
            let dx = rng.gen_range(-RANGE_X..=RANGE_X);
            let dy = rng.gen_range(-RANGE_Y..=RANGE_Y);
            let Some((x, y)) = source_wander_cell(npc.x, npc.y, dx, dy) else {
                continue;
            };
            if !passability.is_passable(&map_name, x, y, false) {
                continue;
            }
            let npc = &mut self.npcs[index];
            let before = npc.state;
            let Some(route) =
                chase_npc_to_position(npc, &map_name, x, y, passability, 0, 0, None)
            else {
                // No route: the NPC stays where it is, as a failed DoRun did.
                npc.state = before;
                continue;
            };
            let id = npc.id.clone();
            self.install_npc_route_with_source(id.clone(), route, MotionPlanSource::Scripted);
            return Some(id);
        }
        None
    }
}
