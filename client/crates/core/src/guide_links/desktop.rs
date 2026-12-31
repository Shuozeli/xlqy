//! The tabs of the desktop's windows and their topics. A window without tabs
//! names its topic where it draws its head.

use super::GuideTopic as T;
use crate::activity_hub::ActivityTab;
use crate::daily_panel::DailyTab;
use crate::equipment_workshop::WorkshopTab;

/// 神兵丹器工坊: its tab codes, and the four pages of 装备强化.
pub fn topic_of_workshop(tab: u8, equipment_page: u8) -> T {
    match (tab, equipment_page) {
        (0, _) => T::Refining,
        (1, _) => T::Alchemy,
        (2, _) => T::Repair,
        (4, _) => T::Pets,
        (_, 1) => T::Gems,
        (_, 2) => T::Enchant,
        (_, 3) => T::Upgrade,
        _ => T::Enhance,
    }
}

/// 欧冶子 · 神兵工坊.
pub fn topic_of_forge(tab: WorkshopTab) -> T {
    match tab {
        WorkshopTab::Upgrade => T::Upgrade,
        WorkshopTab::Inlay => T::Gems,
        WorkshopTab::Enhance | WorkshopTab::Forge | WorkshopTab::Refine => T::Enhance,
    }
}

/// 仙途活动.
pub fn topic_of_activity(tab: ActivityTab) -> T {
    match tab {
        ActivityTab::Daily | ActivityTab::Guide => T::Daily,
        ActivityTab::Welfare => T::Activity,
        ActivityTab::Weekly => T::Season,
        ActivityTab::Dungeon => T::Tower,
        ActivityTab::Calendar => T::Calendar,
    }
}

/// 每日日常.
pub fn topic_of_daily(tab: DailyTab) -> T {
    match tab {
        DailyTab::Today | DailyTab::Explain => T::Daily,
        DailyTab::Tasks => T::DailyTasks,
        DailyTab::Purchase => T::Purchase,
        DailyTab::Calendar => T::Calendar,
    }
}
