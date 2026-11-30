//! HUD 活动 shortcuts (2026-11-19): a row of buttons beside the minimap that
//! open the 活动大使 menu at one of its pages without walking to the NPC
//! (`WelfareAction::OpenAmbassador`). The server owns every page, rule and
//! check; a shortcut only names the page to open.

#[cfg(test)]
mod tests;

use crate::welfare::WelfareAction;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActivityShortcut {
    /// 活动: the 活动大使 main menu.
    Main,
    /// 每日: 今日日常.
    Daily,
    /// 福利: 活跃度与福利 (chests, 签到).
    Welfare,
    /// 周常: 本周周常 (周活跃 chests, this week's 通天塔).
    Weekly,
    /// 副本: 进入通天塔 (enter, 扫荡).
    Dungeon,
    /// 日历: 活动日历.
    Calendar,
}

impl ActivityShortcut {
    /// On-screen order, top to bottom.
    pub const ALL: [Self; 6] = [
        Self::Main,
        Self::Daily,
        Self::Welfare,
        Self::Weekly,
        Self::Dungeon,
        Self::Calendar,
    ];

    /// The server's page id (a 活动大使 main-menu choice id, or `main`).
    pub fn page(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Daily => "daily",
            Self::Welfare => "welfare",
            Self::Weekly => "weekly",
            Self::Dungeon => "tower",
            Self::Calendar => "calendar",
        }
    }

    /// Stable semantic id suffix for traces and tests.
    pub fn id(self) -> &'static str {
        match self {
            Self::Main => "activity",
            Self::Daily => "daily",
            Self::Welfare => "welfare",
            Self::Weekly => "weekly",
            Self::Dungeon => "dungeon",
            Self::Calendar => "calendar",
        }
    }

    /// Short button label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Main => crate::tr!("活动"),
            Self::Daily => crate::tr!("每日"),
            Self::Welfare => crate::tr!("福利"),
            Self::Weekly => crate::tr!("周常"),
            Self::Dungeon => crate::tr!("副本"),
            Self::Calendar => crate::tr!("日历"),
        }
    }

    /// Hover hint: the 活动大使 page the button opens.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Main => crate::tr!("活动大使：全部活动"),
            Self::Daily => crate::tr!("今日日常"),
            Self::Welfare => crate::tr!("活跃度与福利"),
            Self::Weekly => crate::tr!("本周周常"),
            Self::Dungeon => crate::tr!("进入通天塔"),
            Self::Calendar => crate::tr!("活动日历"),
        }
    }

    /// The request the button sends.
    pub fn request(self) -> WelfareAction {
        WelfareAction::OpenAmbassador(self.page().to_owned())
    }
}
