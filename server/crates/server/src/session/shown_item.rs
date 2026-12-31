//! What a player shows with a chat line: the client names only the place,
//! and the server puts in what really lies there.

use xlqy3_shared::models::{ItemSlot, PlayerState};

use crate::world::World;

/// The thing at `place` ("equip:<n>", "bag:<n>" or "piece:<item_uid>") when
/// `text` names it as "[name]"; a line cut short may have lost the name.
pub(super) fn find(
    world: &mut World,
    player: &PlayerState,
    place: &str,
    text: &str,
    now_ms: u64,
) -> Option<ItemSlot> {
    let (container, index) = place.split_once(':')?;
    let index: u64 = index.parse().ok()?;
    let at = usize::try_from(index).ok()?;
    let mut item = match container {
        "equip" => player.inventory.equip.get(at)?.clone()?,
        "bag" => player.inventory.bag.get(at)?.clone()?,
        "piece" => {
            let bag = &world.v3.ensure_player_record(player).bag.equip_bag;
            let piece = bag.iter().find(|piece| piece.item_uid == index)?.clone();
            crate::v3_service::ordinary_equipment(&world.data.items, &piece, now_ms)?
        }
        _ => return None,
    };
    // A price on it is a matter of the stall.
    item.sale_price = 0;
    text.contains(&format!("[{}]", item.name)).then_some(item)
}

#[cfg(test)]
#[path = "shown_item_tests.rs"]
mod tests;
