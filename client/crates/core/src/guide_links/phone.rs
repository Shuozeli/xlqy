//! The windows of the phone and their topic.

use super::GuideTopic as T;

/// The topic of a phone window (`sheet.<name>`) and the tab open in it.
pub fn topic_of_sheet(sheet: &str, tab: &str) -> Option<T> {
    Some(match (sheet, tab) {
        ("sheet.craft", "enhance") => T::Enhance,
        ("sheet.craft", "inlay") => T::Gems,
        ("sheet.craft", "enchant") => T::Enchant,
        ("sheet.craft", "upgrade") => T::Upgrade,
        ("sheet.craft", "pet") => T::Pets,
        ("sheet.craft", "purify") => T::Refining,
        ("sheet.craft", "alchemy") => T::Alchemy,
        ("sheet.craft", "repair") => T::Repair,
        ("sheet.craft", "make") => T::LifeSkills,
        ("sheet.craft", "recycle") => T::Recycle,
        ("sheet.craft", _) => T::Enhance,
        ("sheet.farm", "sky") => T::SpiritTide,
        ("sheet.farm", "tower") => T::Tower,
        ("sheet.farm", _) => T::Treasure,
        ("sheet.altar", "titles") => T::Titles,
        ("sheet.altar", _) => T::BeastAltar,
        ("sheet.filter" | "sheet.bag", _) => T::Bag,
        ("sheet.character", _) => T::Grades,
        // 生活 stands after the three schools.
        ("sheet.skills", "3") => T::LifeSkills,
        ("sheet.skills", _) => T::Skills,
        ("sheet.tasks", _) => T::Quests,
        ("sheet.assistant", _) => T::Assistant,
        ("sheet.activity", "tasks") => T::DailyTasks,
        ("sheet.activity", "purchase") => T::Purchase,
        ("sheet.activity", "calendar") => T::Calendar,
        ("sheet.activity", "welfare") => T::Activity,
        ("sheet.activity", "weekly") => T::Season,
        ("sheet.activity", "dungeon") => T::Tower,
        ("sheet.activity", _) => T::Daily,
        ("sheet.social", "guild") => T::Guild,
        ("sheet.social", "trade") => T::Trading,
        ("sheet.vending", _) => T::Trading,
        ("sheet.shop", _) => T::Shop,
        ("sheet.mail", _) => T::Mailbox,
        _ => return None,
    })
}
