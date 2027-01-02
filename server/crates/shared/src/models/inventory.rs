use super::{AssistantRuntimeStopReason, ItemContainer};
use crate::shared_part::Shared;
use crate::slot_pages::SlotPages;
use crate::wu_xing::WuXing;
use serde::{Deserialize, Serialize};

impl ItemSlot {
    /// Echoed only for optimistic concurrency. The durable item number stays server-side.
    pub fn discard_guard(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        if self.name.is_empty() {
            return 0;
        }
        let mut h = DefaultHasher::new();
        (
            self.source_instance_id,
            &self.name,
            self.quantity,
            self.enchant,
            self.bound,
            self.quality,
            self.wear,
            self.gem_count,
            self.item_class,
            self.appearance_flags,
        )
            .hash(&mut h);
        h.finish().max(1)
    }
}

// ── Item slot ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemSlot {
    /// Durable server-side counterpart of the source item's randomized
    /// `m_Name`. It is intentionally omitted from the browser item protocol:
    /// web commands address authoritative slots, while persistence and
    /// traversal metadata use this identity to distinguish equal stacks.
    #[serde(default)]
    pub source_instance_id: u64,
    pub name: String,
    pub quantity: u16,
    pub enchant: u8,
    /// Bound to owner via 认主; cannot be traded.
    pub bound: bool,
    /// Original item kind (`ITEM_TASK=14`, `ITEM_OBJ=15`, etc.).
    #[serde(default)]
    pub kind: u8,
    /// Current durability. Zero also covers source-indestructible items.
    #[serde(default)]
    pub wear: i32,
    /// Maximum durability used by percentage death penalties.
    #[serde(default)]
    pub wear_max: i32,
    /// Exact source `m_Date` semantics represented as a local calendar day
    /// since 1970-01-01. Zero means no expiry; the item expires only when this
    /// day is strictly earlier than the server's current local day.
    #[serde(default)]
    pub expires_at_day: i32,
    /// Original per-instance `m_Class` and `m_Quality` merge keys.
    #[serde(default)]
    pub item_class: i32,
    #[serde(default)]
    pub quality: i32,
    /// Original `m_IbFlag` (藏珍阁/cash-shop provenance).
    #[serde(default)]
    pub cash_shop: bool,
    /// Per-instance source `m_WuXing`. `None` represents source value zero.
    #[serde(default)]
    pub wu_xing: WuXing,
    /// Source `m_AppeFlag`; bits gate enhanced/restored/fetched/supplemental
    /// stats exactly as they do in `GetSpcState`.
    #[serde(default)]
    pub appearance_flags: u32,
    /// Number of inserted gems (`m_Gem`).
    #[serde(default)]
    pub gem_count: u8,
    #[serde(default)]
    pub pet_name: String,
    #[serde(default)]
    pub pet_level: u8,
    #[serde(default)]
    pub pet_exp: i64,
    #[serde(default)]
    pub pet_life: i32,
    #[serde(default)]
    pub pet_faith: i32,
    /// Source `KsItem::m_UserCost`; non-zero only for a priced stall listing.
    #[serde(default)]
    pub sale_price: u64,
    /// Source `KsItem::m_Hurt` (saved as `伤害`): damage accumulated toward the
    /// next one-point durability loss in `SubWeaponWear`/`SubEquipWear`.
    /// Older saves omit it and load as zero.
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub hurt: i32,
    /// Permanent uncapped stackable gem inlays (equipment & mounts).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inlay_stacks: Vec<crate::equipment_progression::InlayStack>,
    /// Permanent 洗练 lines (2 for 仙器, 3 for 神器).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refine_lines: Vec<crate::equipment_progression::RefineLine>,
    /// Retired 灵泉值 point pool (batch 2). Read only so a load can migrate
    /// it into [`Self::pet_spring_expires_day`]; never written back non-zero.
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub pet_spring: u16,
    /// 灵泉 timed buff on a pet item (design §8.4, 2026-11-19 change): the
    /// local calendar day it lasts through, with the source `m_Date`
    /// semantics of [`Self::expires_at_day`] (0 = none; active while the
    /// current local day is not past it). Stays on the pet.
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub pet_spring_expires_day: i32,
    /// 宠物资质 level (0 = none, 1–10), a percentage bonus on pet stats.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub pet_aptitude: u8,
    /// 坐骑升阶 (0 = none, 1–10), a flat stat bonus on the mount item.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub mount_tier: u8,
    /// XLQY 3.0 stable item unique ID (replaces fragile 0..199 slot indexing).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub item_uid: u64,
    /// XLQY 3.0 exact Unix millisecond expiry for timed bag items (0 = permanent).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub expires_at_ms: u64,
    /// The special attributes a 3.0 mount or piece of equipment dropped with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub innate_affixes: Vec<crate::v3::equipment::V3Affix>,
    /// The direction (`破军` …) and strength of the 24 h enchantment.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub v3_enchant_id: String,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub v3_enchant_value: i32,
    /// XLQY 3.0 active 24h enchant display label (e.g. "破军（攻/暴） +16%").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub v3_enchant_label: String,
    /// XLQY 3.0 exact Unix millisecond expiry of the 24h enchant (0 = none).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub v3_enchant_expires_ms: u64,
    /// Live computed remaining 24h enchant seconds sent over the wire.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub v3_enchant_remaining_secs: u64,
}

