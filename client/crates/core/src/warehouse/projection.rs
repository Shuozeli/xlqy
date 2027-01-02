use super::Selection;
use crate::{ItemView, SlotRef, UiModel, WorldSnapshot, BAG_SLOT_COUNT, STORE_SLOT_COUNT};

#[derive(Clone, PartialEq, Debug)]
pub struct StorageCell {
    pub index: i64,
    pub item: Option<ItemView>,
    pub guard: u64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct StorageView {
    pub slots: Vec<StorageCell>,
    pub player_gold: i64,
    pub store_gold: i64,
    pub selection: Selection,
    pub pages: usize,
    pub used: usize,
    pub capacity: usize,
    pub target_free: usize,
    pub stale: bool,
    pub carrying: bool,
}

pub(crate) fn project(model: &UiModel, w: &WorldSnapshot) -> StorageView {
    let mut selection = model.warehouse.clone();
    let deposit = selection.deposit == Some(true);
    let (items, capacity, target_free) = if deposit {
        (
            &w.bag,
            BAG_SLOT_COUNT,
            (STORE_SLOT_COUNT as usize).saturating_sub(w.store.len()),
        )
    } else {
        (
            &w.store,
            STORE_SLOT_COUNT,
            (BAG_SLOT_COUNT as usize).saturating_sub(w.bag.len()),
        )
    };
    let held = model.carried.as_ref().and_then(|c| match c.source {
        SlotRef::Storage(i) if !deposit => Some(i64::from(i)),
        SlotRef::Bag(i) if deposit => Some(i64::from(i)),
        _ => None,
    });
    let mut by_slot = vec![None; capacity as usize];
    for item in items.iter() {
        if let Some(cell) = by_slot.get_mut(item.i as usize) {
            *cell = Some(item);
        }
    }
    let stale = selection.picked.iter().any(|(&slot, &guard)| {
        !matches!(by_slot.get(slot as usize), Some(Some(item)) if item.discard_guard == guard)
    });
    let query = selection.query.trim().to_lowercase();
    let mut visible = by_slot.iter().enumerate().filter(|(_, row)| {
        query.is_empty() || row.is_some_and(|item| crate::i18n::name_matches(&item.name, &query))
    });
    let per_page = crate::BAG_PAGE_SLOTS as usize;
    let count = if query.is_empty() {
        by_slot.len()
    } else {
        visible.clone().count()
    };
    let pages = count.div_ceil(per_page).max(1);
    selection.page = selection.page.min(pages - 1);
    let slots = visible
        .by_ref()
        .skip(selection.page * per_page)
        .take(per_page)
        .map(|(i, row)| {
            let index = i as i64;
            StorageCell {
                index,
                guard: row.map_or(0, |item| item.discard_guard),
                item: row
                    .filter(|_| held != Some(index))
                    .map(|item| ItemView::from_instance(item, &w.item_defs)),
            }
        })
        .collect();
    StorageView {
        slots,
        selection,
        pages,
        used: items.len(),
        capacity: capacity as usize,
        target_free,
        stale,
        carrying: model.carried.is_some(),
        player_gold: w.char.gold,
        store_gold: w.store_gold,
    }
}
