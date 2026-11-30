//! Intentional fix: item follow-up scripts also see the quick-item bar.
//!
//! Many selected item scripts (`\Task\物品\土地卷轴.txt`, 土地符, 华中土地符,
//! 通灵传送符, 易名丹, 转职丹, ...) call `UseItem(0)`, open a client choice, and
//! hand the answer to a `\Task\特殊道具\*.txt` server script which re-checks the
//! item with `GetItem(name, 1, $tmp)` and then `TakeItem(name, 1)`.
//!
//! The original host resolves both through `TMainForm::FindCarryItem`
//! (GameServer GameMain.cpp:19621), which walks `KsSpc::m_CarryItem` (the
//! backpack) only and never `KsSpc::m_QuickItem` (the quick-item bar, KsSpc.h
//! :140). An item used from the quick bar therefore reached the follow-up and
//! failed with "没有土地卷轴" (or never got consumed). This is a source bug the
//! remake deliberately fixes.
//!
//! The fix is scoped to the exact stack the player used: when the session was
//! started from a quick-bar slot, `GetItem`/`TakeItem` for that same item name
//! resolve to that slot first; every other lookup keeps the backpack-only
//! source behaviour, so ordinary NPC quests cannot start counting quick-bar
//! items.

use super::{same_task_item_identity, ItemContainer, PlayerState, TaskItemUseContext};

/// The quick-bar slot the selected item was used from, when it still holds
/// that same stack under `name` with at least `minimum` unexpired units.
pub(super) fn quick_origin_slot(
    player: &PlayerState,
    origin: Option<&TaskItemUseContext>,
    name: &str,
    minimum: u64,
    today: i32,
) -> Option<usize> {
    let origin = origin.filter(|origin| origin.container == ItemContainer::Quick)?;
    if origin.expected_item.name != name {
        return None;
    }
    let index = usize::from(origin.slot);
    let item = player.inventory.quick.get(index)?.as_ref()?;
    (same_task_item_identity(item, &origin.expected_item)
        && u64::from(item.quantity) >= minimum
        && !crate::inventory::is_expired(item, today))
    .then_some(index)
}
