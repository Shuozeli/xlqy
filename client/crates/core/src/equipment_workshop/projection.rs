use crate::auto_enhance::{box_item, AutoEnhanceState};
use crate::equipment_inlay::EquipmentInlayView;
use crate::equipment_refine::EquipmentRefineView;
use crate::equipment_upgrade::EquipmentUpgradeView;
use crate::model::{EquipSlot, SlotRef};
use crate::world::{ItemInstance, WorldSnapshot};

use super::enhance_preview::{count_bag_item, enhance_preview, is_pet, item_required_level, EnhancePreviewView};
use super::{WorkshopSource, WorkshopTab};

/// Preferred paper-doll order in the left-hand selector (weapon & mount first).
/// The pet only shows on the 强化 tab, the one workshop step it takes.
const EQUIP_ORDER: [EquipSlot; 10] = [
    EquipSlot::Weapon,
    EquipSlot::Mount,
    EquipSlot::Body,
    EquipSlot::Head,
    EquipSlot::Robe,
    EquipSlot::Wrist,
    EquipSlot::Foot,
    EquipSlot::Ring1,
    EquipSlot::Ring2,
    EquipSlot::Pet,
];

fn equip_slot_label(slot: EquipSlot) -> &'static str {
    match slot {
        EquipSlot::Weapon => crate::tr!("武器"),
        EquipSlot::Mount => crate::tr!("坐骑"),
        EquipSlot::Body => crate::tr!("衣服"),
        EquipSlot::Head => crate::tr!("头盔"),
        EquipSlot::Robe => crate::tr!("披风"),
        EquipSlot::Wrist => crate::tr!("护腕"),
        EquipSlot::Foot => crate::tr!("鞋子"),
        EquipSlot::Ring1 | EquipSlot::Ring2 => crate::tr!("戒指"),
        EquipSlot::Pet => crate::tr!("宠物"),
    }
}

pub fn class_short(item_class: i64) -> &'static str {
    match item_class {
        1 => crate::tr!("法"),
        2 => crate::tr!("宝"),
        3 => crate::tr!("仙"),
        4 => crate::tr!("神"),
        _ => crate::tr!("凡"),
    }
}

