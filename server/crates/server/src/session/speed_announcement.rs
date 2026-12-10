//! Keep the owner's client on the server's movement speed.
//!
//! Source `RecvSpcRun` refuses any Run whose `Speed` differs from the
//! server's `m_Speed`, so the client must always hold the current value. The
//! Windows server pushes that value with the `速度` command; here the
//! complete `StateUpdate` projection carries it. Many independent paths can
//! change the authoritative speed (mount state, equipment, timed 加速/减速
//! skill states and their expiry, death, transforms), and a path that forgets
//! to send a projection leaves the client claiming a stale speed: every Run is
//! then refused and the local walker rubber-bands. This watch is the single
//! invariant check: after every session event the connection compares the
//! authoritative speed with the last one it announced and pushes a projection
//! on any difference.

use xlqy3_shared::models::PlayerState;

use crate::movement;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SpeedAnnouncement {
    announced: u8,
}

impl SpeedAnnouncement {
    /// The login baseline (`WorldSnapshot` + first `StateUpdate`) already
    /// carried the current speed.
    pub(crate) fn announced(player: &PlayerState) -> Self {
        Self {
            announced: movement::authoritative_speed(player),
        }
    }

    /// Returns `true` once per change, when the owner needs a `StateUpdate`.
    pub(crate) fn observe(&mut self, player: &PlayerState) -> bool {
        let current = movement::authoritative_speed(player);
        if current == self.announced {
            return false;
        }
        self.announced = current;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player_at(speed: u8) -> PlayerState {
        PlayerState {
            derived: xlqy3_shared::models::DerivedStats {
                speed: speed,
                ..Default::default()
            },
            ..PlayerState::default()
        }
    }

    #[test]
    fn unchanged_speed_needs_no_projection() {
        // Arrange
        let player = player_at(4);
        let mut watch = SpeedAnnouncement::announced(&player);

        // Act
        let needs_update = watch.observe(&player);

        // Assert
        assert!(!needs_update);
    }

    #[test]
    fn expired_slow_is_announced_exactly_once() {
        // Arrange: the client last heard the slowed speed 1.
        let mut player = player_at(4);
        player.effects.timers[crate::effects::TIMER_SPEED] = 1;
        player.effects.timers[crate::effects::TIMER_SPEED_TIME] = 3;
        let mut watch = SpeedAnnouncement::announced(&player);
        player.effects.timers[crate::effects::TIMER_SPEED] = 0;
        player.effects.timers[crate::effects::TIMER_SPEED_TIME] = 0;

        // Act
        let first = watch.observe(&player);
        let second = watch.observe(&player);

        // Assert
        assert!(first, "the restored speed 4 must reach the client");
        assert!(!second, "one projection per change");
    }
}
