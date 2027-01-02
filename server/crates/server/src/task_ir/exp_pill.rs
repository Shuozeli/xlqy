//! 经验丹 runtime guards (2,000,000,000 EXP is authored directly in
//! `data/scripts/task/物品/经验丹.xlqy`; user decision 2026-11-18).
//!
//! Levelling stops at the stage cap (`formulas::add_exp`, same decision). A
//! 经验丹 used at the cap or at 三飞及以上 would add nothing, so it is refused
//! and kept instead of being consumed.

#[cfg(test)]
pub(crate) const EXP_PILL_SCRIPT: &str = r"task\物品\经验丹.txt";
/// Experience one 经验丹 grants (authored in `经验丹.xlqy`).
#[cfg(test)]
pub(crate) const EXP_PILL_EXP: i64 = 2_000_000_000;

/// The item that runs `经验丹.xlqy`.
pub(crate) const EXP_PILL_ITEM: &str = "经验丹";
pub(crate) const AT_CAP_REASON: &str = "level-cap";
pub(crate) const AT_CAP_MESSAGE: &str = "已经达到当前等级上限，经验丹无法使用";
pub(crate) const ASCENSION_LIMIT_REASON: &str = "ascension-limit";
pub(crate) const ASCENSION_LIMIT_MESSAGE: &str = xlqy3_shared::tr!("三飞及以上无法使用经验丹");

/// Whether a 经验丹 use must be refused (and the pill kept), returning
/// `(reason, user_message)` for either the 三飞及以上 cap or the stage level cap.
pub(crate) fn refusal(
    player: &xlqy3_shared::models::PlayerState,
    intent: &crate::inventory::ItemScriptUse,
) -> Option<(&'static str, &'static str)> {
    if intent.selected_item.name != EXP_PILL_ITEM {
        return None;
    }
    if matches!(
        player.asc_class,
        xlqy3_shared::models::AscClass::Third
            | xlqy3_shared::models::AscClass::Fourth
            | xlqy3_shared::models::AscClass::Fifth
    ) {
        return Some((ASCENSION_LIMIT_REASON, ASCENSION_LIMIT_MESSAGE));
    }
    if player.level >= xlqy3_shared::formulas::source_top_level(player.asc_class) {
        return Some((AT_CAP_REASON, AT_CAP_MESSAGE));
    }
    None
}

/// Whether a 经验丹 use must be refused (and the pill kept) because the
/// character already stands at its stage cap.
#[cfg(test)]
pub(crate) fn refused_at_cap(
    player: &xlqy3_shared::models::PlayerState,
    intent: &crate::inventory::ItemScriptUse,
) -> bool {
    intent.selected_item.name == EXP_PILL_ITEM
        && player.level >= xlqy3_shared::formulas::source_top_level(player.asc_class)
}
