//! Source server throttle shared by team invitations and applications.

use std::time::{Duration, Instant};

use xlqy3_shared::models::PlayerState;

pub(crate) const SOURCE_TEAM_REQUEST_COOLDOWN: Duration = Duration::from_secs(60);

/// Mirror `InviteJoinTeam` / `ApplyJoinTeam` in the selected source server.
///
/// The original has a slightly surprising boundary: changing to a new target
/// only records `m_PetName`; the next request to that same target arms the
/// sixty-second `m_Timer`. Therefore the first two consecutive requests are
/// accepted and the third is rejected until the exact deadline.
pub(crate) fn allow(player: &mut PlayerState, target: &str, now: Instant) -> bool {
    if player.conn.last_team_request_target == target {
        if player
            .conn
            .team_request_cooldown_until
            .is_some_and(|deadline| now < deadline)
        {
            return false;
        }
        player.conn.team_request_cooldown_until = Some(now + SOURCE_TEAM_REQUEST_COOLDOWN);
    }
    player.conn.last_team_request_target.clear();
    player.conn.last_team_request_target.push_str(target);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_target_allows_two_requests_then_blocks_until_exact_deadline() {
        // Arrange
        let mut player = PlayerState::default();
        let started = Instant::now();

        // Act
        let first = allow(&mut player, "队长甲", started);
        let second = allow(&mut player, "队长甲", started);
        let before_deadline = allow(
            &mut player,
            "队长甲",
            started + SOURCE_TEAM_REQUEST_COOLDOWN - Duration::from_nanos(1),
        );
        let at_deadline = allow(
            &mut player,
            "队长甲",
            started + SOURCE_TEAM_REQUEST_COOLDOWN,
        );

        // Assert
        assert!(first);
        assert!(second);
        assert!(!before_deadline);
        assert!(at_deadline);
    }

    #[test]
    fn changing_target_matches_source_shared_scratch_identity() {
        // Arrange
        let mut player = PlayerState::default();
        let now = Instant::now();
        assert!(allow(&mut player, "队长甲", now));
        assert!(allow(&mut player, "队长甲", now));

        // Act
        let changed_target = allow(&mut player, "队长乙", now);
        let returned_target = allow(&mut player, "队长甲", now);
        let repeated_return = allow(&mut player, "队长甲", now);

        // Assert
        assert!(changed_target);
        assert!(returned_target);
        assert!(!repeated_return);
    }
}
