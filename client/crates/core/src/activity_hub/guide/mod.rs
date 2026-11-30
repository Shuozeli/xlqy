//! 「玩法介绍」 tab of the Activity Hub: short player guides written from the
//! server rules they describe (2026-11-22). `docs/gameplay-overview.md` is
//! the survey these pages are written from; it names the server module or
//! declaration behind every number.
//!
//! - [`basics`]: 新手入门, 升级与飞升, 组队与PK (starter pack, stage caps,
//!   ascension, party exp, duel and vendetta rules).
//! - [`daily`]: 日常活动 and 限时活动 (sign-in, 活跃度 chests, commissions,
//!   tower, trials, AFK and the server event schedule).
//! - [`gear`]: 装备增强, 宝石镶嵌, 宝箱与钥匙, 宠物与坐骑.
//!
//! When one of those rules changes, change the text here too.

mod basics;
mod daily;
mod gear;

/// One headed block of a guide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuideSection {
    pub heading: &'static str,
    pub lines: Vec<&'static str>,
}

/// One guide entry, listed on the left of the 玩法介绍 tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuideEntry {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub sections: Vec<GuideSection>,
}

/// Every guide, in display order. 新手入门 comes first.
pub fn guide_entries() -> Vec<GuideEntry> {
    vec![
        basics::start_guide(),
        daily::daily_guide(),
        daily::timed_guide(),
        gear::enhance_guide(),
        gear::inlay_guide(),
        gear::treasure_guide(),
        gear::pet_mount_guide(),
        basics::level_guide(),
        basics::team_pk_guide(),
    ]
}
