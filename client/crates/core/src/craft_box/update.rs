use crate::craft_start::popup;
use crate::equipment_inlay::EquipmentInlayUiEvent;
use crate::equipment_workshop::item_required_level;
use crate::event::{ServerAction, UiEvent};
use crate::model::{EquipSlot, Modal, ModalOwner, SlotRef, UiModel, BAG_SLOT_COUNT};
use crate::world::{ItemInstance, WorldSnapshot};

use super::stage::{blocked_reason, needs_item, repeats, selected_recipe, stage};
use super::{CraftBoxUiEvent, WornOrigin};

fn notice(model: &mut UiModel, msg: String) -> Vec<ServerAction> {
    model.modal_draft.clear();
    model.modal = Some(Modal::Notice {
        owner: ModalOwner::Craft,
        msg,
    });
    Vec::new()
}

fn item_at<'a>(items: &'a [ItemInstance], slot: u32) -> Option<&'a ItemInstance> {
    items.iter().find(|item| item.i == i64::from(slot))
}

/// Where the one item of [`EquipmentWorkshopState::staged_origin`] lies.
///
/// [`EquipmentWorkshopState::staged_origin`]: crate::equipment_workshop::EquipmentWorkshopState
const STAGED_SLOT: u32 = 0;

/// Remember where the workshop's one staged item was worn before a second
/// item joins it: the workshop itself only tracks a box of one.
fn keep_staged_origin(world: &mut WorldSnapshot) {
    let origin = world.equipment_workshop.staged_origin.take();
    if let (Some(SlotRef::Equip(worn)), Some(item)) = (origin, item_at(&world.craft, STAGED_SLOT)) {
        let kept = WornOrigin {
            slot: STAGED_SLOT,
            name: item.name.clone(),
            worn,
        };
        world.equipment_workshop.worn_in_box.push(kept);
    }
}

fn put(model: &mut UiModel, world: &mut WorldSnapshot, from: SlotRef) -> Vec<ServerAction> {
    let item = match from {
        SlotRef::Bag(slot) => item_at(&world.bag, slot),
        SlotRef::Equip(slot) => item_at(&world.equip, slot.to_idx()),
        _ => None,
    };
    let Some(item) = item.cloned() else {
        return Vec::new();
    };
    let Some(slot) = (0..crate::craft_start::CRAFT_SLOTS as u32)
        .find(|slot| item_at(&world.craft, *slot).is_none())
    else {
        return notice(model, crate::tr!("生活技能物品栏已满").into());
    };
    if world.craft.is_empty() {
        world.equipment_workshop.worn_in_box.clear();
        world.equipment_workshop.staged_origin = item.equippable.then_some(from);
    } else {
        keep_staged_origin(world);
        if let SlotRef::Equip(worn) = from {
            world.equipment_workshop.worn_in_box.push(WornOrigin {
                slot,
                name: item.name,
                worn,
            });
        }
    }
    vec![ServerAction::MoveItem {
        from,
        to: SlotRef::LifeSkill(slot),
    }]
}

/// Where a box item goes back to: worn if it was worn and still fits, else
/// its own bag slot, a stack it joins, or the first free slot.
fn home(world: &WorldSnapshot, item: &ItemInstance, taken: &[SlotRef]) -> Option<SlotRef> {
    let workshop = &world.equipment_workshop;
    let staged = (item.i == i64::from(STAGED_SLOT))
        .then_some(workshop.staged_origin)
        .flatten();
    let worn = match staged {
        Some(SlotRef::Equip(worn)) => Some(worn),
        Some(_) => None,
        None => workshop
            .worn_in_box
            .iter()
            .find(|origin| i64::from(origin.slot) == item.i && origin.name == item.name)
            .map(|origin| origin.worn),
    };
    let wearable = |worn: &EquipSlot| {
        item.equippable
            && u8::try_from(item.equip_slot).is_ok_and(|kind| worn.accepts_kind(kind))
            && i64::from(item_required_level(world, item)) <= world.char.level
            && item_at(&world.equip, worn.to_idx()).is_none()
            && !taken.contains(&SlotRef::Equip(*worn))
    };
    if let Some(worn) = worn.filter(wearable) {
        return Some(SlotRef::Equip(worn));
    }
    let free =
        |slot: &u32| item_at(&world.bag, *slot).is_none() && !taken.contains(&SlotRef::Bag(*slot));
    if let Some(SlotRef::Bag(slot)) = staged {
        if free(&slot) {
            return Some(SlotRef::Bag(slot));
        }
    }
    world
        .bag
        .iter()
        .find(|in_bag| in_bag.stacks_with(item))
        .and_then(|in_bag| u32::try_from(in_bag.i).ok())
        .or_else(|| (0..BAG_SLOT_COUNT).find(free))
        .map(SlotRef::Bag)
}

