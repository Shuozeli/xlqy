//! Source client pre-checks for the item menu 命名 / 认主 rows (ITEM-16) and
//! the stall purchase (SHOP-19), applied where the reducer can see the world.

use crate::event::{ServerAction, UiEvent};
use crate::model::{Modal, SlotRef, UiModel};
use crate::world::{ItemInstance, WorldSnapshot};

/// BuyItem.cpp:104-108 refuses stall purchases below this level.
const SOURCE_STALL_BUY_LEVEL: i64 = 10;

/// A refusal shown before the reducer runs.
pub(crate) fn refusal(model: &UiModel, ev: &UiEvent, world: &WorldSnapshot) -> Option<String> {
    match ev {
        // Equip.cpp:744-758 KmEquip::NamePetItem.
        UiEvent::ActivateItemMenu(2) => {
            let item = menu_bag_item(model, world)?;
            if !is_pet(item, world) {
                Some(crate::tr!("只有宠物才可以命名。").into())
            } else if !item.bound {
                Some(crate::tr!("宠物认主之后才可以命名。").into())
            } else {
                None
            }
        }
        UiEvent::VendingBuyRequested { .. } if world.char.level < SOURCE_STALL_BUY_LEVEL => {
            Some(crate::tr!("十级以下不能摆摊交易").into())
        }
        _ => None,
    }
}

/// Checks the source runs in the OK callbacks, once the action is known.
pub(crate) fn after(model: &mut UiModel, world: &WorldSnapshot, out: &mut Vec<ServerAction>) {
    let mut notice = None;
    out.retain(|action| match action {
        ServerAction::Discard { target, guard } => {
            let current = *guard != 0
                && (!matches!(target, crate::DiscardTarget::Craft(_)) || world.craft.len() == 1)
                && crate::slot_occupant(world, target.slot()).is_some_and(|item| item.id == *guard);
            if !current {
                notice = Some(crate::tr!("物品已变化，请重新确认"));
            }
            current
        }
        // Equip.cpp:803-814 KmEquip::Master, after the ItemMenu.cpp confirm.
        ServerAction::Act { verb, idx, .. } if verb == "itembind" => {
            let bound = i64::try_from(*idx)
                .ok()
                .and_then(|index| world.bag.iter().find(|item| item.i == index))
                .is_some_and(|item| item.bound);
            if bound {
                notice = Some(crate::tr!("此物品已经认主。"));
            }
            !bound
        }
        // BuyItem.cpp:22-24 / 40-42: the gold check after the quantity or
        // confirm box.
        ServerAction::BuyVendingItem {
            quantity,
            expected_unit_price,
            ..
        } => {
            let total = expected_unit_price.saturating_mul(u64::from(*quantity));
            let gold = u64::try_from(world.char.gold.max(0)).unwrap_or(0);
            if gold < total {
                notice = Some(crate::tr!("你没有足够的钱购买这件物品"));
            }
            gold >= total
        }
        _ => true,
    });
    if let Some(msg) = notice {
        model.modal_draft.clear();
        model.modal = Some(Modal::Notice {
            owner: crate::model::ModalOwner::Shared,
            msg: msg.into(),
        });
    }
}

fn menu_bag_item<'a>(model: &UiModel, world: &'a WorldSnapshot) -> Option<&'a ItemInstance> {
    let SlotRef::Bag(index) = model.item_menu.as_ref()?.slot else {
        return None;
    };
    let index = i64::try_from(index).ok()?;
    world.bag.iter().find(|item| item.i == index)
}

fn is_pet(item: &ItemInstance, world: &WorldSnapshot) -> bool {
    crate::item_catalogue::definition_by_id(&world.item_defs, &item.definition_id)
        .map_or(item.equippable && item.equip_slot == 8, |definition| {
            definition.kind == crate::view::ItemKind::Pet
        })
}
