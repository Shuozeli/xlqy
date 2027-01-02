//! Which entries the 1,000-slot bag grid shows, and in what order.

use xlqy_core::v3_ui::{category_sort_rank, equip_slot_order, material_tier_rank};

use super::*;

pub(super) struct BagEntry {
    pub(super) slot_idx: usize,
    pub(super) item_view: xlqy_core::ItemView,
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

/// The chosen category and the typed search words (lower case).
pub(super) struct BagFilter {
    pub(super) category: V3ItemCategory,
    pub(super) keyword: String,
}

impl BagFilter {
    /// With no filter the bag shows every item in its physical slot (0..1000).
    pub(super) fn keeps_slots(&self) -> bool {
        self.category == V3ItemCategory::All && self.keyword.is_empty()
    }
}

/// Unfiltered pages retain every physical slot (0..1000). Category tabs and
/// keyword searches return compact RPG-semantically-sorted matches.
pub(super) fn page_slots(
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    filter: &BagFilter,
) -> Vec<Option<BagEntry>> {
    let (cat_filter, kw_lower) = (filter.category, filter.keyword.as_str());
    let spatial_all_mode = filter.keeps_slots();

    let mut rows: Vec<(usize, V3ItemCategory, i64, u8, xlqy_core::ItemView)> = world
        .bag
        .iter()
        .filter(|inst| {
            let carried_away = view
                .bag
                .iter()
                .find(|c| c.index == inst.i)
                .is_some_and(|c| c.item.is_none());
            if carried_away || !(0..NATIVE_BAG_SLOTS as i64).contains(&inst.i) {
                return false;
            }
            let cat = bag_item_category(world, inst);
            (cat_filter == V3ItemCategory::All || cat == cat_filter)
                && (kw_lower.is_empty()
                    || xlqy_core::i18n::name_matches(&inst.name, kw_lower)
                    || inst
                        .v3_innate_affixes
                        .iter()
                        .any(|line| xlqy_core::i18n::name_matches(line, kw_lower)))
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

    let mut paged_slots: Vec<Option<BagEntry>> = Vec::new();
    if spatial_all_mode {
        paged_slots.resize_with(NATIVE_BAG_SLOTS, || None);
        for (slot_idx, _, _, _, item_view) in rows {
            paged_slots[slot_idx] = Some(BagEntry {
                slot_idx,
                item_view,
            });
        }
    } else {
        rows.sort_by(|(idx_a, cat_a, cls_a, sk_a, a), (idx_b, cat_b, cls_b, sk_b, b)| {
            category_sort_rank(*cat_a)
                .cmp(&category_sort_rank(*cat_b))
                .then_with(|| cls_b.cmp(cls_a))
                .then_with(|| equip_slot_order(*sk_a).cmp(&equip_slot_order(*sk_b)))
                .then_with(|| b.gold_affix_count.cmp(&a.gold_affix_count))
                .then_with(|| material_tier_rank(&b.name).cmp(&material_tier_rank(&a.name)))
                .then_with(|| b.enchant.cmp(&a.enchant))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| idx_a.cmp(idx_b))
        });
        for (slot_idx, _, _, _, item_view) in rows {
            paged_slots.push(Some(BagEntry {
                slot_idx,
                item_view,
            }));
        }
    }
    paged_slots
}
