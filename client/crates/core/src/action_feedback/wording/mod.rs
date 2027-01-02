//! Chinese presentation of server rejection and system reason codes.
//!
//! The server keeps stable, language-neutral reason codes on the wire. The
//! client owns their presentation and uses the original game's wording
//! wherever the source had an equivalent message (see
//! `docs/system-message-wording.md` for the per-reason citations).
//!
//! Translation never changes whether an action succeeded. Unknown English
//! codes are presented with a generic Chinese fallback; the raw code stays in
//! the action result itself, which the UI trace keeps for debugging.

mod combat;
mod commerce;
mod crafting;
mod items;
mod numeric;
mod skills;
mod world;

/// Generic presentation for a reason the client does not know yet.
pub const UNKNOWN_REASON_MESSAGE: &str = "操作未成功";

/// Presentation for an empty reason.
pub const EMPTY_REASON_MESSAGE: &str = "操作未成功，请检查条件后重试";

/// Known exact reason codes, looked up domain by domain.
pub(crate) fn exact(reason: &str) -> Option<&'static str> {
    combat::lookup(reason)
        .or_else(|| skills::lookup(reason))
        .or_else(|| items::lookup(reason))
        .or_else(|| commerce::lookup(reason))
        .or_else(|| crafting::lookup(reason))
        .or_else(|| world::lookup(reason))
}

/// Chinese text for a server reason. Server reasons that are already written
/// in Chinese (guild, treasure, marriage, ...) are shown unchanged.
pub fn message(reason: &str) -> String {
    let reason = reason.trim();
    if reason.is_empty() {
        return crate::i18n::tr_ui(EMPTY_REASON_MESSAGE).into();
    }
    if let Some(text) = exact(reason) {
        return text.into();
    }
    if let Some(text) = numeric::format(reason) {
        return text;
    }
    // English sessions receive server text already localized at the send
    // boundary ("Not enough stamina."): a sentence, never a reason code
    // (codes have no spaces).
    if crate::i18n::ui_locale() != crate::i18n::Locale::ZhCn && reason.contains(' ') {
        return reason.to_owned();
    }
    if looks_untranslated(reason) {
        return crate::i18n::tr_ui(UNKNOWN_REASON_MESSAGE).into();
    }
    reason.to_owned()
}

/// A reason is treated as an untranslated (English) code when it contains an
/// ASCII word of four or more letters. Short ASCII tokens such as `PK`, `NPC`
/// or `F1` legitimately appear inside original Chinese messages.
fn looks_untranslated(reason: &str) -> bool {
    let mut run = 0usize;
    for ch in reason.chars() {
        if ch.is_ascii_alphabetic() {
            run += 1;
            if run >= 4 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// Rejections whose Chinese explanation the server always sends separately as
/// a system chat line (revive failures, exile item use). Projecting them again
/// would print the same failure twice.
pub(crate) fn paired_with_server_chat(reason: &str) -> bool {
    matches!(
        reason.trim(),
        // GameMain.cpp:3047-3052 drops these pickups without a message.
        "pickup-not-found"
            | "pickup-out-of-range"
            | "not-enough-gold"
            | "missing-pill"
            | "arena-limit"
            | "other-player-only"
            | "invalid-method"
            | "punished"
            // These handlers always send an explicit Chinese S2cMsg::Chat refusal
            // alongside the rejected ActionResult.
            | "on-sale"
            | "no-batch-space"
            | "stale-selection"
            | "invalid-store-batch"
            | "insufficient-repair-materials"
            // RepairItem (GameMain.cpp:13114 / 13138) is silent when the
            // gold for one item is short.
            | "repair-insufficient-gold"
    )
}