fn is_zero_u64(value: &u64) -> bool {
    *value == 0
}

fn is_zero_u16(value: &u16) -> bool {
    *value == 0
}

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

impl Default for ItemSlot {
    fn default() -> Self {
        Self {
            source_instance_id: 0,
            name: String::new(),
            quantity: 0,
            enchant: 0,
            bound: false,
            kind: 0,
            wear: 0,
            wear_max: 0,
            expires_at_day: 0,
            item_class: 0,
            quality: 0,
            cash_shop: false,
            wu_xing: WuXing::None,
            appearance_flags: 0,
            gem_count: 0,
            pet_name: String::new(),
            pet_level: 0,
            pet_exp: 0,
            pet_life: 0,
            pet_faith: 0,
            sale_price: 0,
            hurt: 0,
            inlay_stacks: Vec::new(),
            refine_lines: Vec::new(),
            pet_spring: 0,
            pet_spring_expires_day: 0,
            pet_aptitude: 0,
            mount_tier: 0,
            item_uid: 0,
            expires_at_ms: 0,
            innate_affixes: Vec::new(),
            v3_enchant_id: String::new(),
            v3_enchant_value: 0,
            v3_enchant_label: String::new(),
            v3_enchant_expires_ms: 0,
            v3_enchant_remaining_secs: 0,
        }
    }
}

// ── Inventory ─────────────────────────────────────────────────────────────────
// Equipment slot map (from character.md §Equipment Panel):
//   0=头戴 1=佩饰 2=戒指1 3=戒指2 4=腕戴 5=身穿 6=脚穿 7=武器 8=坐骑 9=宠物