pub fn class_full(item_class: i64) -> &'static str {
    match item_class {
        1 => crate::tr!("法器"),
        2 => crate::tr!("宝器"),
        3 => crate::tr!("仙器"),
        4 => crate::tr!("神器"),
        _ => crate::tr!("凡器"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkshopItemRow {
    pub slot: SlotRef,
    pub name: String,
    pub icon: String,
    pub slot_tag: String,
    pub required_level: i32,
    pub item_class: i64,
    pub star: u8,
    pub refine_count: u8,
    pub inlay_total: u32,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkshopItemSummary {
    pub name: String,
    pub icon: String,
    pub required_level: i32,
    pub item_class: i64,
    pub class_label: &'static str,
    pub star: u8,
    pub mount_tier: u8,
    pub refine_count: u8,
    pub inlay_total: u32,
    pub origin_label: &'static str,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkshopResources {
    pub gold: u64,
    pub numen: i32,
    pub enhance_gems: u32,
    pub refine_stones: u32,
    pub artifact_shards: u32,
    pub artifact_shards_70: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkshopView {
    pub active_tab: WorkshopTab,
    pub source: WorkshopSource,
    pub show_help: bool,
    pub only_owned_gems: bool,
    pub craft_cluttered: bool,
    pub equipped_items: Vec<WorkshopItemRow>,
    pub bag_items: Vec<WorkshopItemRow>,
    pub selected_item: Option<WorkshopItemSummary>,
    pub enhance: EnhancePreviewView,
    pub auto_enhance: AutoEnhanceState,
    pub upgrade: Option<EquipmentUpgradeView>,
    pub refine: Option<EquipmentRefineView>,
    pub inlay: Option<EquipmentInlayView>,
    pub resources: WorkshopResources,
}

fn item_icon(world: &WorldSnapshot, item: &ItemInstance) -> String {
    crate::item_catalogue::definition_by_id(&world.item_defs, &item.definition_id)
        .filter(|def| !def.visual_asset_id.is_empty())
        .map(|def| def.visual_asset_id.clone())
        .unwrap_or_else(|| item.icon.clone())
}

fn make_row(
    world: &WorldSnapshot,
    slot: SlotRef,
    item: &ItemInstance,
    slot_tag: String,
    selected: bool,
) -> WorkshopItemRow {
    WorkshopItemRow {
        slot,
        name: crate::i18n::display_name(&item.name),
        icon: item_icon(world, item),
        slot_tag,
        required_level: item_required_level(world, item),
        item_class: item.item_class,
        star: item.enchant.clamp(0, 16) as u8,
        refine_count: item.refine_lines.len() as u8,
        inlay_total: item.inlay_stacks.iter().map(|s| u32::from(s.count)).sum(),
        selected,
    }
}

/// Build the unified 欧冶子「神兵工坊」view when `world.equipment_upgrade.open`.
pub fn view(world: &WorldSnapshot) -> Option<WorkshopView> {
    if !world.equipment_upgrade.open {
        return None;
    }
    let state = &world.equipment_workshop;
    let staged = box_item(&world.craft);
    let craft_cluttered = world.craft.len() > 1 || (world.craft.len() == 1 && staged.is_none());

    let mut equipped_items = Vec::new();
    let pets_shown = state.active_tab == WorkshopTab::Enhance;
    for slot_kind in EQUIP_ORDER {
        let slot_ref = SlotRef::Equip(slot_kind);
        if state.staged_origin == Some(slot_ref) {
            if let Some(item) = staged {
                equipped_items.push(make_row(
                    world,
                    slot_ref,
                    item,
                    equip_slot_label(slot_kind).to_string(),
                    true,
                ));
                continue;
            }
        }
        if slot_kind == EquipSlot::Pet && !pets_shown {
            continue;
        }
        let idx = i64::from(slot_kind.to_idx());
        if let Some(item) = world.equip.iter().find(|item| item.i == idx) {
            equipped_items.push(make_row(
                world,
                slot_ref,
                item,
                equip_slot_label(slot_kind).to_string(),
                false,
            ));
        }
    }

    let mut bag_items = Vec::new();
    if let (Some(SlotRef::Bag(idx)), Some(item)) = (state.staged_origin, staged) {
        bag_items.push(make_row(
            world,
            SlotRef::Bag(idx),
            item,
            crate::tr!("背包").to_string(),
            true,
        ));
    }
    let mut sorted_bag: Vec<&ItemInstance> = world
        .bag
        .iter()
        .filter(|item| item.equippable && (pets_shown || !is_pet(item)))
        .collect();
    sorted_bag.sort_by_key(|item| item.i);
    for item in sorted_bag {
        if let Ok(idx) = u32::try_from(item.i) {
            let slot_ref = SlotRef::Bag(idx);
            if state.staged_origin == Some(slot_ref) {
                continue;
            }
            bag_items.push(make_row(
                world,
                slot_ref,
                item,
                crate::tr!("背包").to_string(),
                false,
            ));
        }
    }
    // If an item was already in LifeSkill(0) before opening the workshop, show it
    // under the current list so the player sees it is selected.
    if state.staged_origin.is_none() {
        if let Some(item) = staged {
            let row = make_row(
                world,
                SlotRef::LifeSkill(item.i.max(0) as u32),
                item,
                crate::tr!("工坊中").to_string(),
                true,
            );
            equipped_items.insert(0, row);
        }
    }

    let selected_item = staged.map(|item| WorkshopItemSummary {
        name: crate::i18n::display_name(&item.name),
        icon: item_icon(world, item),
        required_level: item_required_level(world, item),
        item_class: item.item_class,
        class_label: class_full(item.item_class),
        star: item.enchant.clamp(0, 16) as u8,
        mount_tier: item.mount_tier.clamp(0, 10) as u8,
        refine_count: item.refine_lines.len() as u8,
        inlay_total: item.inlay_stacks.iter().map(|s| u32::from(s.count)).sum(),
        origin_label: match state.staged_origin {
            Some(SlotRef::Equip(_)) => crate::tr!("穿戴中"),
            Some(SlotRef::Bag(_)) => crate::tr!("背包"),
            _ => crate::tr!("工坊中"),
        },
    });

    let resources = WorkshopResources {
        gold: world.char.gold.max(0) as u64,
        numen: world.char.numen.max(0) as i32,
        enhance_gems: count_bag_item(&world.bag, "强化宝石"),
        refine_stones: count_bag_item(&world.bag, "洗练石"),
        artifact_shards: count_bag_item(&world.bag, "神器碎片"),
        artifact_shards_70: count_bag_item(&world.bag, "70级神器碎片"),
    };

    Some(WorkshopView {
        active_tab: state.active_tab,
        source: state.source,
        show_help: state.show_help,
        only_owned_gems: state.only_owned_gems,
        craft_cluttered,
        equipped_items,
        bag_items,
        selected_item,
        enhance: enhance_preview(world),
        auto_enhance: world.auto_enhance.clone(),
        upgrade: crate::equipment_upgrade::view(&world.equipment_upgrade),
        refine: crate::equipment_refine::view(&world.equipment_refine),
        inlay: crate::equipment_inlay::view(&world.equipment_inlay),
        resources,
    })
}
