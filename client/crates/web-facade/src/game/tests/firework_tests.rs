//! The text page has no effect layer: an exchange firework (`AddEffect`
//! `效果/烟花/*`) is a notice.

use super::{in_world, notices};
use crate::testing::actor_effect;

#[test]
fn own_exchange_firework_is_one_notice_despite_the_broadcast_copy() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let frame = actor_effect("cast-1", "entity/player/网页角色", "效果/烟花/007");

    // Act
    client.on_message(&frame);
    client.on_message(&frame);

    // Assert
    assert_eq!(notices(&client), ["烟花绽放"]);
}

#[test]
fn nearby_player_firework_names_that_player() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.on_message(&actor_effect(
        "cast-2",
        "entity/player/旁人",
        "效果/烟花/004",
    ));

    // Assert
    assert_eq!(notices(&client), ["旁人的烟花绽放"]);
}

#[test]
fn other_actor_effects_are_not_fireworks() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.on_message(&actor_effect(
        "cast-3",
        "entity/player/网页角色",
        "效果/升级/001",
    ));

    // Assert
    assert!(notices(&client).is_empty());
}