/// Per-slot stack cap for stackable items. Deliberately raised from the original
/// source's 100 to 10000 (product decision). `u16` holds it (max 65535). This is
/// the single source of truth; the server's `SOURCE_STACK_LIMIT` aliases it.
pub const ITEM_STACK_LIMIT: u16 = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Inventory {
    /// In-process source NM_SPC_GET_ITEM receipts, never storage or wire data.
    /// Cloned transaction inventories keep IDs so rollback/publication can
    /// discard or deduplicate the exact grant without comparing slot diffs.
    #[serde(skip)]
    pub source_item_receipts: Vec<SourceItemReceipt>,
    /// Session-only mirror consulted by `RecvSpcGetItem` overflow handling;
    /// never storage or wire data. See [`SourceReceiptContext`].
    #[serde(skip)]
    pub source_receipt_context: SourceReceiptContext,
    /// 10 equipment slots; None = empty.
    pub equip: Shared<SlotPages>,
    /// 1000 product bag slots; the client presents these as 25 source-shaped
    /// 8×5 pages. None = empty.
    #[serde(
        serialize_with = "crate::slot_pages::serialize_sparse",
        deserialize_with = "crate::slot_pages::deserialize_sparse"
    )]
    pub bag: Shared<SlotPages>,
    /// 5 quick-item hotkey slots (`KmStatus::Init(..., 1, 5)`).
    pub quick: Shared<SlotPages>,
    /// Exact `m_CarryItem` linked-list traversal order, expressed as durable
    /// item identities rather than visual slot indices.
    #[serde(default)]
    pub bag_traversal_order: Shared<Vec<u64>>,
    /// Exact `m_QuickItem` linked-list traversal order.
    #[serde(default)]
    pub quick_traversal_order: Shared<Vec<u64>>,
    /// Monotonic allocator for identities created inside this inventory.
    #[serde(default = "default_next_source_instance_id")]
    pub next_source_instance_id: u64,
    /// 32 persisted source life-skill slots (`m_CombItem`).
    #[serde(default = "default_craft_slots")]
    pub craft: Shared<SlotPages>,
    /// Exact `m_CombItem` linked-list order: new nodes are appended with
    /// `AddTail` (GameMain.cpp:3028, 14862) and 分解/精炼/升级 take the list
    /// head. Older saves lack it and fall back to visual slot order.
    #[serde(default)]
    pub craft_traversal_order: Shared<Vec<u64>>,
    /// Single source cursor-held item (`m_PickItem`).
    #[serde(default)]
    pub cursor: Option<ItemSlot>,
    /// Older server-side `KsSpc::m_PickItem` nodes hidden when a later
    /// `NM_SPC_GET_ITEM` overwrites the Windows client's single cursor
    /// pointer. The source server keeps these nodes in insertion order even
    /// though the client can no longer address them until `SavePickItem`.
    /// Box only the list header so adding this source-only, potentially
    /// unbounded queue does not inflate every `PlayerState` copied through
    /// authenticated async transaction futures. `Box<Vec<_>>` is serde
    /// transparent, preserving the existing JSON array representation.
    #[serde(default)]
    pub pending_pick_items: Shared<Vec<ItemSlot>>,
    /// 64 persisted source player-vending slots (`m_SaleItem`).
    #[serde(default = "default_sale_slots")]
    pub sale: Shared<SlotPages>,
    /// 2000 persisted warehouse slots (`m_StoreItem`).
    #[serde(default = "default_store_slots")]
    #[serde(
        serialize_with = "crate::slot_pages::serialize_sparse",
        deserialize_with = "crate::slot_pages::deserialize_sparse"
    )]
    pub store: Shared<SlotPages>,
    /// 24 persisted source direct-trade slots (`m_TradeItem`).
    #[serde(default = "default_trade_slots")]
    pub trade: Shared<SlotPages>,
}

fn default_craft_slots() -> Shared<SlotPages> {
    SlotPages::empty(Inventory::CRAFT_SLOTS).into()
}

const fn default_next_source_instance_id() -> u64 {
    1
}

fn default_sale_slots() -> Shared<SlotPages> {
    SlotPages::empty(Inventory::SALE_SLOTS).into()
}

fn default_store_slots() -> Shared<SlotPages> {
    SlotPages::empty(Inventory::STORE_SLOTS).into()
}

fn default_trade_slots() -> Shared<SlotPages> {
    SlotPages::empty(Inventory::TRADE_SLOTS).into()
}

impl Default for Inventory {
    fn default() -> Self {
        Inventory {
            source_item_receipts: Vec::new(),
            source_receipt_context: SourceReceiptContext::default(),
            equip: SlotPages::empty(10).into(),
            bag: SlotPages::empty(Inventory::BAG_SLOTS).into(),
            quick: SlotPages::empty(5).into(),
            bag_traversal_order: Vec::new().into(),
            quick_traversal_order: Vec::new().into(),
            next_source_instance_id: default_next_source_instance_id(),
            craft: default_craft_slots(),
            craft_traversal_order: Vec::new().into(),
            cursor: None,
            pending_pick_items: Shared::default(),
            sale: default_sale_slots(),
            store: default_store_slots(),
            trade: default_trade_slots(),
        }
    }
}

/// Owner-session state the Windows client and server consult when a new
/// `NM_SPC_GET_ITEM` node can neither merge nor be placed in the carry bag.
///
/// `GameMain.cpp RecvSpcGetItem` sends `销毁物品` while `AutoForm->IsRunning()`;
/// the server's `DestroyItem` refuses under `m_ItemLock`. The owning session
/// refreshes this mirror before each event it processes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SourceReceiptContext {
    /// `AutoForm->IsRunning()`: the assistant runtime is not idle.
    pub assistant_running: bool,
    /// `KsSpc::m_ItemLock`.
    pub item_lock: bool,
    /// Why the runtime last stopped (日志 停止挂机 line); `None` while it
    /// runs or when no reason is known.
    pub assistant_stop_reason: AssistantRuntimeStopReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceItemReceipt {
    pub id: u64,
    pub name: String,
    pub quantity: u64,
}

