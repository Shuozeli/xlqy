//! Task log entries of the world snapshot (`S2cTaskSnapshot`).

/// The task-log id of a picked 每日任务 or a commission starts with this.
pub const COMMISSION_TASK_PREFIX: &str = "activity:commission/";

/// Whether the server lets this task go. The goals of the day and of the week
/// run by themselves, so no window offers 放弃 for them.
pub fn can_give_up(task_id: &str) -> bool {
    !task_id.starts_with("activity:") || task_id.starts_with(COMMISSION_TASK_PREFIX)
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct QuestObj {
    pub kind: String,
    pub target: String,
    pub progress: i64,
    pub required: i64,
    pub complete: bool,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct QuestReward {
    pub exp: i64,
    pub gold: i64,
    pub items: Vec<(String, i64)>,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Quest {
    pub id: String,
    pub revision: u64,
    pub step: i32,
    pub title: String,
    pub status: String,
    pub text: String,
    pub description: String,
    pub reward_text: String,
    pub category: String,
    pub npc: String,
    pub reward: QuestReward,
    pub objectives: Vec<QuestObj>,
    /// 活动任务: accepted at the 活动大使 (no source 任务记录 entry).
    pub activity: bool,
    /// Map of a 活动任务's objectives (location hint); empty otherwise.
    pub location: String,
    /// Source `[层次]` parent nodes of the task-log tree (TaskLog.cpp:175-186).
    pub hierarchy: Vec<String>,
    /// Source `时间` steps: seconds left when the snapshot was taken
    /// (`剩余时间：N 秒`, TaskLog.cpp:281-300); `None` for untimed steps.
    pub timer_remaining_seconds: Option<i64>,
}
