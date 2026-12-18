//! XLQY 3.0 starter pack constants (`data/v3/economy.json`).
//!
//! Legacy 2.0 grants (50-tier 仙器 set, maxed 60-tier mount, 1M gold, 100k 元宝,
//! and the 5 legacy teleport scrolls) have been removed.

/// Practical starter pet granted in the 3.0 starter pack.
pub(crate) const PET: &str = "仙灵兽";
pub(crate) const PET_LEVEL: u8 = 60;
pub(crate) const PET_STARS: u8 = 5;
pub(crate) const PET_FAITH: i32 = 220;

/// Experience pills granted in the 3.0 starter pack (3x reaches 3rd ascension).
pub(crate) const EXP_PILLS: u16 = 3;

/// Starting single-currency 「钱」 (`10万钱`, non-bound, zero 元宝).
pub(crate) const START_GOLD: u64 = 100_000;
pub(crate) const START_ITEM_GOLD: u64 = 0;
