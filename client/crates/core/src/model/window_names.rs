//! Stable names, Chinese titles and the console/text parser of [`WindowId`].

use super::WindowId;

impl WindowId {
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
            _ => return None,
        })
    }
}
