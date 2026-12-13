use crate::MapNpcPlacement;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskPageModel {
    pub list_revision: u64,
    pub current_map: String,
    pub available: Option<NpcCatalogue>,
    pub listed: Option<NpcCatalogue>,
    pub selected: Option<String>,
    pub feedback: String,
    /// The newest 挂机 status from the server (answers and pushes): 每日任务,
    /// 离线挂机 and today's 循环任务 count, shown by the 活动 hub.
    pub afk: Option<crate::afk::AfkStatus>,
    /// A 每日任务 command waits for its status.
    pub afk_pending: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NpcCatalogue {
    pub map: String,
    pub rows: Vec<MapNpcPlacement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskPageEvent {
    Refresh,
    Select {
        map: String,
        name: String,
    },
    Navigate {
        map: String,
        name: String,
    },
    /// An `S2cAfkStatus` frame arrived.
    AfkStatus(Box<crate::afk::AfkStatus>),
}
