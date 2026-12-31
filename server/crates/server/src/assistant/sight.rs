//! How far 仙侣助手 sees.
//!
//! It finds its monsters, its loot and what it gathers or catches in the
//! picture around the character and nowhere else: the picture a client draws
//! unless its player chose another 画面缩放, and the same for everybody. What
//! is further away it learns of by walking there (`roaming`). A client is sent
//! more than it draws, so being sent is not enough. Only what it runs from may
//! be further off (`escape`, `meditation`): a danger is not something to go to.
//!
//! The size is read again every few seconds (`data/operations/assistant.json`):
//! a change counts without a restart.

use anyhow::{ensure, Result};
use serde::Deserialize;
use xlqy3_shared::models::PlayerState;

use crate::live_file::LiveRules;
use crate::world::{World, SOURCE_NPC_VIEW_HEIGHT, SOURCE_NPC_VIEW_WIDTH};

const FORMAT: &str = "xlqy-assistant";
const VERSION: u32 = 1;
/// What it is after may go a tenth further before it is lost, so that one at
/// the edge is not dropped and taken again all the time.
const HELD_PERCENT: u32 = 110;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AssistantFile<'a> {
    format: &'a str,
    version: u32,
    sight_x: u16,
    sight_y: u16,
}

/// The distance to either side, and up or down, in pixels of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sight {
    x: u16,
    y: u16,
}

/// Half of 800 x 600 at 70%.
impl Default for Sight {
    fn default() -> Self {
        Self { x: 571, y: 429 }
    }
}

impl LiveRules for Sight {
    const PATH: &'static str = "operations/assistant.json";
    const NAME: &'static str = "assistant's sight";

    fn parse(bytes: &[u8]) -> Result<Self> {
        let file: AssistantFile<'_> = serde_json::from_slice(bytes)?;
        ensure!(
            file.format == FORMAT && file.version == VERSION,
            "unknown format {} {}",
            file.format,
            file.version
        );
        // Less than an attack's reach, and nobody would fight.
        ensure!(
            (400..=SOURCE_NPC_VIEW_WIDTH).contains(&file.sight_x)
                && (300..=SOURCE_NPC_VIEW_HEIGHT).contains(&file.sight_y),
            "sight must be 400 x 300 to {SOURCE_NPC_VIEW_WIDTH} x {SOURCE_NPC_VIEW_HEIGHT}, not {} x {}",
            file.sight_x,
            file.sight_y
        );
        Ok(Self { x: file.sight_x, y: file.sight_y })
    }

    fn install(self, world: &mut World) {
        world.assistant_sight = self;
    }
}

impl Sight {
    pub(crate) fn sees(self, player: &PlayerState, x: u16, y: u16) -> bool {
        player.x.abs_diff(x) <= self.x && player.y.abs_diff(y) <= self.y
    }

    /// Whether what it is after already is still in sight.
    pub(crate) fn holds(self, player: &PlayerState, x: u16, y: u16) -> bool {
        let within = |distance: u16, sight: u16| {
            u32::from(distance) * 100 <= u32::from(sight) * HELD_PERCENT
        };
        within(player.x.abs_diff(x), self.x) && within(player.y.abs_diff(y), self.y)
    }
}

/// Where the actor or item is that the assistant is after, while it is in
/// sight.
pub(crate) fn where_is(world: &World, player: &PlayerState, id: &str) -> Option<(u16, u16)> {
    let map = world.maps.get(&player.map)?;
    let (x, y) = match map.find_npc(id) {
        Some(npc) => (npc.x, npc.y),
        None => {
            let item = map.floor_items.iter().find(|item| item.id == id)?;
            (item.x, item.y)
        }
    };
    (world.assistant_sight.holds(player, x, y)).then_some((x, y))
}

#[cfg(test)]
#[path = "sight_tests.rs"]
mod tests;
