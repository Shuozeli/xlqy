//! What the starter 新手大礼包 holds for each profession and gender.
//!
//! Equipment is, for every slot in `data/items/equipment_lines.json`, the
//! tier-50 ("50神") member of the best line for that slot, profession and
//! gender (user decision 2026-11-19: every piece is tier 50, clothes and
//! weapon included; they used to be the tier-60 pieces). Every tier-50 piece
//! needs level 50–58, so a 白名 at its level cap of 60 wears all of them
//! (`equipment::validate_equippable`, 强化 0). Where a slot has several lines
//! at that tier the best one is chosen: rings use 启缘银戒/缘启银戒, the line
//! whose tier-50 member has the highest stat total (no tier-50 ring dominates
//! the others: 启缘银戒 trades 1–2 回复/摄取 for far more attack, defence and
//! life); clothes and weapons use the upgradable main line (the identical-stat
//! 天… weapon copies exist only at tier 60). The mount is the maxed 神器 level-60
//! base of the profession's 坐骑升级 line ([`super::mount`], user decision
//! 2026-11-22). `tests.rs` re-derives every choice from the catalogue.

use xlqy3_shared::models::{Gender, Profession};

/// Source pet granted at the user's requested level.
pub(crate) const PET: &str = "雪刃虎";
pub(crate) const PET_LEVEL: u8 = 80;
/// 雪刃虎 stars (强化 / `m_Enchant`): 11 (owner decision 2026-12-12, before
/// the 16 of 2026-12-11 was released; it was 7 since 2026-11-19). Players
/// can still enhance it to the `EnhanceSpcItem` maximum of 16
/// (`SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP`). Existing
/// 雪刃虎 are raised on save load ([`crate::pets::services::raise_snowblade_tigers`]).
/// Stars add no level requirement (XLQY2 rule, owner 2026-12-07), so a
/// level-80 / 220-faith pet (item level 10) is worn from level 10.
pub(crate) const PET_STARS: u8 = 11;
/// `驯兽卷轴`/`五行驯化符` refuse at 220: "宠物忠诚度已经到达上限".
pub(crate) const PET_FAITH: i32 = 220;
/// Experience pills in the pack.
pub(crate) const EXP_PILL: &str = "经验丹";
/// User decision 2026-11-22: exactly 3, the only 经验丹 a new character gets
/// (the 飞升丹 no longer grant any, `task_ir::ascension_exp_pills`). One
/// pill (2,000,000,000 EXP) lifts a level-1 character to each stage cap:
/// 白名 60 (needs 59⁴ = 12,117,361), 一飞 70 (69⁴ = 22,667,121) and 二飞 80
/// (79⁴ × 4 = 155,800,324), so the character reaches 三次飞升丹's level 80.
pub(crate) const EXP_PILLS: u16 = 3;
/// Only the first 飞升丹 (user decision 2026-11-23, POST-06): each pill's
/// script grants the next on success (一→二→三→四, kept on purpose by
/// `task_ir::ascension_exp_pills`), so one 一次飞升丹 completes the chain and
/// no unusable bound spare is left behind.
pub(crate) const ASCENSION_PILL: &str = "一次飞升丹";
/// Teleport scrolls (user 2026-11-19) with their quantities: 土地, 试炼幻境,
/// 七星洞二层 (七星符), 花雨洞二层 (七宝卷轴), 五行山山洞三 (五行卷轴). The
/// other source scripts call UseItem(0), so one of each lasts; `物品\七星符.txt`
/// ends in UseItem(1) and consumes one per trip, so the pack holds one full
/// stack of 10,000 (`ITEM_STACK_LIMIT`, user decision 2026-11-19).
pub(crate) const SCROLLS: [(&str, u16); 5] = [
    ("土地卷轴", 1),
    ("试炼卷轴", 1),
    ("七星符", QI_XING_SCROLLS),
    ("七宝卷轴", 1),
    ("五行卷轴", 1),
];
/// One full stack of 七星符.
pub(crate) const QI_XING_SCROLLS: u16 = xlqy3_shared::models::ITEM_STACK_LIMIT;
/// Starting money for every new character (user 2026-11-19).
pub(crate) const START_GOLD: u64 = 1_000_000;
pub(crate) const START_ITEM_GOLD: u64 = 100_000;

/// Equipment worn in the eight source equipment slots, in slot order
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
