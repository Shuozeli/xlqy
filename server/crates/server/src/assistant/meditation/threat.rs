#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Threat {
    pub targets_player: bool,
    pub source_class: i32,
    pub x: u16,
    pub y: u16,
}

pub(crate) fn has_chaser(x: u16, y: u16, npcs: &[Threat]) -> bool {
    npcs.iter().any(|npc| {
        npc.targets_player
            && npc.source_class >= 0
            && super::super::source_distance_in_range(x, y, npc.x, npc.y, 800)
    })
}
