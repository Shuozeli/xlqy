use crate::{MapNpcPlacement, UiEvent};

/// One clickable task NPC on the current map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskNpcLink {
    pub name: String,
    /// World pixels, the `AutoFindNpc` destination.
    pub x: i32,
    pub y: i32,
    /// Source display cell: `X / 128`, `Y / 64`.
    pub source_x: i32,
    pub source_y: i32,
}

impl TaskNpcLink {
    /// Source `OnTextClick`: `SearchNpc(name)` then `AutoMove`.
    pub fn event(&self) -> UiEvent {
        UiEvent::AutoFindNpc {
            name: self.name.clone(),
            x: self.x,
            y: self.y,
        }
    }
}

/// Source `KmTaskLog::AddNpc` / `ShowIntro`: a step NPC becomes
/// `<HL=0>Name</HL>[X/128,Y/64]` only when the current map's `.npc` table has
/// a placement with exactly that name; other names stay plain text. Every
/// behaviour qualifies (the source scans the whole table) and the first
/// placement wins.
///
/// A step with several NPCs (`NpcNum` > 1) arrives joined with `、`; the
/// source loops `Npc1..NpcN` and emits one link line per placed name.
pub fn project_task_npc_links(npc: &str, placements: &[MapNpcPlacement]) -> Vec<TaskNpcLink> {
    npc.split(NPC_NAME_SEPARATOR)
        .filter_map(|name| project_one(name, placements))
        .collect()
}

/// Separator of the wire's joined `npc_names`.
pub const NPC_NAME_SEPARATOR: char = '、';

fn project_one(name: &str, placements: &[MapNpcPlacement]) -> Option<TaskNpcLink> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    placements
        .iter()
        .find(|placement| placement.name == name && placement.x >= 0 && placement.y >= 0)
        .map(|placement| TaskNpcLink {
            name: placement.name.clone(),
            x: placement.x,
            y: placement.y,
            source_x: placement.x / 128,
            source_y: placement.y / 64,
        })
}
