//! 挂机 batch 3 (design `docs/design/afk-quest-reward-design.md` §3.2-3.3,
//! §3.7): the per-character durable state of 每日委托 and 离线挂机结算, plus
//! the `afk.fbs` frames. 仙侣助手 任务挂机 was removed on 2026-11-23; afk
//! schema 3 drops its saved settings.
//!
//! The state is versioned durable storage inside the player save
//! ([`AfkState::schema_version`]; unknown versions fail closed in the
//! server's save decoder). Rules live in the server's `afk` module; this crate
//! only owns the data and the wire format.
pub mod codec;
mod daily;
mod state;

pub use codec::{AfkAction, AfkRequest, AfkResult, AfkStatus, CommissionView};
pub use daily::{
    DailyKind, DailyTask, DailyTaskView, DailyTasks, DailyTasksView, MaterialSourceView,
    PurchaseView, DAILY_OPTIONS, DAILY_PICKS, DAILY_REWARD_CHOICES,
};
pub use state::{
    ActivityTask, AfkState, Commission, CommissionKind, HourlyRate, OfflineReport, OfflineState,
    RateSample, ACTIVITY_TASK_LIMIT, COMMISSIONS_PER_DAY, RATE_SAMPLE_DAYS, REPORT_ITEM_LIMIT,
    SAMPLE_ITEM_LIMIT, SCHEMA_VERSION, SCHEMA_VERSION_V1, SCHEMA_VERSION_V2,
};

#[cfg(test)]
mod tests;
