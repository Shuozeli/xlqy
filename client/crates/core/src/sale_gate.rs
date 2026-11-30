//! Source client checks around a sale to an NPC shop (SHOP-07, SHOP-16 /
//! ITEM-09), the 鉴定 / 修理 cursor (SHOP-24) and the trade-gold clamp
//! (SHOP-15), applied where the reducer can see the world.

use crate::event::{ServerAction, TradeIntent, UiEvent};
use crate::model::{Modal, SlotRef, UiModel, WindowId};
use crate::world::WorldSnapshot;

/// Rewrite the reducer's actions once the world is known.
pub(crate) fn after(
    model: &mut UiModel,
    world: &WorldSnapshot,
    item_menu_sale: bool,
    out: &mut [ServerAction],
) {
    // ItemMenu.cpp row 5 calls GpShop->SaleItem: the sale goes to the open
    // NPC shop, not the assistant's city auto-sale path.
    if item_menu_sale {
        if let Some(shop) = world.shop.as_ref() {
            for action in out.iter_mut() {
                to_open_shop_sale(action, shop);
            }
            if let Some(Modal::Confirm { on_ok, .. }) = model.modal.as_mut() {
                to_open_shop_sale(on_ok, shop);
            }
        }
    }
    // Trade.cpp OnInputGoldOk: a value above the carried gold becomes all of it.
    let carried = u64::try_from(world.char.gold.max(0)).unwrap_or(0);
    for action in out.iter_mut() {
        if let ServerAction::Trade(TradeIntent::SetGold { gold }) = action {
            *gold = (*gold).min(carried);
        }
    }
}

fn to_open_shop_sale(action: &mut ServerAction, shop: &crate::ShopSnap) {
    if let ServerAction::InventoryItem {
        operation: crate::assistant::items::ItemOperation::Sell,
        bag_slot,
        quantity,
    } = *action
    {
        *action = ServerAction::SellItem {
            shop_id: shop.shop_id.clone(),
            npc_id: shop.npc_id.clone(),
            bag_slot,
            quantity,
        };
    }
}

/// Source client checks before a sale to an NPC shop. ItemMenu.cpp:98-103:
/// the item menu 出售 row needs the open NPC shop (KmShop, not 藏珍阁).
/// Shop.cpp:218-222: FLAG_SALE or 认主 items are refused locally. The
/// assistant's city auto-sale does not pass through here.
pub(crate) fn refusal(model: &UiModel, ev: &UiEvent, world: &WorldSnapshot) -> Option<String> {
    let bag_slot = match ev {
        UiEvent::ActivateItemMenu(5) => {
            let menu = model.item_menu.as_ref()?;
            let SlotRef::Bag(index) = menu.slot else {
                return None;
            };
            let npc_shop_open = model.is_open(WindowId::Shop)
                && world
                    .shop
                    .as_ref()
                    .is_none_or(|shop| shop.kind == crate::ShopKind::Normal);
            if !npc_shop_open {
                return Some(crate::tr!("商店买卖时才可出售").into());
            }
            i64::try_from(index).ok()?
        }
        UiEvent::ShopSellRequested { bag_slot, .. } => i64::from(*bag_slot),
        _ => return None,
    };
    let item = world.bag.iter().find(|item| item.i == bag_slot)?;
    let not_for_sale = item.bound
        || crate::item_catalogue::definition_by_id(&world.item_defs, &item.definition_id)
            .is_some_and(|definition| definition.cannot_player_sell);
    not_for_sale.then(|| crate::tr!("此物品不可出售！").into())
}

/// Equip.cpp:256-272: the 鉴定 / 修理 cursor sends its command only for a bag
/// or equipment item that needs it; otherwise the click does nothing.
pub(crate) fn shop_service(ev: &UiEvent, world: &WorldSnapshot) -> Option<Vec<ServerAction>> {
    let UiEvent::ApplyShopService {
        service,
        slot,
        shop_id,
        npc_id,
    } = ev
    else {
        return None;
    };
    let (items, index) = match *slot {
        SlotRef::Bag(i) => (&world.bag, i64::from(i)),
        SlotRef::Equip(s) => (&world.equip, i64::from(s.to_idx())),
        _ => return Some(Vec::new()),
    };
    let needed = items
        .iter()
        .find(|item| item.i == index)
        .is_some_and(|item| service.needed_by(item));
    Some(if needed {
        vec![ServerAction::ItemService {
            service: *service,
            container: *slot,
            all_items: false,
            shop_id: shop_id.clone(),
            npc_id: npc_id.clone(),
        }]
    } else {
        Vec::new()
    })
}
