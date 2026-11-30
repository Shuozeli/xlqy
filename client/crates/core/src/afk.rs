//! 挂机: the server's 每日委托 / 离线挂机 status as a client model. The
//! server owns every rule and number; clients only show the last status and
//! send status/offline requests. `xlqy_wire::afk` converts the `afk.fbs`
//! frames. (仙侣助手 任务挂机 was removed on 2026-11-23; its wire slots are
//! deprecated and never read here.)

/// What a request asks the server to do (`AfkAction` wire values; 1-3 were
/// the removed 任务挂机 actions).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AfkAction {
    #[default]
    Status,
    SetOffline,
}

impl AfkAction {
    pub fn wire_value(self) -> u8 {
        match self {
            Self::Status => 0,
            Self::SetOffline => 4,
        }
    }
}

/// One `C2sAfkRequest`; `offline_enabled` is read only for `SetOffline`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AfkRequest {
    pub action: AfkAction,
    pub offline_enabled: bool,
}

impl AfkRequest {
    pub fn new(action: AfkAction) -> Self {
        Self {
            action,
            ..Self::default()
        }
    }

    pub fn offline(enabled: bool) -> Self {
        Self {
            action: AfkAction::SetOffline,
            offline_enabled: enabled,
        }
    }
}

/// `AfkResult` wire values.
pub const RESULT_OK: u8 = 1;
pub const RESULT_REJECTED: u8 = 2;

/// `AfkCommission.kind`: 0 = kill, 1 = gather.
pub const COMMISSION_GATHER: u8 = 1;

/// One 每日委托 row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AfkCommission {
    pub kind: u8,
    pub target: String,
    pub map: String,
    pub required: u16,
    pub progress: u16,
    pub accepted: bool,
    pub completed: bool,
    pub reward: String,
}

/// Item name and a per-hour (×1000) or absolute count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AfkItemAmount {
    pub name: String,
    pub amount: u32,
}

/// Measured online assistant efficiency (items are per hour × 1000).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AfkRate {
    pub numen_per_hour: u32,
    pub gold_per_hour: u32,
    pub items: Vec<AfkItemAmount>,
    pub sample_days: u8,
}

/// The last 离线挂机 settlement (item amounts are counts).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AfkOfflineReport {
    pub at_unix_ms: u64,
    pub offline_secs: u32,
    pub settled_secs: u32,
    pub free_secs: u32,
    pub extra_secs: u32,
    pub numen: i64,
    pub gold: i64,
    pub items: Vec<AfkItemAmount>,
}

/// One complete `S2cAfkStatus`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AfkStatus {
    /// Wire `AfkResult` (0 = plain status or push).
    pub result: u8,
    pub message: String,
    /// Manual 循环任务 handed in today and the daily cap.
    pub cycle_done_today: u8,
    pub cycle_max: u8,
    pub commission_day: i32,
    pub commissions: Vec<AfkCommission>,
    pub offline_enabled: bool,
    pub offline_rate: AfkRate,
    pub offline_free_left_secs: u32,
    pub offline_extra_available_secs: u32,
    pub offline_percent: u8,
    pub last_report: Option<AfkOfflineReport>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_and_offline_requests_carry_their_wire_values() {
        // Arrange
        let enabled = true;

        // Act
        let offline = AfkRequest::offline(enabled);
        let status = AfkRequest::new(AfkAction::Status);

        // Assert
        assert_eq!(offline.action.wire_value(), 4);
        assert!(offline.offline_enabled);
        assert_eq!(status.action.wire_value(), 0);
        assert!(!status.offline_enabled);
    }
}
