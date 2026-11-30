use super::*;

#[test]
fn entering_sitting_does_not_send_sit_in_the_same_callback() {
    // Arrange
    let mut observed = actor();
    observed.life.current = 1;
    // Act
    let result = step(State::Normal, &config(), &observed);
    // Assert
    assert_eq!(result.state, State::Sitting);
    assert_eq!(result.triggered_by, Some(Resource::Life));
    assert!(result.commands.is_empty());
}

#[test]
fn unmounted_next_callback_sits_and_only_stands_when_needed() {
    for (pose, expected) in [
        (Pose::Stand, vec![Command::Sit]),
        (Pose::Run, vec![Command::Stand, Command::Sit]),
        (Pose::Other, vec![Command::Stand, Command::Sit]),
    ] {
        // Arrange
        let mut observed = actor();
        observed.life.current = 1;
        observed.pose = pose;
        // Act
        let result = step(State::Sitting, &config(), &observed);
        // Assert
        assert_eq!(result.state, State::Sitting);
        assert_eq!(result.commands, expected);
    }
}

#[test]
fn mounted_actor_requests_dismount_and_avoids_without_pretending_confirmation() {
    // Arrange
    let mut observed = actor();
    observed.mounted = true;
    observed.pose = Pose::Run;
    // Act
    let result = step(State::Sitting, &config(), &observed);
    // Assert
    assert_eq!(result.state, State::Sitting);
    assert_eq!(
        result.commands,
        [
            Command::Stand,
            Command::Dismount,
            Command::RandomMove {
                reuse_destination: false
            }
        ]
    );
    assert!(observed.mounted);
}

#[test]
fn chaser_precedes_full_recovery_and_mount_handling() {
    for pose in [Pose::Stand, Pose::Sit, Pose::Run] {
        // Arrange
        let mut observed = actor();
        observed.chaser_within_800 = true;
        observed.mounted = true;
        observed.pose = pose;
        // Act
        let result = step(State::Sitting, &config(), &observed);
        // Assert
        assert_eq!(result.state, State::Sitting);
        assert_eq!(
            result.commands,
            [Command::RandomMove {
                reuse_destination: pose == Pose::Run
            }]
        );
    }
}

#[test]
fn all_player_pools_must_be_full_even_if_their_trigger_row_is_disabled() {
    for resource in [Resource::Life, Resource::Thew, Resource::Mana] {
        // Arrange
        let mut observed = actor();
        observed.pose = Pose::Sit;
        match resource {
            Resource::Life => observed.life.current = 99,
            Resource::Thew => observed.thew.current = 99,
            _ => observed.mana.current = 99,
        }
        // Act: config switches are checked on entry, not again during OnSiting.
        let result = step(State::Sitting, &Config::default(), &observed);
        // Assert
        assert_eq!(result.state, State::Sitting);
        assert!(result.commands.is_empty());
    }
}

#[test]
fn living_pet_must_recover_but_dead_or_absent_pet_does_not_block_completion() {
    for (current, maximum, finished) in [
        (99, 100, false),
        (100, 100, true),
        (0, 100, true),
        (0, 0, true),
    ] {
        // Arrange
        let mut observed = actor();
        observed.pose = Pose::Sit;
        observed.pet_life = Vitals { current, maximum };
        // Act
        let result = step(State::Sitting, &config(), &observed);
        // Assert
        assert_eq!(
            result.state,
            if finished {
                State::Normal
            } else {
                State::Sitting
            }
        );
        assert!(result.commands.is_empty()); // No forced Stand on completion.
    }
}

#[test]
fn stop_clears_meditation_but_death_pauses_without_issuing_commands() {
    for running in [false, true] {
        // Arrange
        let mut observed = actor();
        observed.running = running;
        observed.dead = true;
        // Act
        let result = step(State::Sitting, &config(), &observed);
        // Assert
        assert_eq!(
            result.state,
            if running {
                State::Sitting
            } else {
                State::Normal
            }
        );
        assert!(result.commands.is_empty());
    }
}
