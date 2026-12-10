use super::super::pose::{execute, PoseRequest, ResultState};
use super::fake::{requesting, FakePort};
use xlqy3_shared::models::{C2sMsg, EntityState};

#[tokio::test]
async fn sit_obeys_original_cloth_boundaries_not_generic_transformation_flag() {
    for (cloth, permitted) in [
        (0, true),
        (255, true),
        (256, false),
        (2047, false),
        (2048, true),
        (u16::MAX, true),
    ] {
        // Arrange
        let mut port = FakePort::default();
        port.player.profile.cloth_appearance = cloth;
        // Act
        let result = execute(&mut port, PoseRequest::Sit).await.unwrap();
        // Assert
        assert_eq!(
            result,
            if permitted {
                ResultState::Confirmed
            } else {
                ResultState::SourceRejected
            }
        );
        assert_eq!(port.commands.len(), usize::from(permitted));
    }
}

#[tokio::test]
async fn sit_rejects_mount_faint_or_nonstanding_pose_without_sending() {
    for case in 0..4 {
        // Arrange
        let mut port = FakePort::default();
        match case {
            0 => port = requesting(PoseRequest::Dismount),
            1 => port.player.effects.timers[crate::effects::TIMER_FAINT] = 1,
            2 => port.player.actor.entity_state = EntityState::Run,
            _ => port.player.actor.entity_state = EntityState::Magic,
        }
        // Act
        let result = execute(&mut port, PoseRequest::Sit).await.unwrap();
        // Assert
        assert_eq!(result, ResultState::SourceRejected);
        assert!(port.commands.is_empty());
    }
}

#[tokio::test]
async fn successful_transport_without_authoritative_change_is_not_confirmation() {
    for request in [PoseRequest::Stand, PoseRequest::Dismount, PoseRequest::Sit] {
        // Arrange
        let mut port = requesting(request);
        port.accept = false;
        // Act
        let result = execute(&mut port, request).await.unwrap();
        // Assert
        assert_eq!(result, ResultState::NotConfirmed);
        assert_eq!(port.commands.len(), 1);
    }
}

#[tokio::test]
async fn death_before_dispatch_prevents_all_pose_requests() {
    for request in [PoseRequest::Stand, PoseRequest::Dismount, PoseRequest::Sit] {
        // Arrange
        let mut port = requesting(request);
        port.player.actor.dead = true;
        // Act
        let result = execute(&mut port, request).await.unwrap();
        // Assert
        assert_eq!(result, ResultState::Dead);
        assert!(port.commands.is_empty());
    }
}

#[tokio::test]
async fn transport_failure_propagates_without_appending_a_fallback_sit() {
    // Arrange
    let mut port = requesting(PoseRequest::Dismount);
    port.fail = true;
    // Act
    let result = execute(&mut port, PoseRequest::Dismount).await;
    // Assert
    assert!(result.is_err());
    assert!(matches!(
        port.commands.as_slice(),
        [C2sMsg::SetMount { mounted: false }]
    ));
    assert!(port.player.is_mounted());
}

#[tokio::test]
async fn confirmed_dismount_does_not_sit_until_the_driver_requests_it() {
    // Arrange
    let mut port = requesting(PoseRequest::Dismount);
    // Act
    let result = execute(&mut port, PoseRequest::Dismount).await.unwrap();
    // Assert
    assert_eq!(result, ResultState::Confirmed);
    assert!(matches!(
        port.commands.as_slice(),
        [C2sMsg::SetMount { mounted: false }]
    ));
    assert_eq!(port.player.actor.entity_state, EntityState::Stand);
}

#[tokio::test]
async fn actor_dying_during_an_accepted_command_is_not_reported_as_ready() {
    // Arrange
    let mut port = FakePort::default();
    port.die = true;
    // Act
    let result = execute(&mut port, PoseRequest::Sit).await.unwrap();
    // Assert
    assert_eq!(result, ResultState::NotConfirmed);
}

#[tokio::test]
async fn already_sitting_does_not_toggle_or_emit_another_sit() {
    // Arrange
    let mut port = FakePort::default();
    port.player.actor.entity_state = EntityState::Sit;
    // Act
    let result = execute(&mut port, PoseRequest::Sit).await.unwrap();
    // Assert
    assert_eq!(result, ResultState::AlreadySatisfied);
    assert!(port.commands.is_empty());
}
