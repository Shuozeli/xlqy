//! The list, stable names, Chinese titles, the console/text parser and the dock origin
//! of [`WindowId`].

use super::WindowId;

impl WindowId {
    pub const ALL: [Self; 27] = [
        Self::Character,
        Self::Inventory,
        Self::Skill,
        Self::Task,
        Self::TaskQuery,
        Self::Nearby,
        Self::UserData,
        Self::LifeSkill,
        Self::Storage,
        Self::NpcSearch,
        Self::Shop,
        Self::VendingSeller,
        Self::VendingBuyer,
        Self::VendingMessages,
        Self::Trade,
        Self::Team,
        Self::Friend,
        Self::Guild,
        Self::Assistant,
        Self::TopTen,
        Self::System,
        Self::PlayerLog,
        Self::ActivityHub,
        Self::Mailbox,
        Self::DailyPanel,
        Self::Feedback,
        Self::Chat,
    ];

    pub fn name(self) -> &'static str {
        match self {
            WindowId::Character => "Character",
            WindowId::Inventory => "Inventory",
            WindowId::Skill => "Skill",
            WindowId::Task => "Task",
            WindowId::TaskQuery => "TaskQuery",
            WindowId::Nearby => "Nearby",
            WindowId::UserData => "UserData",
            WindowId::LifeSkill => "LifeSkill",
            WindowId::Storage => "Storage",
            WindowId::NpcSearch => "NpcSearch",
            WindowId::Shop => "Shop",
            WindowId::VendingSeller => "VendingSeller",
            WindowId::VendingBuyer => "VendingBuyer",
            WindowId::VendingMessages => "VendingMessages",
            WindowId::Trade => "Trade",
            WindowId::Team => "Team",
            WindowId::Friend => "Friend",
            WindowId::Guild => "Guild",
            WindowId::Assistant => "Assistant",
            WindowId::TopTen => "TopTen",
            WindowId::System => "System",
            WindowId::PlayerLog => "PlayerLog",
            WindowId::ActivityHub => "ActivityHub",
            WindowId::Mailbox => "Mailbox",
            WindowId::DailyPanel => "DailyPanel",
            WindowId::Feedback => "Feedback",
            WindowId::Chat => "Chat",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            WindowId::Character => "角色",
            WindowId::Inventory => "背包",
            WindowId::Skill => crate::tr!("法术技能"),
            WindowId::Task => "任务",
            WindowId::TaskQuery => "任务查询",
            WindowId::Nearby => "周围玩家",
            WindowId::UserData => "用户资料",
            WindowId::LifeSkill => "生活技能",
            WindowId::Storage => "珍藏阁",
            WindowId::NpcSearch => "NPC查询",
            WindowId::Shop => "商城",
            WindowId::VendingSeller => "我的商店",
            WindowId::VendingBuyer => "玩家商店",
            WindowId::VendingMessages => "摆摊留言",
            WindowId::Trade => "交易",
            WindowId::Team => "组队",
            WindowId::Friend => "好友",
            WindowId::Guild => "帮派",
            WindowId::Assistant => "仙侣助手",
            WindowId::TopTen => "仙侣风云榜",
            WindowId::System => "系统",
            WindowId::PlayerLog => "日志",
            WindowId::ActivityHub => crate::tr!("日常活动"),
            WindowId::Mailbox => crate::tr!("邮箱"),
            WindowId::DailyPanel => crate::tr!("每日日常"),
            WindowId::Feedback => crate::tr!("问题反馈"),
            WindowId::Chat => crate::tr!("聊天"),
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "Character" | "角色" => WindowId::Character,
            "Inventory" | "背包" => WindowId::Inventory,
            "Skill" | "技能" => WindowId::Skill,
            "Task" | "任务" => WindowId::Task,
            "TaskQuery" | "任务查询" => WindowId::TaskQuery,
            "Nearby" | "周围玩家" => WindowId::Nearby,
            "UserData" | "用户资料" => WindowId::UserData,
            "LifeSkill" | "生活技能" => WindowId::LifeSkill,
            "Storage" | "珍藏阁" | "仓库" => WindowId::Storage,
            "NpcSearch" | "NPC查询" => WindowId::NpcSearch,
            "Shop" | "商城" => WindowId::Shop,
            "VendingSeller" | "我的商店" | "摆摊" => WindowId::VendingSeller,
            "VendingBuyer" | "玩家商店" => WindowId::VendingBuyer,
            "VendingMessages" | "摆摊留言" => WindowId::VendingMessages,
            "Trade" | "交易" => WindowId::Trade,
            "Team" | "组队" => WindowId::Team,
            "Friend" | "好友" => WindowId::Friend,
            "Guild" | "帮派" => WindowId::Guild,
            "Assistant" | "仙侣助手" => WindowId::Assistant,
            "System" | "系统" => WindowId::System,
            "TopTen" | "仙侣风云榜" => WindowId::TopTen,
            "PlayerLog" | "日志" => WindowId::PlayerLog,
            "ActivityHub" => WindowId::ActivityHub,
            "Mailbox" => WindowId::Mailbox,
            "DailyPanel" => WindowId::DailyPanel,
            "Feedback" => WindowId::Feedback,
            "Chat" => WindowId::Chat,
            _ => return None,
        })
    }

    /// Source `m_X, m_Y` of windows managed by the original `m_UiList`
    /// replacement rule (`KmUiList::Hide(X, Y)`): opening one hides the
    /// others at the same origin. `None` windows (separate tool windows,
    /// popups and the ones the web client keeps independent today) never
    /// take part in replacement.
    pub const fn replacement_origin(self) -> Option<(i16, i16)> {
        match self {
            Self::Character
            | Self::LifeSkill
            | Self::Task
            | Self::Trade
            | Self::Storage
            | Self::Shop
            | Self::VendingSeller
            | Self::VendingBuyer => Some((0, 18)),
            Self::Inventory
            | Self::Skill
            | Self::TaskQuery
            | Self::Nearby
            | Self::Team
            | Self::System
            | Self::NpcSearch => Some((490, 18)),
            Self::Guild => Some((150, 50)),
            Self::UserData
            | Self::VendingMessages
            | Self::Friend
            | Self::Assistant
            | Self::TopTen
            | Self::PlayerLog
            | Self::ActivityHub
            | Self::Mailbox
            | Self::DailyPanel
            | Self::Feedback
            | Self::Chat => None,
        }
    }
}