impl Inventory {
    pub const EQUIP_SLOTS: usize = 10;
    pub const BAG_PAGE_SLOTS: usize = 40;
    /// Old saves are extended with empty slots, never repacked on load.
    pub const BAG_PAGES: usize = 25;
    pub const BAG_SLOTS: usize = Self::BAG_PAGE_SLOTS * Self::BAG_PAGES;
    pub const QUICK_SLOTS: usize = 5;
    pub const CRAFT_SLOTS: usize = 32;
    pub const SALE_SLOTS: usize = 64;
    pub const STORE_SLOTS: usize = 2000;
    pub const STORE_BATCH_LIMIT: usize = 40;
    pub const TRADE_SLOTS: usize = 24;

    fn occupied_source_ids(&self) -> impl Iterator<Item = u64> + '_ {
        [
            &self.equip,
            &self.bag,
            &self.quick,
            &self.craft,
            &self.sale,
            &self.store,
            &self.trade,
        ]
        .into_iter()
        .flat_map(|s| s.items())
        .chain(self.pending_pick_items.iter())
        .chain(self.cursor.iter())
        .map(|item| item.source_instance_id)
        .filter(|id| *id != 0)
    }

    fn allocate_source_instance_id(next: &mut u64, used: &std::collections::HashSet<u64>) -> u64 {
        let start = (*next).max(1);
        let id = (start..=u64::MAX)
            .chain(1..start)
            .find(|candidate| !used.contains(candidate))
            .expect("an in-memory inventory cannot exhaust every u64 item identity");
        *next = id.checked_add(1).unwrap_or(1);
        id
    }

    fn normalize_ids(
        slots: &mut Shared<SlotPages>,
        next: &mut u64,
        used: &mut std::collections::HashSet<u64>,
    ) -> bool {
        let mut repair = Vec::new();
        for (i, item) in slots.occupied() {
            if item.source_instance_id == 0 || !used.insert(item.source_instance_id) {
                let id = Self::allocate_source_instance_id(next, used);
                used.insert(id);
                repair.push((i, id));
            }
        }
        for &(i, id) in &repair {
            slots[i].as_mut().unwrap().source_instance_id = id;
        }
        !repair.is_empty()
    }

    fn normalize_slot_id(
        slot: &mut Option<ItemSlot>,
        next: &mut u64,
        used: &mut std::collections::HashSet<u64>,
    ) -> bool {
        let Some(item) = slot.as_mut() else {
            return false;
        };
        if item.source_instance_id != 0 && used.insert(item.source_instance_id) {
            return false;
        }
        let id = Self::allocate_source_instance_id(next, used);
        item.source_instance_id = id;
        used.insert(id);
        true
    }

    fn order_matches(slots: &SlotPages, order: &[u64]) -> bool {
        let mut remaining = std::collections::HashSet::with_capacity(order.len());
        remaining.extend(slots.items().map(|it| it.source_instance_id));
        remaining.len() == order.len() && order.iter().all(|id| remaining.remove(id))
    }

    fn normalize_container_order(slots: &SlotPages, order: &mut Shared<Vec<u64>>) -> bool {
        if Self::order_matches(slots, order) {
            return false;
        }
        let mut missing: std::collections::HashSet<_> =
            slots.items().map(|it| it.source_instance_id).collect();
        order.retain(|id| missing.remove(id));
        order.extend(
            slots
                .items()
                .map(|it| it.source_instance_id)
                .filter(|id| missing.contains(id)),
        );
        true
    }

    /// Repair old or partially written inventory order without inventing
    /// historical movement. Existing valid positions survive; missing
    /// occupied stacks append in visual slot order as a deterministic
    /// migration fallback.
    pub fn normalize_source_item_order(&mut self) -> bool {
        let max_id = self.occupied_source_ids().max().unwrap_or(0);
        let minimum_next = max_id.checked_add(1).unwrap_or(1);
        let mut changed = false;
        if self.next_source_instance_id == 0
            || (max_id != u64::MAX && self.next_source_instance_id < minimum_next)
        {
            self.next_source_instance_id = minimum_next;
            changed = true;
        }

        let mut used = std::collections::HashSet::new();
        changed |= Self::normalize_ids(
            &mut self.equip,
            &mut self.next_source_instance_id,
            &mut used,
        );
        changed |= Self::normalize_ids(&mut self.bag, &mut self.next_source_instance_id, &mut used);
        changed |= Self::normalize_ids(
            &mut self.quick,
            &mut self.next_source_instance_id,
            &mut used,
        );
        changed |= Self::normalize_ids(
            &mut self.craft,
            &mut self.next_source_instance_id,
            &mut used,
        );
        changed |= Self::normalize_slot_id(
            &mut self.cursor,
            &mut self.next_source_instance_id,
            &mut used,
        );
        for item in self.pending_pick_items.iter_mut() {
            if item.source_instance_id != 0 && used.insert(item.source_instance_id) {
                continue;
            }
            let id = Self::allocate_source_instance_id(&mut self.next_source_instance_id, &used);
            item.source_instance_id = id;
            used.insert(id);
            changed = true;
        }
        changed |=
            Self::normalize_ids(&mut self.sale, &mut self.next_source_instance_id, &mut used);
        changed |= Self::normalize_ids(
            &mut self.store,
            &mut self.next_source_instance_id,
            &mut used,
        );
        changed |= Self::normalize_ids(
            &mut self.trade,
            &mut self.next_source_instance_id,
            &mut used,
        );

        changed |= Self::normalize_container_order(&self.bag, &mut self.bag_traversal_order);
        changed |= Self::normalize_container_order(&self.quick, &mut self.quick_traversal_order);
        changed |= Self::normalize_container_order(&self.craft, &mut self.craft_traversal_order);
        changed
    }

    /// Pure read-only check equivalent to `!self.clone().normalize_source_item_order()`,
    /// without cloning `Inventory` or triggering `Shared::deref_mut` (`Arc::make_mut`).
    pub fn source_item_order_normalized(&self) -> bool {
        let max_id = self.occupied_source_ids().max().unwrap_or(0);
        let minimum_next = max_id.checked_add(1).unwrap_or(1);
        if self.next_source_instance_id == 0
            || (max_id != u64::MAX && self.next_source_instance_id < minimum_next)
        {
            return false;
        }
        let mut used = std::collections::HashSet::new();
        for item in [
            &self.equip,
            &self.bag,
            &self.quick,
            &self.craft,
            &self.sale,
            &self.store,
            &self.trade,
        ]
        .into_iter()
        .flat_map(|s| s.items())
        .chain(self.cursor.iter())
        .chain(self.pending_pick_items.iter())
        {
            if item.source_instance_id == 0 || !used.insert(item.source_instance_id) {
                return false;
            }
        }
        Self::order_matches(&self.bag, &self.bag_traversal_order)
            && Self::order_matches(&self.quick, &self.quick_traversal_order)
            && Self::order_matches(&self.craft, &self.craft_traversal_order)
    }

    pub fn has_source_item_order(&self) -> bool {
        self.source_item_order_normalized()
    }

    fn ordered_indices(slots: &SlotPages, order: &[u64]) -> Vec<usize> {
        // Script snapshots visit every online bag repeatedly. An absent
        // traversal or fewer than two items cannot reorder visual slots.
        let mut occupied = slots.occupied().map(|(index, _)| index);
        if order.is_empty() {
            return occupied.collect();
        }
        let Some(only) = occupied.next() else {
            return Vec::new();
        };
        if occupied.next().is_none() {
            return vec![only];
        }

        // Pop the first still unvisited occurrence for each id, even for
        // legacy data with duplicate ids. Append all others in visual order.
        let mut first = std::collections::HashMap::with_capacity(order.len());
        let mut following = vec![None; slots.len()];
        for (i, item) in slots.occupied().rev() {
            following[i] = first.insert(item.source_instance_id, i);
        }
        let mut visited = vec![false; slots.len()];
        let mut indices = Vec::with_capacity(first.len());
        for id in order.iter().copied().filter(|id| *id != 0) {
            if let Some(index) = first.remove(&id) {
                if let Some(next) = following[index] {
                    first.insert(id, next);
                }
                visited[index] = true;
                indices.push(index);
            }
        }
        indices.extend(slots.occupied().map(|(i, _)| i).filter(|&i| !visited[i]));
        indices
    }

    /// Current carry traversal. Invalid/legacy metadata is projected with the
    /// same retain-valid-then-append fallback used by migration.
    pub fn source_ordered_bag_indices(&self) -> Vec<usize> {
        Self::ordered_indices(&self.bag, &self.bag_traversal_order)
    }

    pub fn source_ordered_quick_indices(&self) -> Vec<usize> {
        Self::ordered_indices(&self.quick, &self.quick_traversal_order)
    }

    /// Current `m_CombItem` traversal (head first).
    pub fn source_ordered_craft_indices(&self) -> Vec<usize> {
        Self::ordered_indices(&self.craft, &self.craft_traversal_order)
    }

    /// `m_CombItem.GetHead()`: the earliest-inserted occupied craft slot,
    /// not the lowest slot index.
    pub fn first_craft_index(&self) -> Option<usize> {
        self.source_ordered_craft_indices().into_iter().next()
    }

    pub fn source_ordered_indices(&self, container: ItemContainer) -> Vec<usize> {
        match container {
            ItemContainer::Bag => self.source_ordered_bag_indices(),
            ItemContainer::Quick => self.source_ordered_quick_indices(),
            ItemContainer::Craft => self.source_ordered_craft_indices(),
            _ => Vec::new(),
        }
    }

    /// Assign an identity to a newly adopted item while preserving a
    /// nonconflicting source identity carried across containers or owners.
    pub fn prepare_source_item_for_insert(&mut self, item: &mut ItemSlot) {
        self.normalize_source_item_order();
        let used: std::collections::HashSet<_> = self.occupied_source_ids().collect();
        if item.source_instance_id == 0 || used.contains(&item.source_instance_id) {
            item.source_instance_id =
                Self::allocate_source_instance_id(&mut self.next_source_instance_id, &used);
        } else if item.source_instance_id >= self.next_source_instance_id {
            self.next_source_instance_id = item.source_instance_id.checked_add(1).unwrap_or(1);
        }
    }

    /// Whether an item with this number may be inserted as it is into an
    /// inventory whose order is normalized: [`Self::prepare_source_item_for_insert`]
    /// would change nothing.
    pub fn source_item_number_is_free(&self, source_instance_id: u64) -> bool {
        (1..self.next_source_instance_id).contains(&source_instance_id)
            && self
                .occupied_source_ids()
                .all(|used| used != source_instance_id)
    }

    /// Remove one identity from the source-visible carry/quick/craft list order.
    pub fn note_source_item_removed(&mut self, source_instance_id: u64) {
        if source_instance_id == 0 {
            return;
        }
        self.bag_traversal_order
            .retain(|candidate| *candidate != source_instance_id);
        self.quick_traversal_order
            .retain(|candidate| *candidate != source_instance_id);
        self.craft_traversal_order
            .retain(|candidate| *candidate != source_instance_id);
    }

    /// Append an inserted node to the exact destination list tail.
    pub fn note_source_item_appended(&mut self, container: ItemContainer, source_instance_id: u64) {
        if source_instance_id == 0 {
            return;
        }
        self.note_source_item_removed(source_instance_id);
        match container {
            ItemContainer::Bag => self.bag_traversal_order.push(source_instance_id),
            ItemContainer::Quick => self.quick_traversal_order.push(source_instance_id),
            ItemContainer::Craft => self.craft_traversal_order.push(source_instance_id),
            _ => {}
        }
    }

    /// Extend historical saves to the source geometry without ever silently
    /// discarding an overlong/corrupt container.
    pub fn normalize_source_geometry(&mut self) -> bool {
        let before = (
            self.equip.len(),
            self.bag.len(),
            self.quick.len(),
            self.craft.len(),
            self.sale.len(),
            self.store.len(),
            self.trade.len(),
        );
        if self.equip.len() < Self::EQUIP_SLOTS {
            self.equip.resize(Self::EQUIP_SLOTS, None);
        }
        if self.bag.len() < Self::BAG_SLOTS {
            self.bag.resize(Self::BAG_SLOTS, None);
        }
        if self.quick.len() < Self::QUICK_SLOTS {
            self.quick.resize(Self::QUICK_SLOTS, None);
        }
        if self.craft.len() < Self::CRAFT_SLOTS {
            self.craft.resize(Self::CRAFT_SLOTS, None);
        }
        if self.sale.len() < Self::SALE_SLOTS {
            self.sale.resize(Self::SALE_SLOTS, None);
        }
        if self.store.len() < Self::STORE_SLOTS {
            self.store.resize(Self::STORE_SLOTS, None);
        }
        if self.trade.len() < Self::TRADE_SLOTS {
            self.trade.resize(Self::TRADE_SLOTS, None);
        }
        before
            != (
                self.equip.len(),
                self.bag.len(),
                self.quick.len(),
                self.craft.len(),
                self.sale.len(),
                self.store.len(),
                self.trade.len(),
            )
    }

    pub fn has_source_geometry(&self) -> bool {
        self.equip.len() == Self::EQUIP_SLOTS
            && self.bag.len() == Self::BAG_SLOTS
            && self.quick.len() == Self::QUICK_SLOTS
            && self.craft.len() == Self::CRAFT_SLOTS
            && self.sale.len() == Self::SALE_SLOTS
            && self.store.len() == Self::STORE_SLOTS
            && self.trade.len() == Self::TRADE_SLOTS
    }

    /// Add an item to the first free bag slot. Returns true if added.
    pub fn add_to_bag(&mut self, slot: ItemSlot) -> bool {
        if slot.name.is_empty() || slot.quantity == 0 || slot.quantity > ITEM_STACK_LIMIT {
            return false;
        }
        let mut next = self.clone();
        next.normalize_source_item_order();
        // Compatibility grant path for subsystems not yet migrated to the
        // authoritative server catalogue. Keep its merge behavior fail-safe
        // and source-shaped; `server::inventory::add_to_bag` additionally
        // validates the item identity against the catalogue.
        for index in next.source_ordered_bag_indices() {
            let s = next.bag[index].as_ref().expect("ordered occupied bag slot");
            if s.kind >= 9
                && slot.kind >= 9
                && s.name == slot.name
                && s.bound == slot.bound
                && s.expires_at_day == slot.expires_at_day
                && s.item_class == slot.item_class
                && s.quality == slot.quality
                && s.quantity
                    .checked_add(slot.quantity)
                    .is_some_and(|quantity| quantity <= ITEM_STACK_LIMIT)
            {
                next.bag[index].as_mut().unwrap().quantity += slot.quantity;
                *self = next;
                return true;
            }
        }
        // Find empty slot
        let Some(index) = next.bag.iter().position(Option::is_none) else {
            return false;
        };
        let mut slot = slot;
        next.prepare_source_item_for_insert(&mut slot);
        let source_instance_id = slot.source_instance_id;
        next.bag[index] = Some(slot);
        next.note_source_item_appended(ItemContainer::Bag, source_instance_id);
        *self = next;
        true
    }

    /// Resolve the source pickup list before disconnect/reconnect persistence.
    ///
    /// `SavePickItem` removes the held node before scanning carry receivers,
    /// so an unmerged node keeps its identity and appends to the carry tail.
    /// The Windows server may append multiple nodes even though its client
    /// exposes only the newest one through a single pointer. Preserve that
    /// ordered hidden prefix. The fixed web geometry fails closed when no
    /// merge or empty visual slot exists: unplaced nodes remain durable rather
    /// than overflowing or losing an item.
    pub fn recover_source_cursor_into_bag(&mut self) -> bool {
        if self.pending_pick_items.is_empty() && self.cursor.is_none() {
            return false;
        }
        if self
            .pending_pick_items
            .iter()
            .chain(self.cursor.iter())
            .any(|item| {
                item.name.is_empty() || item.quantity == 0 || item.quantity > ITEM_STACK_LIMIT
            })
        {
            return false;
        }
        let mut next = self.clone();
        let mut pick_items = std::mem::take(&mut *next.pending_pick_items);
        if let Some(cursor) = next.cursor.take() {
            pick_items.push(cursor);
        }
        let mut remaining = Vec::new();
        let mut recovered = false;
        for item in pick_items {
            if next.add_to_bag(item.clone()) {
                recovered = true;
            } else {
                remaining.push(item);
            }
        }
        if let Some(cursor) = remaining.pop() {
            *next.pending_pick_items = remaining;
            next.cursor = Some(cursor);
        }
        *self = next;
        recovered
    }
}

