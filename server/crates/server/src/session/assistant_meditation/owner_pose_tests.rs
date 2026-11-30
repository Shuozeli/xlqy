use super::OwnerPose;
use xlqy3_shared::models::{C2sMsg, EntityState, PlayerState, S2cMsg};

#[test]
fn refused_sit_never_confirms_an_unobserved_pose() {
    for state in [EntityState::Stand, EntityState::Run, EntityState::Dead] {
        // Arrange
        let player = PlayerState {
            entity_state: state,
            ..Default::default()
        };
        // Act
        let message = OwnerPose::for_command(&C2sMsg::Sit)
            .unwrap()
            .confirmed(&player);
        // Assert
        assert!(message.is_none());
    }
}

#[test]
fn dead_or_moving_player_cannot_publish_a_stale_sit_pose() {
    for (dead, move_running) in [(true, false), (false, true)] {
        // Arrange
        let player = PlayerState {
            dead,
            move_running,
            entity_state: EntityState::Sit,
            ..Default::default()
        };
        // Act
        let message = OwnerPose::for_command(&C2sMsg::Sit)
            .unwrap()
            .confirmed(&player);
        // Assert
        assert!(message.is_none());
    }
}

#[test]
fn stand_confirmation_uses_committed_position_and_facing_not_claimed_coordinates() {
    // Arrange
    let request = C2sMsg::Stand {
        x: 1,
        y: 2,
        direction: 3,
        appearance_action: 0,
        contact_name: String::new(),
    };
    let player = PlayerState {
        name: "动作本人".into(),
        x: 40,
        y: 50,
        move_direction: 7,
        entity_state: EntityState::Stand,
        ..Default::default()
    };
    // Act
    let message = OwnerPose::for_command(&request).unwrap().confirmed(&player);
    // Assert
    assert!(matches!(message, Some(S2cMsg::PlayerStand {
        id, x: 40, y: 50, direction: 7, ..
    }) if id == "entity/player/动作本人"));
}

#[test]
fn mount_command_keeps_its_existing_confirmation_without_extra_pose() {
    // Arrange
    let request = C2sMsg::SetMount { mounted: false };
    // Act
    let pose = OwnerPose::for_command(&request);
    // Assert
    assert!(pose.is_none());
}
