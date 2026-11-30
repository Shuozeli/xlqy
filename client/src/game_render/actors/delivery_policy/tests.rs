use super::{prewarms_death_frames, uses_full_atlas};

#[test]
fn combat_actors_keep_full_atlases_and_death_frames() {
    // Arrange
    let kinds = ["enemy", "pet", "summon", "corpse"];

    // Act
    let decisions = kinds.map(|kind| (uses_full_atlas(kind), prewarms_death_frames(kind)));

    // Assert
    assert!(decisions
        .into_iter()
        .all(|decision| decision == (true, true)));
}

#[test]
fn passive_npcs_stream_frames_without_death_prewarms() {
    // Arrange
    let kind = "npc";

    // Act
    let decision = (uses_full_atlas(kind), prewarms_death_frames(kind));

    // Assert
    assert_eq!(decision, (false, false));
}

#[test]
fn remote_players_stream_composited_frames_but_keep_death_ready() {
    // Arrange
    let kind = "player";

    // Act
    let decision = (uses_full_atlas(kind), prewarms_death_frames(kind));

    // Assert
    assert_eq!(decision, (false, true));
}

#[test]
fn task_objects_warm_an_opened_chest_death_frame_without_full_atlases() {
    // Arrange: an opened ACT_ITEM chest shows its single 死亡 lid frame.
    let kind = "task";

    // Act
    let decision = (uses_full_atlas(kind), prewarms_death_frames(kind));

    // Assert
    assert_eq!(decision, (false, true));
}
