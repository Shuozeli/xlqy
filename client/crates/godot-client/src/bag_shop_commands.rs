//! Taps of the bag, warehouse, shop and skill sheets as the shared events a
//! desktop click makes, so the shared reducer does the checks and asks the
//! questions (`build_prompt` in `UtilitySheets.gd` shows them).

use super::mobile_commands_impl::MobileCmd;
use crate::{
    details_projection::skill_bind_refusal,
    ui::{self, EquipSlot, ItemInstance, ShopItemService, SlotRef, UiEvent},
};
use xlqy_core::{item_catalogue::definition_by_id, tr};

pub(crate) const STORAGE_SLOT_COUNT: u32 = ui::STORE_SLOT_COUNT;
const QUICK_ITEM_SLOT_COUNT: u32 = 5;

/// Rows of the desktop item menu (`UiEvent::ActivateItemMenu`).
const MENU_RENAME: u8 = 2;
const MENU_BIND: u8 = 3;
const MENU_SPLIT: u8 = 4;
const MENU_SELL: u8 = 5;
const MENU_DESTROY: u8 = 6;

/// The events of one command; nothing when the tapped slot has changed since.
pub(crate) fn events(cmd: &MobileCmd, world: &ui::WorldSnapshot) -> Vec<UiEvent> {
    resolve(cmd, world).unwrap_or_default()
}

fn resolve(cmd: &MobileCmd, world: &ui::WorldSnapshot) -> Option<Vec<UiEvent>> {
    let at = u32::try_from(cmd.a).ok()?;
    let to = u32::try_from(cmd.b).ok();
    match cmd.verb.as_str() {
        "shop_buy" => buy(world, at),
        "shop_sell" => sell(world, at, to.unwrap_or(0)),
        "shop_repair_all" => service_all(world, ShopItemService::Repair),
        // The shared item menu asks for the desktop's shop window; here an open
        // shop is `world.shop`. Without one the menu says why it does not sell.
        "sell_bag" if sells_here(world) => sell(world, at, 0),
        "sell_bag" => item_menu(world, at, MENU_SELL),
        "destroy_bag" => {
            let item = item_at(&world.bag, at)?;
            if item.discard_guard == 0 || cmd.arg.parse::<u64>().ok() != Some(item.discard_guard) {
                return Some(vec![UiEvent::ShowNotice(
                    tr!("物品已变化，请重新确认").into(),
                )]);
            }
            item_menu(world, at, MENU_DESTROY)
        }
        "bind_item" => item_menu(world, at, MENU_BIND),
        "pet_rename" => item_menu(world, at, MENU_RENAME),
        "split_bag" if free_slot(&world.bag, ui::BAG_SLOT_COUNT).is_none() => bag_is_full(),
        "split_bag" => item_menu(world, at, MENU_SPLIT),
        "move_item" => {
            let (from, into) = cmd.arg.split_once('>')?;
            carry(world, slot_of(from, at)?, slot_of(into, to?)?)
        }
        "bind_quick_item" => carry(world, slot_of("bag", at)?, slot_of("quick", to?)?),
        "unbind_quick_item" => into_bag(world, slot_of("quick", at)?, &world.quick_items),
        "from_storage" => into_bag(world, slot_of("store", at)?, &world.store),
        "to_storage" => {
            let item = item_at(&world.bag, at)?;
            match room_for(item, &world.store, STORAGE_SLOT_COUNT) {
                Some(slot) => carry(world, SlotRef::Bag(at), SlotRef::Storage(slot)),
                None => Some(vec![UiEvent::ShowNotice(tr!("仓库已满").into())]),
            }
        }
        "bind_skill" => bind_skill(world, &cmd.arg, at),
        _ => None,
    }
}

fn buy(world: &ui::WorldSnapshot, index: u32) -> Option<Vec<UiEvent>> {
    let shop = world.shop.as_ref()?;
    let entry = shop.items.get(index as usize)?;
    let definition = definition_by_id(&world.item_defs, &entry.item_id);
    Some(vec![match definition.filter(|_| entry.available) {
        Some(definition) => UiEvent::ShopBuyRequested {
            shop_kind: shop.kind,
            shop_id: shop.shop_id.clone(),
            npc_id: shop.npc_id.clone(),
            item_name: entry.item_name.clone(),
            item_kind: definition.kind,
        },
        None => UiEvent::ShowNotice(tr!("这件商品现在不能购买").into()),
    }])
}

fn sells_here(world: &ui::WorldSnapshot) -> bool {
    let shop = world.shop.as_ref();
    shop.is_some_and(|shop| shop.kind == ui::ShopKind::Normal)
}

/// Sells `quantity` pieces of a bag stack, the whole stack for 0. The server
/// only buys whole stacks, so a part is split off into a free slot first, as a
/// desktop player does by hand.
fn sell(world: &ui::WorldSnapshot, slot: u32, quantity: u32) -> Option<Vec<UiEvent>> {
    let shop = world.shop.as_ref()?;
    let item = item_at(&world.bag, slot)?;
    let stack = u32::try_from(item.qty).ok()?;
    let sale = |slot: u32, quantity: u32| {
        Some(UiEvent::ShopSellRequested {
            shop_id: shop.shop_id.clone(),
            npc_id: shop.npc_id.clone(),
            bag_slot: u16::try_from(slot).ok()?,
            quantity: u16::try_from(quantity).ok()?,
        })
    };
    let unsellable = item.bound
        || definition_by_id(&world.item_defs, &item.definition_id)
            .is_some_and(|definition| definition.cannot_player_sell);
    if quantity == 0 || quantity >= stack || unsellable {
        return Some(vec![sale(slot, stack)?]);
    }
    let Some(part) = free_slot(&world.bag, ui::BAG_SLOT_COUNT) else {
        return bag_is_full();
    };
    let mut events = item_menu(world, slot, MENU_SPLIT)?;
    events.push(UiEvent::ModalInput(quantity.to_string()));
    events.push(sale(part, quantity)?);
    Some(events)
}