fn give_back(
    model: &mut UiModel,
    world: &mut WorldSnapshot,
    only: Option<u32>,
) -> Vec<ServerAction> {
    let mut taken = Vec::new();
    let mut actions = Vec::new();
    let mut left = 0;
    for item in &world.craft {
        let Ok(from) = u32::try_from(item.i) else {
            continue;
        };
        if only.is_some_and(|slot| slot != from) {
            continue;
        }
        let Some(to) = home(world, item, &taken) else {
            left += 1;
            continue;
        };
        taken.push(to);
        actions.push(ServerAction::MoveItem {
            from: SlotRef::LifeSkill(from),
            to,
        });
    }
    let workshop = &mut world.equipment_workshop;
    match only {
        Some(slot) => workshop.worn_in_box.retain(|origin| origin.slot != slot),
        None => workshop.worn_in_box.clear(),
    }
    if only.is_none_or(|slot| slot == STAGED_SLOT) {
        workshop.staged_origin = None;
    }
    if left > 0 {
        notice(
            model,
            crate::tr!("背包满了，有 {} 件还在生活技能的格子里", left),
        );
    }
    actions
}

fn start(model: &mut UiModel, world: &mut WorldSnapshot, quantity: u8) -> Vec<ServerAction> {
    if let Some(reason) = blocked_reason(model, world) {
        return notice(model, reason);
    }
    let action = model.craft_operation.min(20);
    if action == 12 {
        return crate::dispatch_with_world(
            model,
            UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Open),
            world,
        );
    }
    if needs_item(action) {
        let items = world.craft.len().min(usize::from(u8::MAX)) as u8;
        return crate::dispatch_with_world(
            model,
            UiEvent::StartCraft {
                action,
                recipe: String::new(),
                items,
            },
            world,
        );
    }
    let Some(recipe) = selected_recipe(model, world).cloned() else {
        return Vec::new();
    };
    let quantity = if repeats(action) {
        quantity.clamp(1, 99)
    } else {
        1
    };
    let staged = match stage(world, &recipe, u32::from(quantity)) {
        Ok(staged) => staged,
        Err(reason) => return notice(model, reason),
    };
    // The box after the moves decides the question, as if they were done.
    let question = if repeats(action) {
        Some(Modal::Confirm {
            owner: ModalOwner::Craft,
            msg: crate::tr!(
                "确定制作 {} 份{}吗？",
                quantity,
                crate::i18n::display_name(&recipe.output_item_name)
            ),
            on_ok: ServerAction::Craft {
                action,
                recipe: recipe.recipe.clone(),
                quantity,
            },
        })
    } else {
        popup(action, recipe.recipe.clone(), staged.craft.len())
    };
    model.modal_draft.clear();
    model.modal = question;
    if !staged.moves.is_empty() {
        keep_staged_origin(world);
    }
    staged.moves
}

pub(crate) fn dispatch_craft_box(
    model: &mut UiModel,
    event: CraftBoxUiEvent,
    world: &mut WorldSnapshot,
) -> Vec<ServerAction> {
    match event {
        CraftBoxUiEvent::Put(from) => put(model, world, from),
        CraftBoxUiEvent::Take(slot) => give_back(model, world, Some(slot)),
        CraftBoxUiEvent::ReturnAll => give_back(model, world, None),
        CraftBoxUiEvent::Start { quantity } => start(model, world, quantity),
    }
}
