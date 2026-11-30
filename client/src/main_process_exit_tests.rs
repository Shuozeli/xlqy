use super::*;
use std::process::{ExitCode, Termination};

#[test]
fn bevy_failure_is_a_failed_native_process_status() {
    // Arrange
    let failed = AppExit::error();

    // Act
    let process_status = failed.report();

    // Assert
    assert_eq!(process_status, ExitCode::FAILURE);
}

#[test]
fn bevy_success_is_a_successful_native_process_status() {
    // Arrange
    let completed = AppExit::Success;

    // Act
    let process_status = completed.report();

    // Assert
    assert_eq!(process_status, ExitCode::SUCCESS);
}
