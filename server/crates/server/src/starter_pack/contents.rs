//! XLQY 3.0 starter pack constants and Lv50 starter equipment sets (`data/v3/economy.json`).

use xlqy3_shared::models::{Gender, Profession};

/// Practical starter pet granted in the 3.0 starter pack.
pub(crate) const PET: &str = "仙灵兽";
pub(crate) const PET_LEVEL: u8 = 60;
pub(crate) const PET_STARS: u8 = 5;
pub(crate) const PET_FAITH: i32 = 220;

/// Experience pills granted in the 3.0 starter pack (3x reaches 3rd ascension).
#[cfg(test)]
pub(crate) const EXP_PILLS: u16 = 3;

/// Starting single-currency 「钱」 (`10万钱`, non-bound, zero 元宝).
pub(crate) const START_GOLD: u64 = 100_000;
pub(crate) const START_ITEM_GOLD: u64 = 0;

/// Lv50 starter equipment set worn in the 8 standard slots, in slot order
/// (头戴, 佩戴, 戒指, 戒指, 护腕, 衣服, 鞋子, 武器).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProfessionSet {
    pub equipment: [&'static str; 8],
}

pub(crate) fn profession_set(profession: Profession, gender: Gender) -> Option<ProfessionSet> {
    let (male, female) = match profession {
        Profession::Buddhist => (
            ["幽冥头盔", "金刚护腕", "龙麟圣铠", "战神之靴", "闪电刀"],
            ["金莲冠", "幻影手镯", "梦幻之铠", "流云映月靴", "修罗刀"],
        ),
        Profession::Scholar => (
            ["八星冠", "疾电护手", "曜日法袍", "噬魂靴", "佛法之杖"],
            ["金凤钗", "闪烁手镯", "万象法袍", "青芒鳞靴", "轮回法杖"],
        ),
        Profession::Taoist => (
            ["天命道冠", "仙云护腕", "真武道袍", "追风靴", "幽冥剑"],
            ["凤羽钗", "平静手镯", "粉彩蝶衣", "朝霞映日靴", "天雷剑"],
        ),
        Profession::None => return None,
    };
    let ([hat, bracer, clothes, shoes, weapon], adornment, ring) = match gender {
        Gender::Male => (male, "苍山点翠", "启缘银戒"),
        Gender::Female => (female, "五色项链", "缘启银戒"),
    };
    Some(ProfessionSet {
        equipment: [hat, adornment, ring, ring, bracer, clothes, shoes, weapon],
    })
}
