/// A placement baseline may seed movement once or move the player across maps.
/// Ordinary full-world business-state projections deliberately retain the same
/// placement revision: their character position can legitimately trail the
/// owning client's in-flight prediction and interaction intent.
pub fn should_apply_world_snapshot(
    have_position: bool,
    current_map: &str,
    snapshot_map: &str,
    applied_revision: u64,
    snapshot_revision: u64,
) -> bool {
    !have_position || current_map != snapshot_map || applied_revision != snapshot_revision
}

#[cfg(test)]
mod tests {
    use super::should_apply_world_snapshot;

    #[test]
    fn initial_snapshot_seeds_position() {
        assert!(should_apply_world_snapshot(false, "", "杭州城", 0, 1));
    }

    #[test]
    fn an_explicit_new_placement_revision_resynchronizes_the_session() {
        assert!(should_apply_world_snapshot(true, "杭州城", "杭州城", 1, 2));
    }

    #[test]
    fn a_map_change_is_applied_even_without_a_new_revision() {
        assert!(should_apply_world_snapshot(true, "杭州城", "江陵府", 2, 2));
    }

    #[test]
    fn the_same_snapshot_cannot_reapply_as_the_owner_walks_away() {
        assert!(!should_apply_world_snapshot(true, "杭州城", "杭州城", 7, 7));
    }
}
