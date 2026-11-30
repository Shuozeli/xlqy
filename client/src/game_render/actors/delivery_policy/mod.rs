/// Decide which remote actor classes justify retaining a complete decoded
/// action atlas. This is intentionally a pure policy so memory-sensitive
/// delivery choices stay independently testable from Bevy rendering.
pub(super) fn uses_full_atlas(kind: &str) -> bool {
    matches!(kind, "enemy" | "pet" | "summon" | "corpse")
}

/// Decide which actor classes can enter the authoritative death lifecycle and
/// therefore benefit from keeping its compatibility frames warm. ACT_ITEM
/// task objects (treasure chests) enter NPC_DIE when opened; only those whose
/// CHR has a distinct `死亡` image carry the action, so others warm nothing.
pub(super) fn prewarms_death_frames(kind: &str) -> bool {
    matches!(kind, "enemy" | "pet" | "summon" | "corpse" | "player" | "task")
}

#[cfg(test)]
mod tests;
