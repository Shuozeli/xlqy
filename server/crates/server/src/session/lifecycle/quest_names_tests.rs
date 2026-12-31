//! A character saved by an earlier version sees the quest names of this one
//! with its first login, not only after the quest goes on.

use super::*;
use crate::task_objectives::TaskObjectiveCatalogue;
use crate::world::World;
use std::collections::HashMap;
use std::path::Path;
use xlqy3_shared::models::TaskCommandKind;

const PROLOGUE: &str = "序言";

fn world() -> World {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    std::sync::Arc::get_mut(&mut world.data).unwrap().task_objectives =
        TaskObjectiveCatalogue::load(&data).unwrap();
    world
}

/// Somebody with the prologue, whose saved record names nobody.
fn saved_before() -> PlayerState {
    let mut player = PlayerState { name: "老玩家".into(), ..Default::default() };
    crate::task_state::offer(&mut player, PROLOGUE, PROLOGUE, false).unwrap();
    let revision = player.task_state.records[PROLOGUE].revision;
    crate::task_state::apply_command(&mut player, PROLOGUE, TaskCommandKind::Accept, revision)
        .unwrap();
    assert!(player.task_state.records[PROLOGUE].npc_names.is_empty());
    player
}

#[test]
fn the_first_quests_after_an_update_name_the_people_to_click() {
    // Arrange
    let world = world();
    let mut player = saved_before();
    let now = world.simulation_clock.now();

    // Act
    restore_player_for_session(&world, &mut player, now);

    // Assert
    assert_eq!(player.task_state.records[PROLOGUE].npc_names, ["韩闯"]);
}
