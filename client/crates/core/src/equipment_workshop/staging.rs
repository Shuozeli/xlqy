//! Transparent slot staging, item restoration, auto-enhance targeting, and tab/close helpers.

use crate::auto_enhance::box_item;
use crate::equipment_inlay::EquipmentInlayUiEvent;
use crate::equipment_refine::EquipmentRefineUiEvent;
use crate::equipment_upgrade::{EquipmentUpgradeMode, EquipmentUpgradeUiEvent};
use crate::event::ServerAction;
use crate::model::{EquipSlot, SlotRef, BAG_SLOT_COUNT};
use crate::world::WorldSnapshot;

use super::enhance_preview::item_required_level;
use super::WorkshopTab;

pub(super) fn first_free_bag_slot(world: &WorldSnapshot, reserved: &[u32]) -> Option<SlotRef> {
    (0..BAG_SLOT_COUNT)
        .find(|slot| {
            !reserved.contains(slot) && !world.bag.iter().any(|item| item.i == i64::from(*slot))
        })
        .map(SlotRef::Bag)
}

fn first_auto_select_slot(world: &WorldSnapshot) -> Option<SlotRef> {
    const ORDER: [EquipSlot; 9] = [
        EquipSlot::Weapon,
        EquipSlot::Body,
        EquipSlot::Mount,
        EquipSlot::Head,
        EquipSlot::Robe,
        EquipSlot::Wrist,
        EquipSlot::Foot,
        EquipSlot::Ring1,
        EquipSlot::Ring2,
    ];
    for slot in ORDER {
        let idx = i64::from(slot.to_idx());
        if world.equip.iter().any(|item| item.i == idx) {
            return Some(SlotRef::Equip(slot));
        }
    }
    world
        .bag
        .iter()
        .filter(|item| item.equippable && !super::enhance_preview::is_pet(item))
        .min_by_key(|item| item.i)
        .and_then(|item| u32::try_from(item.i).ok())
        .map(SlotRef::Bag)
}

/// Destination for restoring the staged item currently in `LifeSkill(0)`:
/// original worn slot if the player still meets its level requirement,
/// otherwise the original bag slot or first empty bag slot.
fn restore_destination(world: &WorldSnapshot, origin: SlotRef) -> Option<SlotRef> {
    let staged = box_item(&world.craft)?;
    match origin {
        SlotRef::Equip(equip_slot) => {
            let req = item_required_level(world, staged);
            let occupied = world
                .equip
                .iter()
                .any(|item| item.i == i64::from(equip_slot.to_idx()));
            if !occupied && i64::from(req) <= world.char.level {
                Some(origin)
            } else {
                first_free_bag_slot(world, &[])
            }
        }
        SlotRef::Bag(idx) => {
            if !world.bag.iter().any(|item| item.i == i64::from(idx)) {
                Some(origin)
            } else {
                first_free_bag_slot(world, &[])
            }
        }
        _ => first_free_bag_slot(world, &[]),
    }
}

/// Server actions to move a workshop-staged item back to its original slot
/// (called on workshop close or before switching items).
pub fn restore_actions(world: &mut WorldSnapshot) -> Vec<ServerAction> {
    let Some(origin) = world.equipment_workshop.staged_origin.take() else {
        return Vec::new();
    };
    let Some(staged) = box_item(&world.craft) else {
        return Vec::new();
    };
    let Ok(from_slot) = u32::try_from(staged.i) else {
        return Vec::new();
    };
    let Some(to) = restore_destination(world, origin) else {
        return Vec::new();
    };
    vec![ServerAction::MoveItem {
        from: SlotRef::LifeSkill(from_slot),
        to,
    }]
}

/// If the workshop just opened with an empty craft box, auto-stage the first
/// equipped (or bag) item so the player immediately sees previews.
pub fn take_auto_select(world: &mut WorldSnapshot) -> Option<ServerAction> {
    if !world.equipment_upgrade.open || !world.equipment_workshop.pending_auto_select {
        return None;
    }
    world.equipment_workshop.pending_auto_select = false;
    if !world.craft.is_empty() {
        return None;
    }
    let slot = first_auto_select_slot(world)?;
    world.equipment_workshop.staged_origin = Some(slot);
    if matches!(slot, SlotRef::Bag(_)) {
        world.equipment_workshop.source = super::WorkshopSource::Bag;
    }
    Some(ServerAction::MoveItem {
        from: slot,
        to: SlotRef::LifeSkill(0),
    })
}

