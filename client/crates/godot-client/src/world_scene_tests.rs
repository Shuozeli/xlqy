use std::collections::HashSet;

use super::actor::held_pose_stays;

#[test]
fn a_held_pose_goes_when_its_monster_is_out_of_view() {
    // Arrange
    let visible: HashSet<&str> = ["monster/1"].into();
    let held = ["actor.player.local", "monster/1", "monster/2"];

    // Act
    let kept: Vec<&str> = held
        .into_iter()
        .filter(|key| held_pose_stays(key, &visible))
        .collect();

    // Assert
    assert_eq!(kept, ["actor.player.local", "monster/1"]);
}
