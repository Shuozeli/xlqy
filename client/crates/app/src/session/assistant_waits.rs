//! The waiting notices of the 仙侣助手 window: one place for every change
//! of it that needs the server's answer, on every client. Controls that only
//! change the window itself (pages, lists, scrolling) have none.

use super::AssistantAsked;
use crate::waiting::{WaitFor, WaitNote, WaitStage, Waiting};

/// What of the assistant waits for the server.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AssistantPending {
    /// The start or stop the server has not confirmed.
    pub run: AssistantAsked,
    /// 应用设置 or an imported settings file.
    pub saving: bool,
    /// The window reads its settings from the server.
    pub loading: bool,
    pub statistics: StatisticsChange,
}

impl AssistantAsked {
    /// What is being done, empty for nothing.
    pub fn doing(self) -> &'static str {
        match self {
            Self::Nothing => "",
            Self::Start => xlqy_core::tr!("正在开始…"),
            Self::Stop => xlqy_core::tr!("正在停止…"),
        }
    }
}

/// The change of the 统计 page that waits.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StatisticsChange {
    #[default]
    None,
    Clear,
    Import,
}

/// The notices to show now.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct AssistantNotes {
    pub run: Option<WaitNote>,
    pub saving: Option<WaitNote>,
    pub loading: Option<WaitNote>,
    pub statistics: Option<WaitNote>,
}

impl AssistantNotes {
    /// The settings are covered while a save is on its way, not longer than
    /// the network counts as slow.
    pub fn veil(&self) -> Option<WaitNote> {
        self.saving.filter(|note| note.stage == WaitStage::Answering)
    }

    /// The line that says why it takes so long.
    pub fn line(&self) -> Option<WaitNote> {
        [self.saving, self.run, self.statistics, self.loading]
            .into_iter()
            .flatten()
            .find(|note| note.stage != WaitStage::Answering)
    }
}

/// Follows the requests of the assistant window; see [`Waiting`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssistantWaits {
    run: Waiting,
    saving: Waiting,
    loading: Waiting,
    statistics: Waiting,
}

impl AssistantWaits {
    /// Nothing waits.
    pub const fn new() -> Self {
        Self {
            run: Waiting::new(),
            saving: Waiting::new(),
            loading: Waiting::new(),
            statistics: Waiting::new(),
        }
    }

    /// Every frame: the notices for what is `pending` now.
    pub fn follow(
        &mut self,
        pending: AssistantPending,
        reconnecting: bool,
        now_ms: u64,
    ) -> AssistantNotes {
        let once = |doing| WaitFor { doing, sent_again: false };
        let again = |doing| WaitFor { doing, sent_again: true };
        let run = match pending.run {
            AssistantAsked::Nothing => None,
            AssistantAsked::Start => Some(once(pending.run.doing())),
            AssistantAsked::Stop => Some(again(pending.run.doing())),
        };
        let statistics = match pending.statistics {
            StatisticsChange::None => None,
            StatisticsChange::Clear => Some(once(xlqy_core::tr!("正在重置…"))),
            StatisticsChange::Import => Some(once(xlqy_core::tr!("正在导入…"))),
        };
        let saving = pending.saving.then(|| again(xlqy_core::tr!("正在保存…")));
        let loading = pending.loading.then(|| once(xlqy_core::tr!("正在读取…")));
        AssistantNotes {
            run: self.run.follow(run, reconnecting, now_ms),
            saving: self.saving.follow(saving, reconnecting, now_ms),
            loading: self.loading.follow(loading, reconnecting, now_ms),
            statistics: self.statistics.follow(statistics, reconnecting, now_ms),
        }
    }
}
