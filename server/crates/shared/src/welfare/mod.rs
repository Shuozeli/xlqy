//! 福利 (rewards core): the per-character durable state of 活跃度, 签到, the
//! weekly 元宝 counter and the 满级经验转元神 remainder, plus the
//! `welfare.fbs` frames.
//!
//! The state is versioned durable storage inside the player save
//! ([`WelfareState::schema_version`], unknown versions fail closed in the
//! server's save decoder). Rules (points, chests, rewards) live in the server's
//! `rewards` module; this crate only owns the data and the wire format.
pub mod codec;
mod state;

pub use codec::{
    AchievementStatus, CalendarEventStatus, ChestStatus, PointSource, SeasonLevelStatus,
    SignMilestoneStatus, TrialInfoStatus, WeeklyChestStatus, WelfareAction, WelfareResult,
    WelfareStatus,
};
pub use state::{RewardGrant, WelfareState, EXP_PER_NUMEN, SCHEMA_VERSION};

#[cfg(test)]
mod tests;
