/// `m_Delay = 100` source activations of 40 ms (Equip.cpp:662).
pub const SOURCE_ITEM_PREPARATION_MS: u32 = 4_000;

/// Bar identity. The server's attached-effect cast IDs share this prefix.
pub const ITEM_PREPARATION_CAST_ID: &str = "item-prepare";

const ITEM_USE_KIND: u8 = 10;
const ACCEPTED: u8 = 1;
const REJECTED: u8 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemPreparationFeedback {
    Preparing { item_name: String },
    Rejected,
}

/// Project one local ItemUse result into bar feedback.
///
/// Only the server's `item-use-preparing` acceptance starts the bar. The
/// source client lets an accepted completion run the bar to its end, so only
/// a rejection stops it early; a second use attempted during the wait
/// (`item-use-pending`) leaves the running bar alone.
pub fn feedback_from_action(
    kind: u8,
    result: u8,
    reason: &str,
    item_name: &str,
) -> Option<ItemPreparationFeedback> {
    if kind != ITEM_USE_KIND {
        return None;
    }
    match (result, reason) {
        (ACCEPTED, "item-use-preparing") => Some(ItemPreparationFeedback::Preparing {
            item_name: item_name.to_owned(),
        }),
        (REJECTED, "item-use-pending") => None,
        (REJECTED, _) => Some(ItemPreparationFeedback::Rejected),
        _ => None,
    }
}

/// Whether a local typed `Cancelled` presentation interrupts the bar.
pub fn owns_cancellation(active_cast_id: &str, cancelled_cast_id: &str) -> bool {
    active_cast_id == ITEM_PREPARATION_CAST_ID
        && cancelled_cast_id
            .strip_prefix(ITEM_PREPARATION_CAST_ID)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
