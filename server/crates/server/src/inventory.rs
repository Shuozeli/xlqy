//! Authoritative source-backed bag and quick-item transactions.
//!
//! The Windows client implements drag/drop with a transient cursor item and
//! two trusted packets. The web protocol exposes the same observable result as
//! one server-owned transaction, so malformed or interrupted requests cannot
//! duplicate or lose an item.

mod warehouse;
pub(crate) use warehouse::store_batch;

use std::fmt;

use chrono::{DateTime, Local, NaiveDate, Utc};
use xlqy3_shared::models::{Inventory, ItemContainer, ItemSlot, PlayerState, Profession};

use crate::items::{ItemCatalogue, SOURCE_STACKABLE_KIND_MIN, SOURCE_STACK_LIMIT};

pub const SOURCE_QUICK_KIND_MIN: u8 = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryError(pub &'static str);

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for InventoryError {}

type InventoryResult<T> = Result<T, InventoryError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemChange {
    pub name: String,
    pub quantity: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddOutcome {
    pub slot: u16,
    pub merged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceReceiveOutcome {
    Bag(AddOutcome),
    Cursor {
        hidden_before: usize,
    },
    /// Full bag while the assistant runs: `销毁物品` deleted the new node.
    Destroyed,
    /// Full bag while the assistant runs, but `DestroyItem` refused; the node
    /// stays hidden in `m_PickItem` and the cursor is untouched.
    DestroyRefused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseOutcome {
    pub item: ItemChange,
    pub resources_pending: [i32; 3],
    pub script: Option<ItemScriptUse>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemScriptUse {
    pub container: ItemContainer,
    pub slot: u16,
    pub selected_item: ItemSlot,
    pub script_file: String,
    pub delay_ticks: u8,
}

pub fn consume_script_item(
    player: &mut PlayerState,
    intent: &ItemScriptUse,
) -> InventoryResult<ItemChange> {
    let selected = slots(&player.inventory, intent.container)?
        .get(usize::from(intent.slot))
        .ok_or(InventoryError("invalid-source-slot"))?
        .as_ref()
        .ok_or(InventoryError("empty-source-slot"))?;
    if selected != &intent.selected_item {
        return Err(InventoryError("item-use-selection-changed"));
    }
    consume_one(&mut player.inventory, intent.container, intent.slot);
    Ok(ItemChange {
        name: intent.selected_item.name.clone(),
        quantity: 1,
    })
}

/// Selected-client `KmSpc::FindItem(Name, 1)` order used by skill casting.
///
/// Equipment, craft, sale, store, trade, and the cursor are intentionally not
/// searched. The source compares the display name and does not apply the item
/// lock or date gate on this path.
pub(crate) fn has_skill_cast_item(player: &PlayerState, name: &str) -> bool {
    name.is_empty()
        || player
            .inventory
            .bag
            .iter()
            .chain(&player.inventory.quick)
            .flatten()
            .any(|item| item.name == name && item.quantity > 0)
}

/// Consume the first exact-name carry item, followed by the quick-item list.
pub(crate) fn consume_skill_cast_item(
    player: &mut PlayerState,
    name: &str,
) -> InventoryResult<Option<ItemChange>> {
    if name.is_empty() {
        return Ok(None);
    }
    let mut next = player.inventory.clone();
    next.normalize_source_item_order();
    let selected = next
        .source_ordered_bag_indices()
        .into_iter()
        .find(|index| {
            next.bag[*index]
                .as_ref()
                .is_some_and(|item| item.name == name && item.quantity > 0)
        })
        .map(|index| (ItemContainer::Bag, index))
        .or_else(|| {
            next.source_ordered_quick_indices()
                .into_iter()
                .find(|index| {
                    next.quick[*index]
                        .as_ref()
                        .is_some_and(|item| item.name == name && item.quantity > 0)
                })
                .map(|index| (ItemContainer::Quick, index))
        });
    if let Some((container, index)) = selected {
        let slot = u16::try_from(index).map_err(|_| InventoryError("invalid-source-slot"))?;
        consume_one(&mut next, container, slot);
        player.inventory = next;
        return Ok(Some(ItemChange {
            name: name.to_string(),
            quantity: 1,
        }));
    }
    Err(InventoryError("skill-cast-item-missing"))
}

pub fn source_local_day() -> i32 {
    day_number(Local::now().date_naive())
}

/// Resolve the selected host's local calendar day from an injected Unix clock.
/// Production passes the system-backed simulation clock; deterministic E2E
/// worlds pass their controlled clock, so the original minute-boundary daily
/// reset can be tested without waiting for a real midnight.
pub fn source_local_day_at(unix_ms: u64) -> i32 {
    day_number(source_local_datetime_at(unix_ms).date_naive())
}

/// Convert the injected gameplay Unix clock to the selected server's local
/// wall time. Source `CheckTime`, `DayOfWeek`, daily resets, and automatic
/// activities all read this same host-local clock.
pub fn source_local_datetime_at(unix_ms: u64) -> DateTime<Local> {
    let unix_ms = i64::try_from(unix_ms).unwrap_or(i64::MAX);
    DateTime::<Utc>::from_timestamp_millis(unix_ms)
        .expect("simulation Unix milliseconds fit chrono")
        .with_timezone(&Local)
}

pub fn day_number(date: NaiveDate) -> i32 {
    date.signed_duration_since(NaiveDate::from_ymd_opt(1970, 1, 1).expect("valid Unix epoch date"))
        .num_days()
        .try_into()
        .expect("source calendar day fits i32")
}

pub fn date_from_day_number(day: i32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(1970, 1, 1)?.checked_add_signed(chrono::Duration::days(i64::from(day)))
}

mod source_overflow;

#[cfg(test)]
mod preparation_tests;

#[cfg(test)]
mod potion_scaling_tests;

#[cfg(test)]
mod day_tests {
    #[test]
    fn injected_unix_clock_advances_the_source_local_calendar_day() {
        // Arrange
        let noon_utc = 1_788_350_400_000_u64;

        // Act
        let first = super::source_local_day_at(noon_utc);
        let second = super::source_local_day_at(noon_utc + 86_400_000);

        // Assert
        assert_eq!(second, first + 1);
    }
}

pub fn is_expired(slot: &ItemSlot, today: i32) -> bool {
    slot.expires_at_day != 0 && slot.expires_at_day < today
}

/// Reproduce server `AddItemDate` over the seven item lists visited by the
/// selected Windows host. The source cursor item (`m_PickItem`) is
/// intentionally absent. Preflight every dated item so an out-of-range web
/// representation cannot leave a partially shifted transaction.
pub fn shift_source_item_dates(inventory: &mut Inventory, days: i32) -> InventoryResult<usize> {
    let can_shift = inventory
        .bag
        .iter()
        .chain(&inventory.equip)
        .chain(&inventory.quick)
        .chain(&inventory.store)
        .chain(&inventory.trade)
        .chain(&inventory.sale)
        .chain(&inventory.craft)
        .flatten()
        .filter(|item| item.expires_at_day != 0)
        .all(|item| item.expires_at_day.checked_add(days).is_some());
    if !can_shift {
        return Err(InventoryError("source-item-date-overflow"));
    }

    let mut shifted = 0;
    if days != 0 {
        for places in [
            &mut inventory.bag,
            &mut inventory.equip,
            &mut inventory.quick,
            &mut inventory.store,
            &mut inventory.trade,
            &mut inventory.sale,
            &mut inventory.craft,
        ] {
            places.edit_where(
                |item| item.expires_at_day != 0,
                |cell| {
                    cell.as_mut().unwrap().expires_at_day += days;
                    shifted += 1;
                },
            );
        }
    }
    Ok(shifted)
}

pub(crate) fn source_profession(profession: Profession) -> i32 {
    // ItemList.txt: 1=释家, 2=儒家, 3=道家. The shared wire enum keeps
    // the older application ordering where Taoist precedes Scholar.
    match profession {
        Profession::None => 0,
        Profession::Buddhist => 1,
        Profession::Scholar => 2,
        Profession::Taoist => 3,
    }
}

pub fn can_merge(left: &ItemSlot, right: &ItemSlot) -> bool {
    left.kind >= SOURCE_STACKABLE_KIND_MIN
        && right.kind >= SOURCE_STACKABLE_KIND_MIN
        && left.kind == right.kind
        && left.name == right.name
        && left.bound == right.bound
        && left.expires_at_day == right.expires_at_day
        && left.item_class == right.item_class
        && left.quality == right.quality
        && left
            .quantity
            .checked_add(right.quantity)
            .is_some_and(|quantity| quantity <= SOURCE_STACK_LIMIT)
}

fn slots(
    inventory: &Inventory,
    container: ItemContainer,
) -> InventoryResult<&xlqy3_shared::slot_pages::SlotPages> {
    match container {
        ItemContainer::Bag => Ok(&inventory.bag),
        ItemContainer::Quick => Ok(&inventory.quick),
        ItemContainer::Craft => Ok(&inventory.craft),
        ItemContainer::Sale => Ok(&inventory.sale),
        ItemContainer::Store => Ok(&inventory.store),
        // `m_TradeItem` keeps received/unreturned trade items; the source
        // client takes them out by dragging. Only insertion is trade-owned.
        ItemContainer::Trade => Ok(&inventory.trade),
        ItemContainer::Cursor => Err(InventoryError("cursor-slot-operation-required")),
        ItemContainer::Equip => Err(InventoryError("equipment-operation-required")),
        ItemContainer::Unspecified => Err(InventoryError("invalid-container")),
    }
}

fn slots_mut(
    inventory: &mut Inventory,
    container: ItemContainer,
) -> InventoryResult<&mut xlqy3_shared::slot_pages::SlotPages> {
    match container {
        ItemContainer::Bag => Ok(&mut inventory.bag),
        ItemContainer::Quick => Ok(&mut inventory.quick),
        ItemContainer::Craft => Ok(&mut inventory.craft),
        ItemContainer::Sale => Ok(&mut inventory.sale),
        ItemContainer::Store => Ok(&mut inventory.store),
        ItemContainer::Trade => Ok(&mut inventory.trade),
        ItemContainer::Cursor => Err(InventoryError("cursor-slot-operation-required")),
        ItemContainer::Equip => Err(InventoryError("equipment-operation-required")),
        ItemContainer::Unspecified => Err(InventoryError("invalid-container")),
    }
}

fn slot(
    inventory: &Inventory,
    container: ItemContainer,
    index: u16,
) -> InventoryResult<&Option<ItemSlot>> {
    if container == ItemContainer::Cursor {
        return (index == 0)
            .then_some(&inventory.cursor)
            .ok_or(InventoryError("invalid-source-slot"));
    }
    slots(inventory, container)?
        .get(usize::from(index))
        .ok_or(InventoryError("invalid-source-slot"))
}

fn slot_mut(
    inventory: &mut Inventory,
    container: ItemContainer,
    index: u16,
) -> InventoryResult<&mut Option<ItemSlot>> {
    if container == ItemContainer::Cursor {
        return (index == 0)
            .then_some(&mut inventory.cursor)
            .ok_or(InventoryError("invalid-destination-slot"));
    }
    slots_mut(inventory, container)?
        .get_mut(usize::from(index))
        .ok_or(InventoryError("invalid-destination-slot"))
}

fn validate_destination(
    container: ItemContainer,
    item: &ItemSlot,
    catalogue: &ItemCatalogue,
) -> InventoryResult<()> {
    if container == ItemContainer::Trade {
        // Placing an item into the trade list is a direct-trade offer, never
        // a generic move; taking one out is an ordinary move.
        return Err(InventoryError("trade-operation-required"));
    }
    if container == ItemContainer::Quick && item.kind < SOURCE_QUICK_KIND_MIN {
        return Err(InventoryError("quick-items-only"));
    }
    if container == ItemContainer::Sale {
        let definition = catalogue
            .validate_slot(item)
            .map_err(|_| InventoryError("invalid-source-item"))?;
        if item.bound {
            // SaleItem.cpp:205-208.
            return Err(InventoryError("sale-bound-item"));
        }
        if item.kind == 14 {
            return Err(InventoryError("task-item"));
        }
        if !crate::quest_ring::may_change_hands(item, definition) {
            return Err(InventoryError("item-cannot-be-traded"));
        }
    }
    Ok(())
}

fn validate_geometry(inventory: &Inventory) -> InventoryResult<()> {
    if inventory.has_source_geometry() {
        Ok(())
    } else {
        Err(InventoryError("invalid-inventory-geometry"))
    }
}

/// Bind an item nobody may trade (`always_bound_items` of
/// the 3.0 economy settings). Returns whether it was not bound before.
pub(crate) fn bind_untradable(item: &mut ItemSlot) -> bool {
    let names = &crate::v3_config::current().economy.always_bound_items;
    let binds = !item.bound && names.contains(&item.name);
    item.bound |= binds;
    binds
}

/// Add one complete source stack. Like `KsItemList::MergeItem`, this never
/// partially fills a stack: it merges only when the entire incoming stack fits,
/// otherwise it occupies one empty bag slot.
pub fn add_to_bag(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    mut item: ItemSlot,
) -> InventoryResult<AddOutcome> {
    validate_geometry(inventory)?;
    catalogue
        .validate_slot(&item)
        .map_err(|_| InventoryError("invalid-source-item"))?;
    bind_untradable(&mut item);
    let mut next = inventory.clone();
    next.normalize_source_item_order();

    for index in next.source_ordered_bag_indices() {
        let destination = &next.bag[index];
        if destination
            .as_ref()
            .is_some_and(|existing| can_merge(existing, &item))
        {
            next.bag[index].as_mut().expect("checked stack").quantity += item.quantity;
            *inventory = next;
            return Ok(AddOutcome {
                slot: index as u16,
                merged: true,
            });
        }
    }
    let Some(index) = next.bag.iter().position(Option::is_none) else {
        return Err(InventoryError("inventory-full"));
    };
    next.prepare_source_item_for_insert(&mut item);
    let source_instance_id = item.source_instance_id;
    next.bag[index] = Some(item);
    next.note_source_item_appended(ItemContainer::Bag, source_instance_id);
    *inventory = next;
    Ok(AddOutcome {
        slot: index as u16,
        merged: false,
    })
}

/// Reproduce the selected client's `RecvSpcGetItem` path for one server-side
/// `m_PickItem` node.
///
/// The client attempts a whole-stack carry merge, then the first free carry
/// rectangle. If both fail it points its one cursor at the newly received
/// node. A previously pointed node is not deleted by the server: it remains
/// earlier in `KsSpc::m_PickItem`, invisible to the client until
/// `SavePickItem`. Preserve that hidden prefix so a full bag can never turn a
/// global/task reward into a rejected or lost transaction.
///
/// While the assistant runs, the same client instead destroys the unplaced
/// node (`GameMain.cpp:2369-2375`); see [`source_overflow`].
pub fn receive_source_item(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    mut item: ItemSlot,
) -> InventoryResult<SourceReceiveOutcome> {
    let received_name = item.name.clone();
    let received_quantity = u64::from(item.quantity);
    bind_untradable(&mut item);
    validate_geometry(inventory)?;
    catalogue
        .validate_slot(&item)
        .map_err(|_| InventoryError("invalid-source-item"))?;

    let mut next = inventory.clone();
    match add_to_bag(&mut next, catalogue, item.clone()) {
        Ok(outcome) => {
            record_source_item_receipt(&mut next, &received_name, received_quantity);
            *inventory = next;
            Ok(SourceReceiveOutcome::Bag(outcome))
        }
        Err(InventoryError("inventory-full")) => {
            use source_overflow::Overflow;
            let context = next.source_receipt_context;
            let is_task_item = catalogue
                .definition(&item.name)
                .is_some_and(|def| def.kind.source_id == 14);
            match source_overflow::classify(context, &item, source_local_day(), is_task_item) {
                Overflow::Cursor => {}
                Overflow::Destroy => {
                    record_source_item_receipt(&mut next, &received_name, received_quantity);
                    *inventory = next;
                    return Ok(SourceReceiveOutcome::Destroyed);
                }
                Overflow::HiddenRefused => {
                    next.prepare_source_item_for_insert(&mut item);
                    next.pending_pick_items.push(item);
                    record_source_item_receipt(&mut next, &received_name, received_quantity);
                    *inventory = next;
                    return Ok(SourceReceiveOutcome::DestroyRefused);
                }
            }
            next.prepare_source_item_for_insert(&mut item);
            if let Some(previous) = next.cursor.take() {
                next.pending_pick_items.push(previous);
            }
            let hidden_before = next.pending_pick_items.len();
            next.cursor = Some(item);
            record_source_item_receipt(&mut next, &received_name, received_quantity);
            *inventory = next;
            Ok(SourceReceiveOutcome::Cursor { hidden_before })
        }
        Err(error) => Err(error),
    }
}

/// Source new-item receipt for call sites whose existing placement policy is
/// bag-only. Keep that policy intact while distinguishing the receive event
/// from ordinary inventory moves that also use `add_to_bag`.
pub(crate) fn receive_source_item_to_bag(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    item: ItemSlot,
) -> InventoryResult<AddOutcome> {
    let name = item.name.clone();
    let quantity = u64::from(item.quantity);
    let outcome = add_to_bag(inventory, catalogue, item)?;
    record_source_item_receipt(inventory, &name, quantity);
    Ok(outcome)
}

/// Called only for source item-receipt events, not bag moves or full inventory
/// packets. Allocate before publication; discarded transactions may leave gaps.
pub(crate) fn record_source_item_receipt(inventory: &mut Inventory, name: &str, quantity: u64) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_RECEIPT_ID: AtomicU64 = AtomicU64::new(1);
    if quantity == 0 {
        return;
    }
    let id = NEXT_RECEIPT_ID
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .expect("source item receipt identity exhausted");
    inventory
        .source_item_receipts
        .push(xlqy3_shared::models::SourceItemReceipt {
            id,
            name: name.to_owned(),
            quantity,
        });
}

/// Append one source item to `KsSpc::m_PickItem` while no client link exists.
///
/// `BuyItemForMap` traverses linkless offline-managed characters without
/// checking `m_Link`. `AddSpcItem` still creates and appends the item, but no
/// Windows client is present to run the merge/place receipt. Keep the newest
/// node as the durable cursor analogue and retain every older node in source
/// list order for the existing save/reconnect recovery path.
pub fn queue_source_pick_item(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    mut item: ItemSlot,
) -> InventoryResult<()> {
    validate_geometry(inventory)?;
    catalogue
        .validate_slot(&item)
        .map_err(|_| InventoryError("invalid-source-item"))?;
    bind_untradable(&mut item);

    let mut next = inventory.clone();
    next.normalize_source_item_order();
    next.prepare_source_item_for_insert(&mut item);
    if let Some(previous) = next.cursor.take() {
        next.pending_pick_items.push(previous);
    }
    next.cursor = Some(item);
    *inventory = next;
    Ok(())
}

/// Move a whole stack, merge it into the destination, or swap both occupied
/// slots. All validation is performed against a clone and committed once.
pub fn move_item(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    from_container: ItemContainer,
    from_slot: u16,
    to_container: ItemContainer,
    to_slot: u16,
) -> InventoryResult<ItemChange> {
    validate_geometry(inventory)?;
    let mut next = inventory.clone();
    next.normalize_source_item_order();
    if from_container == to_container && from_slot == to_slot {
        let item = slot(&next, from_container, from_slot)?
            .as_ref()
            .ok_or(InventoryError("empty-source-slot"))?;
        catalogue
            .validate_slot(item)
            .map_err(|_| InventoryError("invalid-source-item"))?;
        validate_destination(from_container, item, catalogue)?;
        return Ok(ItemChange {
            name: item.name.clone(),
            quantity: item.quantity,
        });
    }

    let mut moving = slot_mut(&mut next, from_container, from_slot)?
        .take()
        .ok_or(InventoryError("empty-source-slot"))?;
    next.note_source_item_removed(moving.source_instance_id);
    catalogue
        .validate_slot(&moving)
        .map_err(|_| InventoryError("invalid-source-item"))?;
    validate_destination(to_container, &moving, catalogue)?;
    let crosses_sale = from_container == ItemContainer::Sale || to_container == ItemContainer::Sale;
    if crosses_sale {
        moving.sale_price = 0;
    }

    let can_merge_destination = slot(&next, to_container, to_slot)?
        .as_ref()
        .is_some_and(|existing| can_merge(existing, &moving));
    if can_merge_destination {
        slot_mut(&mut next, to_container, to_slot)?
            .as_mut()
            .expect("checked stack")
            .quantity += moving.quantity;
    } else {
        if let Some(swapped) = slot(&next, to_container, to_slot)?.as_ref() {
            catalogue
                .validate_slot(swapped)
                .map_err(|_| InventoryError("invalid-source-item"))?;
            validate_destination(from_container, swapped, catalogue)?;
        }
        let swapped = slot_mut(&mut next, to_container, to_slot)?.take();
        if let Some(swapped) = swapped.as_ref() {
            next.note_source_item_removed(swapped.source_instance_id);
        }
        *slot_mut(&mut next, to_container, to_slot)? = Some(moving.clone());
        next.note_source_item_appended(to_container, moving.source_instance_id);
        *slot_mut(&mut next, from_container, from_slot).expect("source index was validated") =
            swapped;
        if let Some(swapped) = slot(&next, from_container, from_slot)?.as_ref() {
            next.note_source_item_appended(from_container, swapped.source_instance_id);
        }
    }
    if crosses_sale {
        if let Some(swapped) = slot_mut(&mut next, from_container, from_slot)?.as_mut() {
            swapped.sale_price = 0;
        }
        if let Some(placed) = slot_mut(&mut next, to_container, to_slot)?.as_mut() {
            placed.sale_price = 0;
        }
    }
    *inventory = next;
    Ok(ItemChange {
        name: moving.name,
        quantity: moving.quantity,
    })
}

/// Compact all bag items into the lowest global slots. The authoritative
/// traversal order is preserved, so sorting changes presentation geometry but
/// never silently changes which stack is encountered first by source logic.
pub fn sort_bag(inventory: &mut Inventory) -> InventoryResult<usize> {
    validate_geometry(inventory)?;
    let mut next = inventory.clone();
    next.normalize_source_item_order();
    let ordered_indices = next.source_ordered_bag_indices();
    let moved = ordered_indices
        .iter()
        .enumerate()
        .filter(|(destination, source)| *destination != **source)
        .count();
    let ordered_items: Vec<ItemSlot> = ordered_indices
        .into_iter()
        .filter_map(|index| next.bag[index].take())
        .collect();
    next.bag.fill(None);
    for (index, item) in ordered_items.into_iter().enumerate() {
        next.bag[index] = Some(item);
    }
    // Identities did not change; normalize keeps their established traversal
    // sequence while validating old persisted metadata.
    next.normalize_source_item_order();
    *inventory = next;
    Ok(moved)
}

/// Split a bag stack directly into an empty bag slot. This is the atomic web
/// equivalent of the Windows cursor-held split item.
pub fn split_item(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    from_slot: u16,
    quantity: u16,
    to_slot: u16,
) -> InventoryResult<ItemChange> {
    validate_geometry(inventory)?;
    if from_slot == to_slot {
        return Err(InventoryError("same-slot"));
    }
    let mut next = inventory.clone();
    next.normalize_source_item_order();
    if next
        .bag
        .get(usize::from(to_slot))
        .ok_or(InventoryError("invalid-destination-slot"))?
        .is_some()
    {
        return Err(InventoryError("destination-occupied"));
    }
    let source = next
        .bag
        .get_mut(usize::from(from_slot))
        .ok_or(InventoryError("invalid-source-slot"))?
        .as_mut()
        .ok_or(InventoryError("empty-source-slot"))?;
    catalogue
        .validate_slot(source)
        .map_err(|_| InventoryError("invalid-source-item"))?;
    if source.kind < SOURCE_STACKABLE_KIND_MIN || source.quantity < 2 {
        return Err(InventoryError("not-splittable"));
    }
    if quantity == 0 || quantity >= source.quantity {
        return Err(InventoryError("invalid-quantity"));
    }
    let mut split = source.clone();
    split.quantity = quantity;
    split.source_instance_id = 0;
    source.quantity -= quantity;
    next.prepare_source_item_for_insert(&mut split);
    let source_instance_id = split.source_instance_id;
    next.bag[usize::from(to_slot)] = Some(split.clone());
    next.note_source_item_appended(ItemContainer::Bag, source_instance_id);
    *inventory = next;
    Ok(ItemChange {
        name: split.name,
        quantity,
    })
}

/// Older clients have no confirmation stamp and cannot translate new reason codes.
pub(crate) fn missing_discard_guard() -> &'static str {
    xlqy3_shared::tr!("未收到物品确认信息，请更新客户端并重新登录。")
}

/// Check the confirmed stack inside the same world job as the destructive operation.
pub(crate) fn discard_if_current(
    guard: u64,
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    slot: u16,
    quantity: u16,
    today: i32,
) -> InventoryResult<ItemChange> {
    if guard == 0 {
        return Err(InventoryError(missing_discard_guard()));
    }
    if !player
        .inventory
        .bag
        .get(usize::from(slot))
        .and_then(Option::as_ref)
        .is_some_and(|item| item.discard_guard() == guard)
    {
        return Err(InventoryError("stale-discard"));
    }
    discard_item(player, catalogue, slot, quantity, today)
}

/// The ordinary Windows UI's "drop" action destroys a whole selected stack;
/// it does not create a floor item. A player must split first to destroy only
/// part of a stack.
pub fn discard_item(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    bag_slot: u16,
    quantity: u16,
    today: i32,
) -> InventoryResult<ItemChange> {
    validate_geometry(&player.inventory)?;
    if player.item_lock {
        return Err(InventoryError("item-lock"));
    }
    let mut next = player.inventory.clone();
    next.normalize_source_item_order();
    let item = next
        .bag
        .get(usize::from(bag_slot))
        .ok_or(InventoryError("invalid-source-slot"))?
        .as_ref()
        .ok_or(InventoryError("empty-source-slot"))?;
    let definition = catalogue
        .validate_slot(item)
        .map_err(|_| InventoryError("invalid-source-item"))?;
    if quantity == 0 || quantity != item.quantity {
        return Err(InventoryError("whole-stack-required"));
    }
    if !definition.behavior.can_drop {
        return Err(InventoryError("item-cannot-be-discarded"));
    }
    if item.bound {
        return Err(InventoryError("bound-item"));
    }
    if item.item_class != 0 {
        return Err(InventoryError("class-item"));
    }
    if item.cash_shop && !is_expired(item, today) {
        return Err(InventoryError("cash-shop-item-not-expired"));
    }
    let removed = item.clone();
    next.bag[usize::from(bag_slot)] = None;
    next.note_source_item_removed(removed.source_instance_id);
    player.inventory = next;
    Ok(ItemChange {
        name: removed.name,
        quantity: removed.quantity,
    })
}

fn consume_one(inventory: &mut Inventory, container: ItemContainer, slot: u16) {
    inventory.normalize_source_item_order();
    let destination = slots_mut(inventory, container)
        .expect("validated container")
        .get_mut(usize::from(slot))
        .expect("validated slot");
    let item = destination.as_mut().expect("validated item");
    item.quantity -= 1;
    if item.quantity == 0 {
        let source_instance_id = item.source_instance_id;
        *destination = None;
        inventory.note_source_item_removed(source_instance_id);
    }
}

/// Use one selected item. The caller owns movement/action-state transitions;
/// this function owns all item requirements, cooldown, effects, and removal.
pub fn use_item(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    container: ItemContainer,
    slot: u16,
    today: i32,
) -> InventoryResult<UseOutcome> {
    validate_geometry(&player.inventory)?;
    player.inventory.normalize_source_item_order();
    if !matches!(container, ItemContainer::Bag | ItemContainer::Quick) {
        return Err(InventoryError("item-use-container-forbidden"));
    }
    if player.dead {
        return Err(InventoryError("dead"));
    }
    if player.is_mounted() {
        return Err(InventoryError("item-use-mounted"));
    }
    if player.pending_item_use.is_some() {
        return Err(InventoryError("item-use-pending"));
    }
    if player.effects.item_use_cooldown > 0 {
        return Err(InventoryError("item-cooldown"));
    }

    // RecvUseItem starts the shared timer before it resolves or validates the
    // requested source item. Keep that observable rejection behavior.
    player.effects.item_use_cooldown = 1;
    let item = slots(&player.inventory, container)?
        .get(usize::from(slot))
        .ok_or(InventoryError("invalid-source-slot"))?
        .as_ref()
        .ok_or(InventoryError("empty-source-slot"))?
        .clone();
    validate_destination(container, &item, catalogue)?;
    let definition = catalogue
        .validate_slot(&item)
        .map_err(|_| InventoryError("invalid-source-item"))?;
    if is_expired(&item, today) {
        return Err(InventoryError("expired"));
    }
    // `KmEquip::UseItem` never sends equipment (source kinds 0..=8) through
    // the consumable path. Those rows use the distinct Equip command, whose
    // authority owns sex/profession/level/attribute validation. Reject a
    // forged UseItem packet by classification before reporting an unrelated
    // wear requirement from an action that cannot wear the item.
    if definition.kind.equipment {
        return Err(InventoryError("item-requires-equip-action"));
    }
    if definition.requirements.gender != 0
        && definition.requirements.gender != i32::from(player.gender as u8) + 1
    {
        return Err(InventoryError("sex-requirement"));
    }
    if definition.requirements.profession != 0
        && definition.requirements.profession != source_profession(player.profession)
    {
        return Err(InventoryError("profession-requirement"));
    }
    if definition.requirements.level > i32::from(player.level) {
        return Err(InventoryError("level-requirement"));
    }
    if player.pk != 0 && item.name.contains('符') {
        return Err(InventoryError("pk-charm-restriction"));
    }
    if player.on_sale && matches!(item.kind, 14 | 15) {
        return Err(InventoryError("vending"));
    }

    // XLQY 3.0 config-driven timed death-immunity pill (`免死丹`):
    // consumes 1 pill and activates the persisted death-immunity buff on
    // `PlayerState`. Strictly refuses a second use while the buff is active.
    if crate::v3_rules::is_death_immunity_pill(&item.name) {
        if player.on_sale {
            return Err(InventoryError("vending"));
        }
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        match crate::v3_rules::activate_death_immunity_pill(player, &item.name, now_ms) {
            Ok(_) => {
                consume_one(&mut player.inventory, container, slot);
                return Ok(UseOutcome {
                    item: ItemChange {
                        name: item.name,
                        quantity: 1,
                    },
                    resources_pending: [0; 3],
                    script: None,
                });
            }
            Err(crate::v3_rules::DeathImmunityUseError::AlreadyActive { .. }) => {
                return Err(InventoryError("death-immunity-already-active"));
            }
            Err(crate::v3_rules::DeathImmunityUseError::NotDeathImmunityPill) => {}
        }
    }

    let mut resources_pending = [0; 3];
    match item.kind {
        11 => {
            // docs/potion-scaling-design.md: max(flat, pct × current max),
            // from the maxima before the use; the source timed model below
            // (pending total, rate overwritten by the latest potion) is kept.
            resources_pending = catalogue.restore_amounts(
                definition,
                [player.life_max, player.thew_max, player.mana_max],
            );
            for (index, amount) in resources_pending.into_iter().enumerate() {
                player.effects.food_total[index] =
                    player.effects.food_total[index].saturating_add(amount);
                player.effects.food_per_second[index] =
                    amount / definition.behavior.duration_seconds.max(1);
            }
        }
        12 => {
            player.effects.pet_food_total = player
                .effects
                .pet_food_total
                .saturating_add(definition.stats.life);
            player.effects.pet_food_per_second =
                definition.stats.life / definition.behavior.duration_seconds.max(1);
        }
        // ITEM-02: KmEquip::UseItem (Equip.cpp:626-678) handles only food,
        // pet food and task/object items, so the client never sends a use for
        // a 符纸-kind item (13: 符纸, 画魂纸, 桃木纸) and the server's
        // `ITEM_CHARM: Item->UseItem(Num)` is unreachable. Refuse rather
        // than consume one for no effect.
        13 => return Err(InventoryError("item-not-usable")),
        14 | 15 => {
            if definition.behavior.client_use_mode.is_none() {
                return Err(InventoryError("item-not-client-usable"));
            }
            // KmEquip::UseItem (Equip.cpp:653-659): a 符 starts its 4 s
            // "准备使用" only from NPC_STAND; otherwise the client logs
            // 只有在站立状态才能使用该物品 and sends nothing.
            let delayed = item.name.contains('符');
            if delayed
                && !matches!(
                    player.entity_state,
                    xlqy3_shared::models::EntityState::Unspecified
                        | xlqy3_shared::models::EntityState::Stand
                )
            {
                return Err(InventoryError("item-use-requires-stand"));
            }
            let script_file = definition
                .behavior
                .script_file
                .clone()
                .ok_or(InventoryError("item-script-missing-path"))?;
            return Ok(UseOutcome {
                item: ItemChange {
                    name: item.name.clone(),
                    quantity: 0,
                },
                resources_pending,
                script: Some(ItemScriptUse {
                    container,
                    slot,
                    selected_item: item.clone(),
                    script_file,
                    delay_ticks: if delayed { 4 } else { 0 },
                }),
            });
        }
        _ => return Err(InventoryError("item-not-usable")),
    }
    consume_one(&mut player.inventory, container, slot);
    Ok(UseOutcome {
        item: ItemChange {
            name: item.name,
            quantity: 1,
        },
        resources_pending,
        script: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn catalogue() -> ItemCatalogue {
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("source items")
    }

    #[test]
    fn using_a_charm_paper_kind_item_is_refused_and_keeps_it() {
        // Arrange (ITEM-02): 符纸 / 画魂纸 / 桃木纸 are source kind 13.
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        player.inventory.bag[0] = Some(catalogue.new_slot("符纸", 3).unwrap());
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().kind, 13);

        // Act
        let result = use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000);

        // Assert
        assert_eq!(result.err(), Some(InventoryError("item-not-usable")));
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 3);
    }

    #[test]
    fn items_left_in_the_trade_list_can_be_taken_but_not_placed() {
        // Arrange
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        inventory.trade[2] = Some(catalogue.new_slot("小还丹", 3).unwrap());

        // Act
        let taken = move_item(
            &mut inventory,
            &catalogue,
            ItemContainer::Trade,
            2,
            ItemContainer::Bag,
            0,
        );
        let placed = move_item(
            &mut inventory,
            &catalogue,
            ItemContainer::Bag,
            0,
            ItemContainer::Trade,
            5,
        );

        // Assert
        assert!(taken.is_ok());
        assert!(inventory.trade[2].is_none());
        assert_eq!(placed, Err(InventoryError("trade-operation-required")));
        assert_eq!(inventory.bag[0].as_ref().unwrap().name, "小还丹");
    }

    #[test]
    fn source_receive_enqueues_actual_stack_quantity_while_plain_bag_insert_does_not() {
        // Arrange
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        add_to_bag(
            &mut inventory,
            &catalogue,
            catalogue.new_slot("小还丹", 3).unwrap(),
        )
        .unwrap();
        assert!(inventory.source_item_receipts.is_empty());

        // Act
        let outcome = receive_source_item_to_bag(
            &mut inventory,
            &catalogue,
            catalogue.new_slot("小还丹", 4).unwrap(),
        )
        .unwrap();

        // Assert: merged stack total is seven, but this receipt is only four.
        assert!(outcome.merged);
        assert_eq!(inventory.source_item_receipts.len(), 1);
        assert_eq!(inventory.source_item_receipts[0].name, "小还丹");
        assert_eq!(inventory.source_item_receipts[0].quantity, 4);
    }

    #[test]
    fn invalid_source_receive_emits_no_receipt_and_leaves_inventory_unchanged() {
        // Arrange
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        let mut invalid = catalogue.new_slot("小还丹", 1).unwrap();
        invalid.name = "not-a-source-item".into();
        let before = serde_json::to_string(&inventory).unwrap();

        // Act
        let result = receive_source_item(&mut inventory, &catalogue, invalid);

        // Assert
        assert!(result.is_err());
        assert!(inventory.source_item_receipts.is_empty());
        assert_eq!(serde_json::to_string(&inventory).unwrap(), before);
    }

    #[test]
    fn material_merge_matrix_keeps_class_grade_binding_expiry_and_stack_limit() {
        let items = catalogue();
        let mut a = items.new_slot("铅矿石", 1).unwrap();
        for class in 0..=4 {
            for grade in 0..=4 {
                a.item_class = class;
                a.quality = grade;
                let mut b = a.clone();
                for other_class in 0..=4 {
                    for other_grade in 0..=4 {
                        b.item_class = other_class;
                        b.quality = other_grade;
                        let same = (class, grade) == (other_class, other_grade);
                        assert_eq!(can_merge(&a, &b), same);
                        assert_eq!(can_merge(&b, &a), same);
                    }
                }
            }
        }
        let mut b = a.clone();
        b.bound = !a.bound;
        assert!(!can_merge(&a, &b));
        b.bound = a.bound;
        b.expires_at_day = a.expires_at_day + 1;
        assert!(!can_merge(&a, &b));
        b.expires_at_day = a.expires_at_day;
        b.quantity = SOURCE_STACK_LIMIT - 1;
        assert!(can_merge(&a, &b));
        b.quantity += 1;
        assert!(!can_merge(&a, &b));
        b.quantity = 1;
        b.name = "兔毛".into();
        assert!(!can_merge(&a, &b));
    }

    #[test]
    fn product_geometry_and_whole_stack_merge_are_exact() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        assert_eq!(
            (
                inventory.equip.len(),
                inventory.bag.len(),
                inventory.quick.len(),
                inventory.craft.len(),
                inventory.sale.len(),
                inventory.store.len(),
                inventory.trade.len(),
            ),
            (
                10,
                Inventory::BAG_SLOTS,
                5,
                32,
                64,
                Inventory::STORE_SLOTS,
                24
            )
        );
        let first = catalogue.new_slot("小还丹", 9990).unwrap();
        let second = catalogue.new_slot("小还丹", 10).unwrap();
        assert_eq!(
            add_to_bag(&mut inventory, &catalogue, first).unwrap().slot,
            0
        );
        assert!(
            add_to_bag(&mut inventory, &catalogue, second)
                .unwrap()
                .merged
        );
        assert_eq!(inventory.bag[0].as_ref().unwrap().quantity, 10000);

        let overflow = catalogue.new_slot("小还丹", 1).unwrap();
        let outcome = add_to_bag(&mut inventory, &catalogue, overflow).unwrap();
        assert_eq!((outcome.slot, outcome.merged), (1, false));

        let mut dated = catalogue.new_slot("小还丹", 1).unwrap();
        dated.expires_at_day = 20_000;
        let outcome = add_to_bag(&mut inventory, &catalogue, dated).unwrap();
        assert_eq!((outcome.slot, outcome.merged), (2, false));

        let mut bound = catalogue.new_slot("小还丹", 1).unwrap();
        bound.bound = true;
        let outcome = add_to_bag(&mut inventory, &catalogue, bound).unwrap();
        assert_eq!((outcome.slot, outcome.merged), (3, false));
    }

    #[test]
    fn sort_bag_compacts_all_pages_in_authoritative_traversal_order() {
        let mut inventory = Inventory::default();
        for (slot, id, name) in [(5, 11, "五"), (40, 22, "四十"), (199, 33, "一九九")] {
            inventory.bag[slot] = Some(ItemSlot {
                source_instance_id: id,
                name: name.into(),
                quantity: 1,
                ..ItemSlot::default()
            });
        }
        inventory.bag_traversal_order = vec![22, 11, 33].into();

        assert_eq!(sort_bag(&mut inventory), Ok(3));
        assert_eq!(
            inventory
                .bag
                .iter()
                .take(3)
                .map(|slot| slot.as_ref().unwrap().name.as_str())
                .collect::<Vec<_>>(),
            ["四十", "五", "一九九"]
        );
        assert!(inventory.bag.iter().skip(3).all(Option::is_none));
        assert_eq!(inventory.bag_traversal_order, [22, 11, 33]);
        assert_eq!(sort_bag(&mut inventory), Ok(0));
    }

    #[test]
    fn source_receive_preserves_the_hidden_pick_list_when_bag_and_cursor_are_full() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        for (index, destination) in inventory.bag.iter_mut().enumerate() {
            let mut item = catalogue.new_slot("小还丹", 1).unwrap();
            item.expires_at_day = 20_000 + index as i32;
            *destination = Some(item);
        }
        inventory.normalize_source_item_order();

        let mut first = catalogue.new_slot("小还丹", 1).unwrap();
        first.expires_at_day = 30_000;
        assert_eq!(
            receive_source_item(&mut inventory, &catalogue, first).unwrap(),
            SourceReceiveOutcome::Cursor { hidden_before: 0 },
        );
        let first_id = inventory.cursor.as_ref().unwrap().source_instance_id;

        let mut second = catalogue.new_slot("小还丹", 1).unwrap();
        second.expires_at_day = 30_001;
        assert_eq!(
            receive_source_item(&mut inventory, &catalogue, second).unwrap(),
            SourceReceiveOutcome::Cursor { hidden_before: 1 },
        );
        assert_eq!(inventory.pending_pick_items.len(), 1);
        assert_eq!(
            inventory.pending_pick_items[0].source_instance_id, first_id,
            "the overwritten Windows cursor node remains first in m_PickItem",
        );
        let second_id = inventory.cursor.as_ref().unwrap().source_instance_id;
        assert_ne!(first_id, second_id);
        assert_eq!(inventory.source_item_receipts.len(), 2);
        assert_eq!(inventory.source_item_receipts[0].name, "小还丹");
        assert_eq!(inventory.source_item_receipts[0].quantity, 1);
        assert_ne!(
            inventory.source_item_receipts[0].id,
            inventory.source_item_receipts[1].id
        );

        inventory.bag[0] = None;
        inventory.note_source_item_removed(
            inventory
                .bag_traversal_order
                .first()
                .copied()
                .unwrap_or_default(),
        );
        assert!(inventory.recover_source_cursor_into_bag());
        assert_eq!(
            inventory.source_item_receipts.len(),
            2,
            "cursor recovery is not a new source receipt"
        );
        assert_eq!(
            inventory.bag[0].as_ref().unwrap().source_instance_id,
            first_id,
        );
        assert!(inventory.pending_pick_items.is_empty());
        assert_eq!(
            inventory.cursor.as_ref().unwrap().source_instance_id,
            second_id,
            "an unplaceable later node stays durable instead of being lost",
        );
    }

    #[test]
    fn linkless_source_pick_queue_does_not_run_the_connected_client_merge() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        add_to_bag(
            &mut inventory,
            &catalogue,
            catalogue.new_slot("喜糖", 3).unwrap(),
        )
        .unwrap();
        let first = catalogue.new_slot("喜糖", 1).unwrap();
        queue_source_pick_item(&mut inventory, &catalogue, first).unwrap();
        let first_id = inventory.cursor.as_ref().unwrap().source_instance_id;
        let second = catalogue.new_slot("喜糖", 1).unwrap();
        queue_source_pick_item(&mut inventory, &catalogue, second).unwrap();

        assert_eq!(inventory.bag[0].as_ref().unwrap().quantity, 3);
        assert_eq!(inventory.pending_pick_items.len(), 1);
        assert_eq!(inventory.pending_pick_items[0].source_instance_id, first_id);
        assert_eq!(inventory.cursor.as_ref().unwrap().name, "喜糖");
        assert!(inventory.recover_source_cursor_into_bag());
        assert_eq!(
            inventory
                .bag
                .iter()
                .flatten()
                .filter(|item| item.name == "喜糖")
                .map(|item| item.quantity)
                .sum::<u16>(),
            5
        );
        assert!(inventory.pending_pick_items.is_empty());
        assert!(inventory.cursor.is_none());
        assert!(
            inventory.source_item_receipts.is_empty(),
            "linkless receipt/recovery never ran the client NM_SPC_GET_ITEM path"
        );
    }

    #[test]
    fn skill_cast_item_search_and_consumption_use_bag_then_quick_order() {
        fn cast_item(quantity: u16) -> ItemSlot {
            ItemSlot {
                name: "符纸".into(),
                quantity,
                ..ItemSlot::default()
            }
        }

        let mut player = PlayerState::default();
        player.inventory.quick[0] = Some(cast_item(2));
        player.inventory.bag[7] = Some(cast_item(1));
        player.inventory.equip[0] = Some(cast_item(9));

        assert!(has_skill_cast_item(&player, "符纸"));
        assert_eq!(
            consume_skill_cast_item(&mut player, "符纸"),
            Ok(Some(ItemChange {
                name: "符纸".into(),
                quantity: 1,
            })),
        );
        assert!(player.inventory.bag[7].is_none());
        assert_eq!(
            player.inventory.quick[0].as_ref().map(|item| item.quantity),
            Some(2),
        );

        consume_skill_cast_item(&mut player, "符纸").expect("consume first quick item");
        assert_eq!(
            player.inventory.quick[0].as_ref().map(|item| item.quantity),
            Some(1),
        );
        consume_skill_cast_item(&mut player, "符纸").expect("consume final quick item");
        assert!(player.inventory.quick[0].is_none());
        assert!(
            !has_skill_cast_item(&player, "符纸"),
            "equipment is not searched by the selected cast-item path",
        );
        assert_eq!(
            consume_skill_cast_item(&mut player, "符纸"),
            Err(InventoryError("skill-cast-item-missing")),
        );
        assert_eq!(consume_skill_cast_item(&mut player, ""), Ok(None));
    }

    #[test]
    fn source_item_date_shift_visits_exactly_seven_persisted_lists_atomically() {
        fn dated(name: &str, day: i32) -> ItemSlot {
            ItemSlot {
                name: name.into(),
                quantity: 1,
                expires_at_day: day,
                ..ItemSlot::default()
            }
        }

        let mut inventory = Inventory::default();
        inventory.bag[0] = Some(dated("携带", 20_000));
        inventory.equip[0] = Some(dated("装备", 20_001));
        inventory.quick[0] = Some(dated("快捷", 20_002));
        inventory.store[0] = Some(dated("仓库", 20_003));
        inventory.trade[0] = Some(dated("交易", 20_004));
        inventory.sale[0] = Some(dated("摆摊", 20_005));
        inventory.craft[0] = Some(dated("合成", 20_006));
        inventory.cursor = Some(dated("鼠标", 20_007));
        inventory.bag[1] = Some(dated("永久", 0));

        assert_eq!(shift_source_item_dates(&mut inventory, 3), Ok(7));
        assert_eq!(
            [
                inventory.bag[0].as_ref().unwrap().expires_at_day,
                inventory.equip[0].as_ref().unwrap().expires_at_day,
                inventory.quick[0].as_ref().unwrap().expires_at_day,
                inventory.store[0].as_ref().unwrap().expires_at_day,
                inventory.trade[0].as_ref().unwrap().expires_at_day,
                inventory.sale[0].as_ref().unwrap().expires_at_day,
                inventory.craft[0].as_ref().unwrap().expires_at_day,
            ],
            [20_003, 20_004, 20_005, 20_006, 20_007, 20_008, 20_009],
        );
        assert_eq!(
            inventory.cursor.as_ref().unwrap().expires_at_day,
            20_007,
            "source m_PickItem is not part of AddItemDate",
        );
        assert_eq!(inventory.bag[1].as_ref().unwrap().expires_at_day, 0);

        inventory.trade[1] = Some(dated("溢出", i32::MAX));
        let before = serde_json::to_value(&inventory).expect("inventory before overflow");
        assert_eq!(
            shift_source_item_dates(&mut inventory, 1),
            Err(InventoryError("source-item-date-overflow")),
        );
        assert_eq!(
            serde_json::to_value(&inventory).expect("inventory after overflow"),
            before,
        );
    }

    #[test]
    fn source_profession_codes_do_not_follow_wire_enum_order() {
        assert_eq!(source_profession(Profession::None), 0);
        assert_eq!(source_profession(Profession::Buddhist), 1);
        assert_eq!(source_profession(Profession::Scholar), 2);
        assert_eq!(source_profession(Profession::Taoist), 3);
    }

    #[test]
    fn high_bag_slots_keep_their_identity_and_out_of_range_operations_are_atomic() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        inventory.bag[0] = Some(catalogue.new_slot("暗龙冠", 1).unwrap());
        inventory.bag[255] = Some(catalogue.new_slot("小还丹", 10).unwrap());
        split_item(&mut inventory, &catalogue, 255, 4, 256).unwrap();
        move_item(
            &mut inventory,
            &catalogue,
            ItemContainer::Bag,
            256,
            ItemContainer::Bag,
            999,
        )
        .unwrap();
        assert_eq!(inventory.bag[0].as_ref().unwrap().name, "暗龙冠");
        assert_eq!(inventory.bag[255].as_ref().unwrap().quantity, 6);
        assert!(inventory.bag[256].is_none());
        assert_eq!(inventory.bag[999].as_ref().unwrap().quantity, 4);
        let before = inventory.clone();
        for bad in [1000, u16::MAX] {
            assert!(split_item(&mut inventory, &catalogue, 999, 1, bad).is_err());
            assert!(move_item(
                &mut inventory,
                &catalogue,
                ItemContainer::Bag,
                bad,
                ItemContainer::Bag,
                0
            )
            .is_err());
            assert_eq!(
                serde_json::to_value(&inventory).unwrap(),
                serde_json::to_value(&before).unwrap()
            );
        }
    }

    #[test]
    fn move_split_swap_and_quick_rules_are_atomic() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        inventory.bag[0] = Some(catalogue.new_slot("小还丹", 10).unwrap());
        inventory.bag[1] = Some(catalogue.new_slot("暗龙冠", 1).unwrap());

        split_item(&mut inventory, &catalogue, 0, 4, 2).unwrap();
        assert_eq!(inventory.bag[0].as_ref().unwrap().quantity, 6);
        assert_eq!(inventory.bag[2].as_ref().unwrap().quantity, 4);
        move_item(
            &mut inventory,
            &catalogue,
            ItemContainer::Bag,
            2,
            ItemContainer::Quick,
            4,
        )
        .unwrap();
        assert!(inventory.bag[2].is_none());
        assert_eq!(inventory.quick[4].as_ref().unwrap().quantity, 4);

        let before = inventory.clone();
        assert_eq!(
            move_item(
                &mut inventory,
                &catalogue,
                ItemContainer::Bag,
                1,
                ItemContainer::Quick,
                0
            ),
            Err(InventoryError("quick-items-only"))
        );
        assert_eq!(inventory.bag, before.bag);
        assert_eq!(inventory.quick, before.quick);
    }

    #[test]
    fn warehouse_batch_is_atomic_and_uses_all_2000_slots() {
        let cat = catalogue();
        let mut inv = Inventory::default();
        let item = cat.new_slot("暗龙冠", 1).unwrap();
        inv.store.fill(Some(item.clone()));
        inv.store[1999] = None;
        inv.bag[999] = Some(item.clone());
        inv.bag[256] = Some(item.clone());
        inv.normalize_source_item_order();
        let a = (999, inv.bag[999].as_ref().unwrap().discard_guard());
        let b = (256, inv.bag[256].as_ref().unwrap().discard_guard());
        let before = inv.clone();
        for bad in [
            vec![],
            vec![a, a],
            vec![a, b],
            vec![a, (256, 0)],
            vec![(1000, a.1)],
            vec![a; 41],
        ] {
            assert!(store_batch(&mut inv, &cat, true, &bad).is_err());
            assert_eq!(before.bag, inv.bag);
            assert_eq!(before.store, inv.store);
        }
        store_batch(&mut inv, &cat, true, &[a]).unwrap();
        assert_eq!(inv.store[1999], before.bag[999]);
        assert!(store_batch(&mut inv, &cat, false, &[(2000, a.1)]).is_err());
        store_batch(&mut inv, &cat, false, &[(1999, a.1)]).unwrap();
        assert_eq!(inv.bag[0], before.bag[999]);
        assert!(inv.store[1999].is_none());
    }

    #[test]
    fn warehouse_batch_merges_stacks_and_rejects_stale_or_replayed_picks() {
        let cat = catalogue();
        let mut inv = Inventory::default();
        let item = cat.new_slot("小还丹", 2).unwrap();
        for slot in 960..1000 {
            inv.bag[slot] = Some(item.clone());
        }
        inv.normalize_source_item_order();
        let picks: Vec<_> = (960..1000)
            .map(|i| (i as u16, inv.bag[i].as_ref().unwrap().discard_guard()))
            .collect();
        inv.bag[999].as_mut().unwrap().quantity = 1;
        assert!(store_batch(&mut inv, &cat, true, &picks).is_err());
        assert!(inv.store.iter().all(Option::is_none));
        inv.bag[999].as_mut().unwrap().quantity = 2;
        store_batch(&mut inv, &cat, true, &picks).unwrap();
        assert!(store_batch(&mut inv, &cat, true, &picks).is_err());
        assert!(inv.bag.iter().all(Option::is_none));
        assert_eq!(inv.store[0].as_ref().unwrap().quantity, 80);
        assert!(inv.source_item_order_normalized());
    }

    #[test]
    fn warehouse_moves_and_swaps_use_the_source_store_container() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        inventory.bag[0] = Some(catalogue.new_slot("小还丹", 10).unwrap());
        inventory.store[63] = Some(catalogue.new_slot("暗龙冠", 1).unwrap());

        move_item(
            &mut inventory,
            &catalogue,
            ItemContainer::Bag,
            0,
            ItemContainer::Store,
            0,
        )
        .unwrap();
        assert!(inventory.bag[0].is_none());
        assert_eq!(inventory.store[0].as_ref().unwrap().quantity, 10);

        move_item(
            &mut inventory,
            &catalogue,
            ItemContainer::Store,
            63,
            ItemContainer::Bag,
            1,
        )
        .unwrap();
        assert!(inventory.store[63].is_none());
        assert_eq!(inventory.bag[1].as_ref().unwrap().name, "暗龙冠");

        move_item(
            &mut inventory,
            &catalogue,
            ItemContainer::Store,
            0,
            ItemContainer::Bag,
            1,
        )
        .unwrap();
        assert_eq!(inventory.bag[1].as_ref().unwrap().name, "小还丹");
        assert_eq!(inventory.store[0].as_ref().unwrap().name, "暗龙冠");
    }

    #[test]
    fn carry_moves_and_swaps_append_nodes_in_windows_gesture_order() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        for _ in 0..3 {
            add_to_bag(
                &mut inventory,
                &catalogue,
                catalogue.new_slot("暗龙冠", 1).unwrap(),
            )
            .unwrap();
        }
        let [a, b, c] =
            [0, 1, 2].map(|index| inventory.bag[index].as_ref().unwrap().source_instance_id);
        assert_eq!(inventory.bag_traversal_order, [a, b, c]);

        move_item(
            &mut inventory,
            &catalogue,
            ItemContainer::Bag,
            0,
            ItemContainer::Bag,
            5,
        )
        .unwrap();
        assert_eq!(
            inventory.bag_traversal_order,
            [b, c, a],
            "an empty-slot move removes the node then appends it to the tail",
        );

        move_item(
            &mut inventory,
            &catalogue,
            ItemContainer::Bag,
            5,
            ItemContainer::Bag,
            1,
        )
        .unwrap();
        assert_eq!(
            inventory.bag_traversal_order,
            [c, a, b],
            "the atomic swap must equal the source's incoming then displaced drops",
        );
        assert_eq!(inventory.bag[1].as_ref().unwrap().source_instance_id, a);
        assert_eq!(inventory.bag[5].as_ref().unwrap().source_instance_id, b);
    }

    #[test]
    fn merge_retains_receiver_and_partial_split_appends_a_new_node() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        inventory.bag[20] = Some(catalogue.new_slot("小还丹", 90).unwrap());
        let mut later = catalogue.new_slot("小还丹", 30).unwrap();
        later.bound = true;
        inventory.bag[0] = Some(later);
        inventory.normalize_source_item_order();
        let receiver = inventory.bag[20].as_ref().unwrap().source_instance_id;
        let original = inventory.bag[0].as_ref().unwrap().source_instance_id;
        inventory.bag_traversal_order = vec![receiver, original].into();

        assert!(
            add_to_bag(
                &mut inventory,
                &catalogue,
                catalogue.new_slot("小还丹", 10).unwrap(),
            )
            .unwrap()
            .merged
        );
        assert_eq!(inventory.bag[20].as_ref().unwrap().quantity, 100);
        assert_eq!(inventory.bag_traversal_order, [receiver, original]);

        split_item(&mut inventory, &catalogue, 0, 4, 5).unwrap();
        let split = inventory.bag[5].as_ref().unwrap().source_instance_id;
        assert_ne!(split, 0);
        assert_ne!(split, original);
        assert_eq!(inventory.bag_traversal_order, [receiver, original, split],);
        assert_eq!(inventory.bag[0].as_ref().unwrap().quantity, 26);
        assert_eq!(inventory.bag[5].as_ref().unwrap().quantity, 4);
    }

    #[test]
    fn rejected_inventory_operations_preserve_unmigrated_identity_metadata() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        inventory.bag[1] = Some(catalogue.new_slot("暗龙冠", 1).unwrap());
        let before = serde_json::to_value(&inventory).unwrap();

        assert_eq!(
            move_item(
                &mut inventory,
                &catalogue,
                ItemContainer::Bag,
                1,
                ItemContainer::Quick,
                0,
            ),
            Err(InventoryError("quick-items-only")),
        );
        assert_eq!(serde_json::to_value(&inventory).unwrap(), before);

        assert_eq!(
            split_item(&mut inventory, &catalogue, 1, 1, 1),
            Err(InventoryError("same-slot")),
        );
        assert_eq!(serde_json::to_value(&inventory).unwrap(), before);

        let mut player = PlayerState {
            inventory,
            ..PlayerState::default()
        };
        let before = serde_json::to_value(&player.inventory).unwrap();
        assert_eq!(
            consume_skill_cast_item(&mut player, "不存在"),
            Err(InventoryError("skill-cast-item-missing")),
        );
        assert_eq!(serde_json::to_value(&player.inventory).unwrap(), before);
    }

    #[test]
    fn a_replaced_stack_cannot_be_discarded_with_a_previous_confirmation() {
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        let mut item = catalogue.new_slot("小还丹", 2).unwrap();
        item.source_instance_id = 1;
        let guard = item.discard_guard();
        item.source_instance_id = 2;
        player.inventory.bag[0] = Some(item.clone());
        assert_eq!(
            discard_if_current(0, &mut player, &catalogue, 0, 2, 20_000),
            Err(InventoryError(missing_discard_guard()))
        );
        assert_eq!(
            discard_if_current(guard, &mut player, &catalogue, 0, 2, 20_000),
            Err(InventoryError("stale-discard"))
        );
        assert_eq!(player.inventory.bag[0].as_ref(), Some(&item));
        assert!(
            discard_if_current(item.discard_guard(), &mut player, &catalogue, 0, 2, 20_000).is_ok()
        );
    }

    #[test]
    fn food_use_cooldown_and_discard_restrictions_follow_source() {
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        player.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 2).unwrap());
        let outcome = use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000).unwrap();
        assert_eq!(outcome.item.quantity, 1);
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 1);
        assert_eq!(player.effects.item_use_cooldown, 1);
        assert_eq!(
            use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000),
            Err(InventoryError("item-cooldown"))
        );

        let mut task = catalogue.new_slot("木材", 1).unwrap();
        task.bound = false;
        player.inventory.bag[1] = Some(task);
        assert_eq!(
            discard_item(&mut player, &catalogue, 1, 1, 20_000),
            Err(InventoryError("item-cannot-be-discarded"))
        );
        assert!(player.inventory.bag[1].is_some());
    }

    #[test]
    fn task_object_use_obeys_client_gate_and_returns_exact_script_intent() {
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        player.inventory.bag[0] = Some(catalogue.new_slot("木材", 1).unwrap());
        assert_eq!(
            use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000),
            Err(InventoryError("item-not-client-usable"))
        );
        assert!(player.inventory.bag[0].is_some());

        player.effects.item_use_cooldown = 0;
        player.inventory.bag[1] = Some(catalogue.new_slot("优质树苗", 1).unwrap());
        let immediate = use_item(&mut player, &catalogue, ItemContainer::Bag, 1, 20_000)
            .expect("configured source item");
        let immediate = immediate.script.expect("server script intent");
        assert_eq!(immediate.script_file, "\\task\\物品\\优质树苗.txt");
        assert_eq!(immediate.delay_ticks, 0);
        assert!(player.inventory.bag[1].is_some());

        player.effects.item_use_cooldown = 0;
        player.inventory.bag[2] = Some(catalogue.new_slot("土地符", 1).unwrap());
        let delayed = use_item(&mut player, &catalogue, ItemContainer::Bag, 2, 20_000)
            .expect("configured source talisman")
            .script
            .expect("delayed script intent");
        assert_eq!(delayed.delay_ticks, 4);
        assert_eq!(delayed.selected_item.name, "土地符");
        assert!(player.inventory.bag[2].is_some());
    }

    #[test]
    fn male_buddhist_newcomer_bundle_has_two_script_uses_and_ten_equip_actions() {
        let catalogue = catalogue();
        for (name, script_file, client_use_mode) in [
            ("尺素仙笺", r"\task\物品\尺素仙笺.txt", 0),
            ("新手大礼包", r"\task\物品\新手大礼包.txt", 1),
        ] {
            let definition = catalogue
                .definition(name)
                .expect("selected newcomer scripted item");
            assert!(!definition.kind.equipment, "{name}");
            assert_eq!(definition.behavior.use_kind, "server_script", "{name}");
            assert_eq!(
                definition.behavior.script_file.as_deref(),
                Some(script_file),
                "{name}",
            );
            assert_eq!(
                definition.behavior.client_use_mode,
                Some(client_use_mode),
                "{name}",
            );

            let mut player = PlayerState::default();
            player.profession = Profession::Buddhist;
            player.inventory.bag[0] = Some(catalogue.new_slot(name, 1).unwrap());
            let intent = use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000)
                .expect("newcomer scripted item use")
                .script
                .expect("newcomer item script intent");
            assert_eq!(intent.selected_item.name, name);
            assert_eq!(intent.script_file, script_file);
            assert_eq!(intent.delay_ticks, 0);
            assert!(player.inventory.bag[0].is_some());
        }

        for name in [
            "霜冥刃",
            "武圣战甲",
            "辟邪头盔",
            "鬼煞护腕",
            "赤壁回春",
            "狂战靴",
            "启缘钻戒",
            "启缘钻戒",
            "雷霆",
            "雪刃虎",
        ] {
            let definition = catalogue
                .definition(name)
                .expect("selected newcomer equipment");
            assert!(definition.kind.equipment, "{name}");
            assert_eq!(definition.behavior.use_kind, "equip", "{name}");
            assert!(definition.behavior.script_file.is_none(), "{name}");
            assert!(definition.behavior.client_use_mode.is_none(), "{name}");

            let mut player = PlayerState::default();
            player.profession = Profession::Buddhist;
            player.inventory.bag[0] = Some(catalogue.new_slot(name, 1).unwrap());
            player.inventory.normalize_source_item_order();
            let before = player.inventory.bag[0].clone();
            assert_eq!(
                use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000,),
                Err(InventoryError("item-requires-equip-action")),
                "{name}",
            );
            assert_eq!(player.inventory.bag[0], before, "{name}");
            assert_eq!(player.effects.item_use_cooldown, 1, "{name}");
        }
    }

    #[test]
    fn full_bag_rejects_without_partial_merge_or_loss() {
        let catalogue = catalogue();
        let mut inventory = Inventory::default();
        for slot in &mut inventory.bag {
            *slot = Some(catalogue.new_slot("暗龙冠", 1).unwrap());
        }
        let before = inventory.clone();
        assert_eq!(
            add_to_bag(
                &mut inventory,
                &catalogue,
                catalogue.new_slot("小还丹", 1).unwrap(),
            ),
            Err(InventoryError("inventory-full")),
        );
        assert_eq!(inventory.bag, before.bag);
    }

    #[test]
    fn unexpired_cash_shop_stack_is_protected_but_expired_stack_can_be_destroyed() {
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        let mut item = catalogue.new_slot("小还丹", 2).unwrap();
        item.cash_shop = true;
        item.expires_at_day = 20_001;
        player.inventory.bag[0] = Some(item);
        assert_eq!(
            discard_item(&mut player, &catalogue, 0, 2, 20_000),
            Err(InventoryError("cash-shop-item-not-expired")),
        );
        player.inventory.bag[0].as_mut().unwrap().expires_at_day = 19_999;
        assert_eq!(
            discard_item(&mut player, &catalogue, 0, 2, 20_000)
                .unwrap()
                .quantity,
            2,
        );
        assert!(player.inventory.bag[0].is_none());
    }

    #[test]
    fn character_item_lock_blocks_discard_before_slot_resolution() {
        let catalogue = catalogue();
        let mut player = PlayerState {
            item_lock: true,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 1).unwrap());
        let before = player.inventory.clone();

        assert_eq!(
            discard_item(&mut player, &catalogue, u16::MAX, 1, 20_000),
            Err(InventoryError("item-lock")),
        );
        assert_eq!(player.inventory.equip, before.equip);
        assert_eq!(player.inventory.bag, before.bag);
        assert_eq!(player.inventory.quick, before.quick);
    }

    #[test]
    fn food_recovery_ticks_at_the_source_integer_rate() {
        let catalogue = catalogue();
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let skills = crate::skills::SkillCatalogue::load(&data);
        let definition = catalogue.definition("小还丹").unwrap();
        let mut player = PlayerState::default();
        player.life = 1;
        player.life_max = 10_000;
        // 小还丹 240 life at 5.2% of 10 000 → 520 (docs/potion-scaling-design.md).
        let heal = catalogue.restore_amounts(definition, [10_000, 0, 0])[0];
        let rate = heal / definition.behavior.duration_seconds;
        player.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 1).unwrap());
        use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000).unwrap();
        crate::effects::tick_player_effects(&mut player, &skills, 1);
        assert_eq!(player.life, 1 + rate);
        assert_eq!(player.effects.item_use_cooldown, 0);
        assert_eq!((heal, rate), (520, 104));
        assert_eq!(player.effects.food_total[0], heal - rate);
    }

    #[test]
    fn death_immunity_pill_use_consumes_one_and_rejects_second_while_active() {
        let catalogue = catalogue();
        let def = catalogue.definition("免死丹").expect("免死丹 in extension_items");
        assert!(
            def.kind.source_id >= 11 && def.kind.source_id != 13,
            "免死丹 must be client-usable (kind >= 11 && != 13), got {}",
            def.kind.source_id
        );
        let mut player = PlayerState::default();
        player.inventory.bag[0] = Some(catalogue.new_slot("免死丹", 2).expect("免死丹 slot"));

        // First eat consumes 1 and activates 24h death immunity buff.
        let outcome = use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000)
            .expect("first 免死丹 eat succeeds");
        assert_eq!(outcome.item.name, "免死丹");
        assert_eq!(outcome.item.quantity, 1);
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 1);
        let first_expiry = player.death_immunity_expires_at_ms;
        assert!(first_expiry > 0);

        // Second eat while buff is active MUST fail and preserve remaining pill + expiry.
        player.effects.item_use_cooldown = 0;
        let err = use_item(&mut player, &catalogue, ItemContainer::Bag, 0, 20_000).unwrap_err();
        assert_eq!(err, InventoryError("death-immunity-already-active"));
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 1);
        assert_eq!(player.death_immunity_expires_at_ms, first_expiry);
    }
}
