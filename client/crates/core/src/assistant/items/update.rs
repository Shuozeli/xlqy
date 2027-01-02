use super::{
    projection::{current, definition},
    ItemContainer, ItemListEvent, ItemListModel, ItemOperation,
};
use crate::{ServerAction, WorldSnapshot};

pub fn update_items(
    model: &mut ItemListModel,
    world: &WorldSnapshot,
    event: ItemListEvent,
) -> Vec<ServerAction> {
    model.feedback.clear();
    match event {
        ItemListEvent::SelectShop(shop) => {
            model.selected_shop = shop;
            return vec![ServerAction::OpenAssistantShop(shop)];
        }
        ItemListEvent::Container(container) => {
            model.container = container;
            model.selected = None;
        }
        ItemListEvent::Select(selection) => {
            model.selected = (selection.container == model.container && current(world, &selection))
                .then_some(selection);
        }
        ItemListEvent::Activate {
            operation,
            expected,
        } => {
            if model.container != ItemContainer::Bag
                || model.selected.as_ref() != Some(&expected)
                || expected.container != ItemContainer::Bag
                || !current(world, &expected)
            {
                model.selected = None;
                model.feedback = crate::tr!("物品列表已变化，请重新选择").into();
                return Vec::new();
            }
            let (Ok(bag_slot), Ok(quantity)) = (
                u16::try_from(expected.item.i),
                u16::try_from(expected.item.qty),
            ) else {
                model.feedback = crate::tr!("物品位置或数量无效").into();
                return Vec::new();
            };
            if quantity == 0 {
                return Vec::new();
            }
            if operation == ItemOperation::Sell {
                // KmShop::SaleItem (Shop.cpp:218-227) refuses with a message box.
                let refusal = if expected.item.bound
                    || definition(world, &expected.item).is_some_and(|def| def.cannot_player_sell)
                {
                    Some(crate::tr!("此物品不可出售！"))
                } else if world.map_pk_mode != 0 {
                    Some(crate::tr!("回城后才能出售！"))
                } else {
                    None
                };
                if let Some(refusal) = refusal {
                    model.notice = Some(refusal.into());
                    return Vec::new();
                }
            }
            // Ordinary server item use/sale keeps cooldown, restrictions and outcomes authoritative.
            // Refreshing the source list clears selection after invoking either callback.
            model.selected = None;
            return vec![ServerAction::InventoryItem {
                operation,
                bag_slot,
                quantity,
            }];
        }
    }
    Vec::new()
}