fn service_all(world: &ui::WorldSnapshot, service: ShopItemService) -> Option<Vec<UiEvent>> {
    let shop = world.shop.as_ref()?;
    Some(vec![UiEvent::ApplyShopServiceAll {
        service,
        shop_id: shop.shop_id.clone(),
        npc_id: shop.npc_id.clone(),
    }])
}

fn item_menu(world: &ui::WorldSnapshot, slot: u32, row: u8) -> Option<Vec<UiEvent>> {
    let slot = SlotRef::Bag(slot);
    Some(vec![
        UiEvent::OpenItemMenu {
            slot,
            occupant: ui::slot_occupant(world, slot)?,
            anchor_x: 0,
            anchor_y: 0,
        },
        UiEvent::ActivateItemMenu(row),
    ])
}

/// Picks the item up and puts it down: an empty slot takes it, the same
/// goods join, anything else changes places.
fn carry(world: &ui::WorldSnapshot, from: SlotRef, to: SlotRef) -> Option<Vec<UiEvent>> {
    let held = ui::slot_occupant(world, from)?;
    if from == to {
        return None;
    }
    Some(vec![
        UiEvent::CancelCarry,
        UiEvent::SlotClicked {
            slot: from,
            occupant: Some(held),
        },
        UiEvent::SlotClicked {
            slot: to,
            occupant: ui::slot_occupant(world, to),
        },
    ])
}

fn into_bag(
    world: &ui::WorldSnapshot,
    from: SlotRef,
    items: &[ItemInstance],
) -> Option<Vec<UiEvent>> {
    let (SlotRef::QuickItem(slot) | SlotRef::Storage(slot)) = from else {
        return None;
    };
    let item = item_at(items, slot)?;
    match room_for(item, &world.bag, ui::BAG_SLOT_COUNT) {
        Some(slot) => carry(world, from, SlotRef::Bag(slot)),
        None => bag_is_full(),
    }
}

fn bag_is_full() -> Option<Vec<UiEvent>> {
    Some(vec![UiEvent::ShowNotice(tr!("背包已满").into())])
}

/// Two quick skills change places, as a desktop player does by putting the
/// displaced one, still in the hand, into the free key.
fn bind_skill(world: &ui::WorldSnapshot, skill_id: &str, slot: u32) -> Option<Vec<UiEvent>> {
    let there = world.quick_skill_ids.get(slot as usize)?;
    let definition = world
        .skill_defs
        .iter()
        .find(|def| def.skill_id == skill_id)?;
    let view = xlqy_core::skill_view::skill_view(world, definition);
    if let Some(reason) = skill_bind_refusal(&view) {
        return Some(vec![UiEvent::ShowNotice(reason.into())]);
    }
    if there == skill_id {
        return None;
    }
    let before = world.quick_skill_ids.iter().position(|id| id == skill_id);
    let pick = UiEvent::PickSkill(skill_id.into());
    Some(match before {
        Some(before) if !there.is_empty() => vec![
            pick,
            UiEvent::QuickSkillSlotClicked {
                slot,
                occupant: Some(there.clone()),
            },
            UiEvent::AssignPickedSkill(u32::try_from(before).ok()?),
        ],
        _ => vec![pick, UiEvent::AssignPickedSkill(slot)],
    })
}

/// How many of `wanted` points can still be staged.
pub(crate) fn stageable_points(world: &ui::WorldSnapshot, model: &ui::UiModel, wanted: i32) -> i64 {
    let staged: i64 = model.pending_alloc.iter().map(|n| i64::from(*n)).sum();
    i64::from(wanted.max(1)).min((world.char.base_pts - staged).max(0))
}

/// The slot a `shop_service_item` command names.
pub(crate) fn service_slot(index: i32, worn: bool) -> Option<SlotRef> {
    let index = u32::try_from(index).ok()?;
    if worn {
        EquipSlot::from_idx(index).map(SlotRef::Equip)
    } else {
        Some(SlotRef::Bag(index))
    }
}

fn slot_of(container: &str, index: u32) -> Option<SlotRef> {
    let (slot, count) = match container {
        "bag" => (SlotRef::Bag(index), ui::BAG_SLOT_COUNT),
        "store" => (SlotRef::Storage(index), STORAGE_SLOT_COUNT),
        "quick" => (SlotRef::QuickItem(index), QUICK_ITEM_SLOT_COUNT),
        _ => return None,
    };
    (index < count).then_some(slot)
}

fn is_filled(item: &&ItemInstance) -> bool {
    !item.name.is_empty() && item.qty > 0
}

fn item_at(items: &[ItemInstance], slot: u32) -> Option<&ItemInstance> {
    let found = items.iter().find(|item| item.i == i64::from(slot));
    found.filter(is_filled)
}

fn free_slot(items: &[ItemInstance], count: u32) -> Option<u32> {
    (0..count).find(|slot| item_at(items, *slot).is_none())
}

/// Where a tap without a chosen slot puts `item`: a stack it joins, else the
/// first free slot.
fn room_for(item: &ItemInstance, items: &[ItemInstance], count: u32) -> Option<u32> {
    let stack = items
        .iter()
        .filter(is_filled)
        .find(|stack| stack.stacks_with(item));
    stack
        .and_then(|stack| u32::try_from(stack.i).ok())
        .or_else(|| free_slot(items, count))
}
