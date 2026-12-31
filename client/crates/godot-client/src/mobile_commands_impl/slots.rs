//! Free places for an item that moves.

use crate::{ui, Actions};

pub(super) fn first_free_bag_slot(world: &ui::WorldSnapshot) -> Option<u32> {
    let used: std::collections::HashSet<i64> = world
        .bag
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| it.i)
        .collect();
    (0..ui::BAG_SLOT_COUNT).find(|idx| !used.contains(&i64::from(*idx)))
}

pub(super) fn first_free_sale_slot(world: &ui::WorldSnapshot) -> Option<u32> {
    let used: std::collections::HashSet<i64> = world
        .sale
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| it.i)
        .collect();
    (0..64u32).find(|idx| !used.contains(&i64::from(*idx)))
}

pub(super) fn first_free_trade_slot(world: &ui::WorldSnapshot) -> Option<u8> {
    let used: std::collections::HashSet<i64> = world
        .trade
        .mine
        .items
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| it.i)
        .collect();
    (0..24u8).find(|idx| !used.contains(&i64::from(*idx)))
}

pub(super) fn push_move_item(actions: &mut Actions, from: ui::SlotRef, to: ui::SlotRef) {
    if let Ok(cmd) = xlqy_app::ClientCommand::try_from(ui::ServerAction::MoveItem { from, to }) {
        actions.push_typed(cmd);
    }
}
