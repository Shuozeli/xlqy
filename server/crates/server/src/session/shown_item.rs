//! What a player shows with a chat line: the client names only the place,
//! and the server puts in what really lies there.

use xlqy3_shared::models::{ItemSlot, PlayerState};

use crate::world::World;

/// The thing at `place` ("equip:<n>" or "bag:<n>") when
/// `text` names it as "[name]"; a line cut short may have lost the name.
pub(super) fn find(
    _world: &mut World,
    player: &PlayerState,
    place: &str,
    text: &str,
    _now_ms: u64,
) -> Option<ItemSlot> {
    let (container, index) = place.split_once(':')?;
    let index: u64 = index.parse().ok()?;
    let at = usize::try_from(index).ok()?;
    let mut item = match container {
        "equip" => player.inventory.equip.get(at)?.clone()?,
        "bag" => player.inventory.bag.get(at)?.clone()?,
        _ => return None,
    };
    // A price on it is a matter of the stall.
    item.sale_price = 0;
    text.contains(&format!("[{}]", item.name)).then_some(item)
}

#[cfg(test)]
#[path = "shown_item_tests.rs"]
mod tests;
