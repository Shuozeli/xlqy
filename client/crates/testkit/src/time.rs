//! Strong time types used by semantic test plans.

use std::{fmt, ops::Add, time::Duration};

/// One absolute point on the controlled simulation/render timeline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LogicalTime(Duration);

impl LogicalTime {
    /// The start of a scenario's logical clock segment.
    pub const ZERO: Self = Self(Duration::ZERO);

    /// Returns the time as milliseconds.
    pub fn as_millis(self) -> u128 {
        self.0.as_millis()
    }

    /// Returns the underlying duration.
    pub const fn duration(self) -> Duration {
        self.0
    }
}

/// A duration which advances controlled gameplay/render time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LogicalDelta(Duration);

impl LogicalDelta {
    /// Returns whether this delta advances no logical time.
    pub const fn is_zero(self) -> bool {
        self.0.is_zero()
    }

    /// Returns the delta as milliseconds.
    pub fn as_millis(self) -> u128 {
        self.0.as_millis()
    }

    /// Returns the underlying duration.
    pub const fn duration(self) -> Duration {
        self.0
    }
}

/// A wall-clock bound for network, browser, or asset adapter work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WallTimeout(Duration);

impl WallTimeout {
    /// Returns whether the timeout permits no wait.
    pub const fn is_zero(self) -> bool {
        self.0.is_zero()
    }

    /// Returns the underlying duration.
    pub const fn duration(self) -> Duration {
        self.0
    }
}

impl Add<LogicalDelta> for LogicalTime {
    type Output = Self;

    fn add(self, rhs: LogicalDelta) -> Self::Output {
        Self(self.0.saturating_add(rhs.0))
    }
}

impl fmt::Display for LogicalTime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}ms", self.as_millis())
    }
}

impl fmt::Display for LogicalDelta {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}ms", self.as_millis())
    }
}

/// Constructs an absolute logical timestamp.
pub const fn logical_time_ms(milliseconds: u64) -> LogicalTime {
    LogicalTime(Duration::from_millis(milliseconds))
}

/// Constructs a logical-time delta.
pub const fn logical_ms(milliseconds: u64) -> LogicalDelta {
    LogicalDelta(Duration::from_millis(milliseconds))
}

/// Constructs a logical-time delta in seconds.
pub const fn logical_secs(seconds: u64) -> LogicalDelta {
    LogicalDelta(Duration::from_secs(seconds))
}

/// Constructs a wall-clock timeout in seconds.
pub const fn wall_timeout_secs(seconds: u64) -> WallTimeout {
    WallTimeout(Duration::from_secs(seconds))
}

/// Logical and wall time cannot be mixed.
///
/// ```compile_fail
/// use xlqy_testkit::{logical_time_ms, wall_timeout_secs};
/// let _invalid = logical_time_ms(80) + wall_timeout_secs(1);
/// ```
pub struct TimeTypeSafetyExample;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_time_adds_only_logical_delta() {
        assert_eq!((logical_time_ms(80) + logical_ms(160)).as_millis(), 240);
    }

    #[test]
    fn time_display_is_stable_for_plan_reports() {
        assert_eq!(logical_time_ms(240).to_string(), "240ms");
        assert_eq!(logical_ms(10).to_string(), "10ms");
    }
}
