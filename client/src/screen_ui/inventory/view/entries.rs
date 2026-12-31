//! Which entries the bag grid shows, and in what order.

use xlqy_core::v3_ui::{
    category_sort_rank, equip_slot_order, material_tier_rank, ordered_equips, ordered_stacks,
};

use super::*;

pub(super) enum UnifiedEntry<'a> {
    V3Equip(&'a UiEquipEntry),
    NativeBag {
        slot_idx: usize,
        category: V3ItemCategory,
        item_view: xlqy_core::ItemView,
    },
    V3Stack(&'a UiStackEntry),
}

pub(super) fn item_kind_for(world: &xlqy_core::WorldSnapshot, def_id: &str) -> ItemKind {
    xlqy_core::item_catalogue::definition_by_id(&world.item_defs, def_id)
        .map(|d| d.kind)
        .unwrap_or_default()
}

pub(super) fn bag_item_category(
    world: &xlqy_core::WorldSnapshot,
    inst: &xlqy_core::ItemInstance,
) -> V3ItemCategory {
    let kind = item_kind_for(world, &inst.definition_id);
    classify_bag_item(&inst.name, kind)
}

pub(super) fn find_item_sprite_by_name<'a>(
    world: &'a xlqy_core::WorldSnapshot,
    name: &str,
) -> Option<&'a str> {
    world
        .item_defs
        .iter()
        .find(|d| d.name == name && !d.visual_asset_id.is_empty())
        .map(|d| d.visual_asset_id.as_str())
}

/// The chosen category and the typed search words (lower case).
pub(super) struct BagFilter {
    pub(super) category: V3ItemCategory,
    pub(super) keyword: String,
}

impl BagFilter {
    /// With no filter the bag shows every native item in its own slot.
    pub(super) fn keeps_slots(&self) -> bool {
        self.category == V3ItemCategory::All && self.keyword.is_empty()
    }
}

/// Build Scheme A unified grid:
///    - In `全部` view with empty search: Page 0 preserves TRUE 40-slot spatial
///      slot memory for all native bag items (`local == inst.i`), so dragging or
///      unequipping stays exactly where placed! V3 equips & stacks fill free cells
///      after native slots and spill onto Pages 1..N in RPG semantic order.
///    - In filtered tabs or keyword search: compact RPG-semantically-sorted view.
pub(super) fn page_slots<'a>(
    world: &'a xlqy_core::WorldSnapshot,
    view: &'a xlqy_core::InventoryView,
    v3_equips: &'a [UiEquipEntry],
    v3_items: &'a [UiStackEntry],
    filter: &BagFilter,
) -> Vec<Option<UnifiedEntry<'a>>> {
    let (cat_filter, kw_lower) = (filter.category, filter.keyword.as_str());
    let spatial_all_mode = filter.keeps_slots();

    // 7a. V3 Equipment entries (RPG semantic sort: tier ↓ -> slot order -> gold affixes ↓ -> stars ↓)
    let mut sorted_v3_eq = ordered_equips(v3_equips, cat_filter, kw_lower);

    // 7b. Native bag items
    let mut native_rows: Vec<(usize, V3ItemCategory, i64, u8, xlqy_core::ItemView)> = world
        .bag
        .iter()
        .filter(|inst| {
            let carried_away = view
                .bag
                .iter()
                .find(|c| c.index == inst.i)
                .is_some_and(|c| c.item.is_none());
            if carried_away {
                return false;
            }
            let cat = bag_item_category(world, inst);
            (cat_filter == V3ItemCategory::All || cat == cat_filter)
                && (kw_lower.is_empty() || xlqy_core::i18n::name_matches(&inst.name, kw_lower))
        })
        .map(|inst| {
            (
                inst.i as usize,
                bag_item_category(world, inst),
                inst.item_class,
                inst.equip_slot.clamp(0, 255) as u8,
                xlqy_core::ItemView::from_instance(inst, &world.item_defs),
            )
        })
        .collect();

    // 7c. V3 stack items (without the starter pack)
    let stack_rows = ordered_stacks(v3_items, cat_filter, kw_lower);

    // Assemble paged slots: Option<UnifiedEntry>
    let mut paged_slots: Vec<Option<UnifiedEntry<'_>>> = Vec::new();
    if spatial_all_mode {
        // Preserve exact spatial slot positions for all native bag items across pages.
        let max_native_slot = native_rows
            .iter()
            .map(|(idx, ..)| *idx + 1)
            .max()
            .unwrap_or(0);
        let spatial_len = max_native_slot.max(GRID_SLOTS);
        paged_slots.resize_with(spatial_len, || None);
        for (slot_idx, category, _, _, item_view) in native_rows {
            paged_slots[slot_idx] = Some(UnifiedEntry::NativeBag {
                slot_idx,
                category,
                item_view,
            });
        }
        // V3 equips & stacks fill free cells cleanly without displacing native items.
        let mut v3_overflow: Vec<UnifiedEntry<'_>> = Vec::new();
        for eq in sorted_v3_eq.drain(..) {
            v3_overflow.push(UnifiedEntry::V3Equip(eq));
        }
        for st in stack_rows {
            v3_overflow.push(UnifiedEntry::V3Stack(st));
        }
        let mut fill_cursor = 0usize;
        for entry in v3_overflow {
            while fill_cursor < paged_slots.len() && paged_slots[fill_cursor].is_some() {
                fill_cursor += 1;
            }
            if fill_cursor < paged_slots.len() {
                paged_slots[fill_cursor] = Some(entry);
                fill_cursor += 1;
            } else {
                paged_slots.push(Some(entry));
                fill_cursor = paged_slots.len();
            }
        }
    } else {
        // Filtered tab or search: compact RPG-semantically-sorted presentation!
        native_rows.sort_by(|(idx_a, cat_a, cls_a, sk_a, a), (idx_b, cat_b, cls_b, sk_b, b)| {
            category_sort_rank(*cat_a)
                .cmp(&category_sort_rank(*cat_b))
                .then_with(|| cls_b.cmp(cls_a))
                .then_with(|| equip_slot_order(*sk_a).cmp(&equip_slot_order(*sk_b)))
                .then_with(|| material_tier_rank(&b.name).cmp(&material_tier_rank(&a.name)))
                .then_with(|| b.enchant.cmp(&a.enchant))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| idx_a.cmp(idx_b))
        });
        let mut entries: Vec<UnifiedEntry<'_>> = Vec::new();
        for eq in sorted_v3_eq {
            entries.push(UnifiedEntry::V3Equip(eq));
        }
        for (slot_idx, category, _, _, item_view) in native_rows {
            entries.push(UnifiedEntry::NativeBag {
                slot_idx,
                category,
                item_view,
            });
        }
        for st in stack_rows {
            entries.push(UnifiedEntry::V3Stack(st));
        }
        entries.sort_by(|a, b| {
            let rank = |e: &UnifiedEntry<'_>| match e {
                UnifiedEntry::V3Equip(_) => (0u8, 0u8),
                UnifiedEntry::NativeBag { category, .. } => (category_sort_rank(*category), 1u8),
                UnifiedEntry::V3Stack(st) => (category_sort_rank(st.category), 2u8),
            };
            rank(a).cmp(&rank(b))
        });
        for e in entries {
            paged_slots.push(Some(e));
        }
    }
    paged_slots
}
