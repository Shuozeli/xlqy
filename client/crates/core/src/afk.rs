//! 挂机: the server's 每日任务 / 材料收购 / 离线挂机 status as a client model. The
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
    /// 每日任务 (`index` of [`DailyTasks::tasks`]).
    ChooseDaily,
    DropDaily,
    DeliverDaily,
    /// 自选奖励 `option`; `index` 0 = 杀怪, 1 = 材料.
    PickDailyReward,
    /// 材料收购 row `index`; `option` 1 = the pet material.
    SellMaterial,
}

impl AfkAction {
    pub fn wire_value(self) -> u8 {
        match self {
            Self::Status => 0,
            Self::SetOffline => 4,
            Self::ChooseDaily => 5,
            Self::DropDaily => 6,
            Self::DeliverDaily => 7,
            Self::PickDailyReward => 8,
            Self::SellMaterial => 9,
        }
    }
}

/// One `C2sAfkRequest`; `offline_enabled` is read only for `SetOffline`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AfkRequest {
    pub action: AfkAction,
    pub offline_enabled: bool,
    /// 每日任务 commands: what they act on, and the [`DailyTasks::revision`]
    /// the player saw (a stale one is refused, so a resend charges once).
    pub index: u8,
    pub option: u8,
    pub revision: u32,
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
            ..Self::default()
        }
    }
}

/// `AfkResult` wire values.
pub const RESULT_OK: u8 = 1;
pub const RESULT_REJECTED: u8 = 2;

/// `AfkCommission.kind`: 0 = kill, 1 = gather.
pub const COMMISSION_GATHER: u8 = 1;

/// One 每日委托 row (a server without [`AfkStatus::daily`]).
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

/// Where a material comes from: nodes or monsters of one map. Names are
/// the Chinese identity names, like everything in [`DailyTasks`] except the
/// reward texts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaterialSource {
    pub map: String,
    pub from: Vec<String>,
}

/// One of today's 每日任务 options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DailyTask {
    /// Hand in `target` (else: kill it).
    pub deliver: bool,
    pub target: String,
    pub map: String,
    pub required: u16,
    pub chosen: bool,
    pub progress: u16,
    pub completed: bool,
    /// 挖矿 / 采集 / 剥取 (empty for 杀怪).
    pub skill: String,
    pub sources: Vec<MaterialSource>,
}

/// One material of today's 材料收购.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaterialPurchase {
    pub material: String,
    pub skill: String,
    pub rank: u8,
    pub count: u16,
    pub sources: Vec<MaterialSource>,
    pub reward: String,
    /// Pet material to take instead (empty: no choice).
    pub pet_reward: String,
}

/// 每日任务 and 材料收购.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DailyTasks {
    pub revision: u32,
    /// Empty while the old 每日委托 of the update day still run.
    pub tasks: Vec<DailyTask>,
    /// How many of `tasks` may be picked.
    pub picks: u8,
    pub reward: String,
    pub points: u16,
    /// Finished 杀怪 / 材料 tasks whose 自选奖励 is still to be picked.
    pub kill_picks: u16,
    pub deliver_picks: u16,
    pub kill_choices: Vec<String>,
    pub deliver_choices: Vec<String>,
    pub purchases_left: u8,
    pub purchases: Vec<MaterialPurchase>,
    /// Days with every task finished, and the days a trade needs (0: none).
    pub finished_days: u16,
    pub trade_days: u16,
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
    /// `None` from a server older than 每日任务 v2.
    pub daily: Option<DailyTasks>,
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