/// Keep the 自动冲星 target reachable for the item in the box: a target at or
/// under its star, or over its cap, becomes the next star. Never during a run.
pub fn aim_auto_enhance(world: &mut WorldSnapshot) {
    if world.auto_enhance.run.is_some() {
        return;
    }
    let Some(item) = box_item(&world.craft) else {
        return;
    };
    let cap = super::enhance_preview::star_cap(world, item).max(1);
    let star = item.enchant.max(0) as u8;
    let target = world.auto_enhance.target_star;
    if target <= star || target > cap {
        world.auto_enhance.target_star = star.saturating_add(1).min(cap);
    }
}

/// Whether 强化 can run: 欧冶子's window is open, or he has just asked for it.
pub fn at_smith(world: &WorldSnapshot) -> bool {
    world.equipment_upgrade.open || world.auto_enhance.available
}

/// Why 强化一次 can do nothing now, or `None` when it works.
pub fn enhance_blocked(world: &WorldSnapshot) -> Option<String> {
    if !at_smith(world) {
        return Some(crate::tr!("只有在欧冶子那里才能强化").into());
    }
    let preview = super::enhance_preview(world);
    (!preview.can_enhance).then_some(preview.refusal_reason)
}

/// Why 自动强化 cannot start now, or `None` when it can.
pub fn auto_enhance_blocked(world: &WorldSnapshot) -> Option<String> {
    enhance_blocked(world).or_else(|| {
        let item = box_item(&world.craft)?;
        (i64::from(world.auto_enhance.target_star) <= item.enchant)
            .then(|| crate::tr!("目标星级要高于现在的星级").into())
    })
}

pub(super) fn tab_request(world: &mut WorldSnapshot, tab: WorkshopTab) -> Vec<ServerAction> {
    match tab {
        WorkshopTab::Enhance => {
            world.auto_enhance.available = true;
            aim_auto_enhance(world);
            Vec::new()
        }
        WorkshopTab::Upgrade => {
            let ev = EquipmentUpgradeUiEvent::SwitchMode(EquipmentUpgradeMode::Upgrade);
            world.equipment_upgrade.apply_ui(&ev);
            vec![ServerAction::EquipmentUpgrade(ev.request())]
        }
        WorkshopTab::Forge => {
            let ev = EquipmentUpgradeUiEvent::SwitchMode(EquipmentUpgradeMode::ForgeArtifact);
            world.equipment_upgrade.apply_ui(&ev);
            vec![ServerAction::EquipmentUpgrade(ev.request())]
        }
        WorkshopTab::Refine => {
            let ev = EquipmentRefineUiEvent::Open;
            world.equipment_refine.apply_ui(ev);
            vec![ServerAction::EquipmentRefine(ev.request())]
        }
        WorkshopTab::Inlay => {
            let ev = EquipmentInlayUiEvent::Open;
            world.equipment_inlay.apply_ui(ev);
            vec![ServerAction::EquipmentInlay(ev.request())]
        }
    }
}

pub(super) fn close_workshop(world: &mut WorldSnapshot) -> Vec<ServerAction> {
    let mut actions = Vec::new();
    if let Some(line) = world.auto_enhance.close() {
        crate::action_feedback::push_system_line(world, line);
    }
    actions.extend(restore_actions(world));
    if world.equipment_refine.open {
        let ev = EquipmentRefineUiEvent::Close;
        world.equipment_refine.apply_ui(ev);
        actions.push(ServerAction::EquipmentRefine(ev.request()));
    }
    if world.equipment_inlay.open {
        let ev = EquipmentInlayUiEvent::Close;
        world.equipment_inlay.apply_ui(ev);
        actions.push(ServerAction::EquipmentInlay(ev.request()));
    }
    let up = EquipmentUpgradeUiEvent::Close;
    world.equipment_upgrade.apply_ui(&up);
    actions.push(ServerAction::EquipmentUpgrade(up.request()));
    world.equipment_workshop.close();
    actions
}
