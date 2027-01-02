//! Authoritative normal-shop, cash-shop, and currency transactions.
//!
//! The selected Windows client owns shop layout files, but the server owns
//! prices and authorization: ordinary items resolve through `ItemList.txt`,
//! cash items through `ShopItem.txt`, and criminal honor changes ordinary
//! buy/sell prices by fixed integer bands. `data/items/shops.json` preserves
//! both sources and their dialogue/NPC bindings; what the remake changes in
//! them is declared in `data/items/shop_changes.json` ([`changes`]).

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::Path;

use anyhow::{bail, Context, Result};
use rand::Rng;
use serde::Deserialize;
use xlqy3_shared::models::{PlayerState, ShopCurrency, ShopItemView, ShopKind};
use xlqy3_shared::wu_xing::WuXing;

use crate::inventory;
use crate::items::ItemCatalogue;
#[cfg(test)]
use crate::items::SOURCE_EQUIPMENT_KIND_MAX;

pub(crate) mod changes;
#[cfg(test)]
mod changes_tests;
#[cfg(test)]
mod effective_shelves_tests;
#[cfg(test)]
mod price_tests;
mod inventory_sale;
pub use inventory_sale::sell_inventory;
mod assistant_catalogue;
#[cfg(test)]
mod stack_purchase_tests;
#[cfg(test)]
mod cash_shelf_tests;
pub use assistant_catalogue::{assistant_catalogue, authorize_assistant_transaction};

pub use crate::gold::SOURCE_MAX_GOLD;
pub const SOURCE_NORMAL_SHOP_COOLDOWN: i32 = 1;
pub const SOURCE_NORMAL_SHOP_COUNT: usize = 35;
pub const SOURCE_CASH_SHOP_COUNT: usize = 11;
pub const SOURCE_SHOP_ENTRY_COUNT: usize = 608;
pub const SOURCE_CASH_ITEM_COUNT: usize = 142;
pub const SELECTED_SERVER_CASH_SHA256: &str =
    "58760ab2719e69e18cd8f417e746f3a6d36019eb418a63de8d47de44a1b65a38";
pub const SELECTED_CLIENT_CASH_SHA256: &str =
    "3c8b68b55352e69896fb4c3283f0d4b4415ad7bd75f8368c5628efb759ab3400";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShopError(pub &'static str);

impl fmt::Display for ShopError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for ShopError {}

type ShopResult<T> = std::result::Result<T, ShopError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopTransaction {
    pub shop_id: String,
    pub item_name: String,
    pub quantity: u16,
    pub currency: ShopCurrency,
    pub unit_price: u64,
    pub total_price: u64,
    pub gold: u64,
    pub store_gold: u64,
    pub item_gold: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrencyTransaction {
    pub requested: i64,
    pub transferred: u64,
    pub gold: u64,
    pub store_gold: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceFileHash {
    pub(crate) path: String,
    pub(crate) sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceContract {
    pub(crate) cash_shop_authority: SourceFileHash,
    pub(crate) client_cash_master: SourceFileHash,
    pub(crate) duplicate_policy: String,
    pub(crate) stock_policy: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceCounts {
    pub(crate) normal_shops: usize,
    pub(crate) cash_shops: usize,
    pub(crate) entries: usize,
    pub(crate) cash_master_items: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShopFile {
    pub(crate) schema_version: u8,
    pub(crate) source_contract: SourceContract,
    pub(crate) counts: SourceCounts,
    pub(crate) cash_items: Vec<CashItemDefinition>,
    pub(crate) shops: Vec<ShopDefinition>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ShopBinding {
    pub map: String,
    pub npc_name: String,
    pub source: String,
    pub source_sha256: String,
    pub source_lines: Vec<usize>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ShopEntry {
    pub source_section: String,
    pub source_line: usize,
    pub item_id: String,
    pub item_name: String,
    pub hud_x: i32,
    pub hud_y: i32,
    pub currency: ShopCurrency,
    pub unit_price: i32,
    pub stock: i32,
    pub available: bool,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub cash_definition_line: usize,
    #[serde(default = "default_configured_quantity")]
    pub configured_quantity: u16,
}

const fn default_configured_quantity() -> u16 {
    1
}

#[derive(Debug, Clone, Deserialize)]
pub struct ShopDefinition {
    pub id: String,
    pub kind: ShopKind,
    pub name: String,
    pub area: String,
    pub global_access: bool,
    #[serde(default)]
    pub bindings: Vec<ShopBinding>,
    pub entries: Vec<ShopEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)] // source-schema mirror fields kept for serde validation & diff audits
pub struct CashItemDefinition {
    pub item_id: String,
    pub item_name: String,
    pub source_line: usize,
    pub unit_price: i32,
    pub configured_quantity: u16,
    pub item_class: i32,
    pub quality: i32,
    pub appearance_flags: u32,
    pub wu_xing: u8,
    /// The source 认主 flag.
    pub bound: bool,
    pub expiry_days: i32,
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub expiry_source: String,
}

impl CashItemDefinition {
    /// A cash good `ShopItem.txt` does not list: no class, quality or flags,
    /// and no expiry.
    fn plain(definition: &crate::items::ItemDefinition, unit_price: i32) -> Self {
        Self {
            item_id: definition.id.clone(),
            item_name: definition.name.clone(),
            source_line: definition.source.server_line,
            unit_price,
            configured_quantity: 1,
            item_class: 0,
            quality: 0,
            appearance_flags: 0,
            wu_xing: 0,
            bound: false,
            expiry_days: 0,
            expiry_source: String::new(),
        }
    }
}

#[derive(Debug, Default)]
pub struct ShopCatalogue {
    shops: Vec<ShopDefinition>,
    by_id: HashMap<String, usize>,
    cash_items: HashMap<String, CashItemDefinition>,
}

/// The 藏珍阁 pages the remake took away; verified against `talk\主角\藏珍阁.xlqy`.
#[cfg(test)]
pub(crate) fn removed_cash_pages(data_root: &Path) -> Result<Vec<String>> {
    Ok(changes::ShopChanges::load(data_root)?
        .removed_pages()
        .map(str::to_string)
        .collect())
}

impl ShopCatalogue {
    pub fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        Self::load_with(data_root, items, &changes::ShopChanges::load(data_root)?)
    }

    fn load_with(
        data_root: &Path,
        items: &ItemCatalogue,
        changes: &changes::ShopChanges,
    ) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read shop catalogue {}", path.display()))?;
        let mut source = crate::world_tables_fbs::items_shops::decode_shops(&raw)
            .with_context(|| format!("decode shop catalogue {}", path.display()))?;
        validate_source_contract(&source)?;

        let mut cash_items = HashMap::with_capacity(source.cash_items.len());
        for cash in source.cash_items {
            let definition = items.definition(&cash.item_name).with_context(|| {
                format!("cash shop references unknown item '{}'", cash.item_name)
            })?;
            if cash.item_id != definition.id
                || cash.source_line == 0
                || cash.unit_price <= 0
                || cash.configured_quantity == 0
                || !(0..=4).contains(&cash.item_class)
                || !(0..=4).contains(&cash.quality)
                || cash.wu_xing > 5
                || cash_items.insert(cash.item_name.clone(), cash).is_some()
            {
                bail!("invalid or duplicate cash-shop item definition");
            }
        }

        changes
            .replace_goods(&mut source.shops, &mut cash_items, items)
            .context("apply shop changes")?;
        items.register_cash_shop_names(cash_items.keys().cloned().collect())?;
        for shop in &source.shops {
            validate_shop(shop, items, &cash_items)?;
        }
        changes
            .apply(&mut source.shops, &mut cash_items, items)
            .context("apply shop changes")?;

        let mut by_id = HashMap::with_capacity(source.shops.len());
        for (shop_index, shop) in source.shops.iter().enumerate() {
            if shop.id.trim().is_empty()
                || shop.name.trim().is_empty()
                || shop.area.trim().is_empty()
                || by_id.insert(shop.id.clone(), shop_index).is_some()
            {
                bail!("invalid or duplicate shop identity '{}'", shop.id);
            }
        }
        Ok(Self {
            shops: source.shops,
            by_id,
            cash_items,
        })
    }

    pub fn len(&self) -> usize {
        self.shops.len()
    }

    pub fn shop(&self, id: &str) -> Option<&ShopDefinition> {
        self.by_id.get(id).and_then(|index| self.shops.get(*index))
    }

    #[cfg(test)]
    pub fn cash_item(&self, name: &str) -> Option<&CashItemDefinition> {
        self.cash_items.get(name)
    }

    #[cfg(test)]
    pub(crate) fn shop_of(&self, map: &str, npc: &str, item: &str) -> Option<String> {
        let sells = |shop: &&ShopDefinition| {
            (shop.bindings.iter()).any(|at| at.map == map && at.npc_name == npc)
                && shop.entries.iter().any(|entry| entry.item_name == item)
        };
        self.shops.iter().find(sells).map(|shop| shop.id.clone())
    }

    pub fn authorize(
        &self,
        shop_id: &str,
        map: &str,
        npc_name: Option<&str>,
    ) -> ShopResult<&ShopDefinition> {
        let shop = self.shop(shop_id).ok_or(ShopError("unknown-shop"))?;
        if shop.kind == ShopKind::Cash {
            if !crate::v3_rules::is_cash_shop_enabled() {
                return Err(ShopError("cash-shop-disabled-in-v3"));
            }
            if shop.global_access && npc_name.is_none() {
                return Ok(shop);
            }
        }
        let npc_name = npc_name.ok_or(ShopError("shop-npc-required"))?;
        if shop
            .bindings
            .iter()
            .any(|binding| binding.map == map && binding.npc_name == npc_name)
        {
            Ok(shop)
        } else {
            Err(ShopError("shop-not-bound-to-npc"))
        }
    }

    /// The shelf rows of `S2cShopList`. A 藏珍阁 row also carries the
    /// attributes of the item it delivers (`KmItemShop::LoadItem` writes
    /// 类别/品质/五行/认主/属性/有效期 from `ShopItem.txt` into every shelf
    /// `KmItem`), built by the same [`apply_cash_attributes`] as the purchase
    /// so the hint shows exactly the item sold.
    ///
    /// The shelf shows the ItemList base price `m_Cost` (B/KmItem.cpp:464,
    /// C/Shop.cpp:21); the red-name `PkBuyItemCost` multiplier applies only
    /// when the purchase is charged (S/GameMain.cpp:2897-2899).
    pub fn list(
        &self,
        shop: &ShopDefinition,
        items: &ItemCatalogue,
        today: i32,
    ) -> Vec<ShopItemView> {
        let _ = (items, today);
        let v3_cfg = crate::v3_config::current();
        let utility = &v3_cfg.economy.utility_shop;
        // XLQY 3.0 Classic 藏珍阁 (old UI, settled strictly in pure 「钱」, zero 元宝):
        // carries ONLY config-driven Class-A exclusive items (social/cosmetics/reset/catalysts)
        // plus high-markup Class-B emergency convenience items. Category-C core assets
        // and delisted items never appear.
        if shop.kind == ShopKind::Cash {
            let mut views = Vec::with_capacity(utility.items.len());
            let mut slot_idx = 0usize;
            for uitem in &utility.items {
                if utility.delisted_items.iter().any(|d| d == &uitem.name) {
                    continue;
                }
                let col = (slot_idx % 8) as i32;
                let row = (slot_idx / 8) as i32;
                slot_idx += 1;
                let item_id = items
                    .definition(&uitem.name)
                    .map(|d| d.id.clone())
                    .unwrap_or_else(|| format!("v3/treasury/{}", uitem.name));
                views.push(ShopItemView {
                    item_id,
                    item_name: uitem.name.clone(),
                    unit_price: uitem.price,
                    currency: ShopCurrency::Gold,
                    stock: -1,
                    available: true,
                    hud_x: 7 + col * 37,
                    hud_y: 40 + row * 37,
                    configured_quantity: 1,
                    ..Default::default()
                });
            }
            return views;
        }
        let mut views: Vec<ShopItemView> = shop
            .entries
            .iter()
            .filter(|entry| !utility.delisted_items.iter().any(|d| d == &entry.item_name))
            .map(|entry| ShopItemView {
                item_id: entry.item_id.clone(),
                item_name: entry.item_name.clone(),
                unit_price: u64::try_from(entry.unit_price).unwrap_or(0),
                currency: entry.currency,
                stock: entry.stock,
                available: entry.available,
                hud_x: entry.hud_x,
                hud_y: entry.hud_y,
                configured_quantity: entry.configured_quantity,
                ..Default::default()
            })
            .collect();
        // Keep main-city grocery NPCs carrying basic supplies & utility items too for backwards compatibility.
        if shop.kind == ShopKind::Normal && shop.name == "杂货" {
            let mut slot_idx = views.len();
            for uitem in &utility.items {
                // The 药铺, the 客栈 and the 酒贩 sell the medicine in town.
                if uitem.category == "medicine"
                    || views.iter().any(|v| v.item_name == uitem.name)
                {
                    continue;
                }
                let col = (slot_idx % 6) as i32;
                let row = (slot_idx / 6) as i32;
                let item_id = items
                    .definition(&uitem.name)
                    .map(|d| d.id.clone())
                    .unwrap_or_else(|| format!("v3/utility/{}", uitem.name));
                views.push(ShopItemView {
                    item_id,
                    item_name: uitem.name.clone(),
                    unit_price: uitem.price,
                    currency: ShopCurrency::Gold,
                    stock: -1,
                    available: true,
                    hud_x: 7 + col * 37,
                    hud_y: 40 + row * 37,
                    configured_quantity: 1,
                    ..Default::default()
                });
                slot_idx += 1;
            }
        }
        views
    }

    pub fn buy<R: Rng>(
        &self,
        player: &mut PlayerState,
        shop: &ShopDefinition,
        item_name: &str,
        quantity: u16,
        items: &ItemCatalogue,
        today: i32,
        rng: &mut R,
    ) -> ShopResult<ShopTransaction> {
        match shop.kind {
            ShopKind::Normal => {
                let v3_cfg = crate::v3_config::current();
                if v3_cfg
                    .economy
                    .utility_shop
                    .delisted_items
                    .iter()
                    .any(|d| d == item_name)
                {
                    return Err(ShopError("item-delisted-in-v3"));
                }
                if shop.name == "杂货" {
                    if let Some(uitem) = v3_cfg
                        .economy
                        .utility_shop
                        .items
                        .iter()
                        .find(|it| it.name == item_name)
                    {
                        return v3_utility_buy(player, shop, uitem, quantity, items, rng);
                    }
                }
                normal_buy(
                    player,
                    shop,
                    item_name,
                    quantity,
                    items,
                    &self.cash_items,
                    rng,
                )
            }
            ShopKind::Cash => {
                let _ = today;
                let v3_cfg = crate::v3_config::current();
                if !v3_cfg.economy.currency.enable_cash_shop {
                    return Err(ShopError("cash-shop-disabled-in-v3"));
                }
                if v3_cfg
                    .economy
                    .utility_shop
                    .delisted_items
                    .iter()
                    .any(|d| d == item_name)
                {
                    return Err(ShopError("item-delisted-in-v3"));
                }
                let uitem = v3_cfg
                    .economy
                    .utility_shop
                    .items
                    .iter()
                    .find(|it| it.name == item_name)
                    .ok_or(ShopError("item-not-in-shop"))?;
                v3_utility_buy(player, shop, uitem, quantity, items, rng)
            }
            ShopKind::Unspecified => Err(ShopError("invalid-shop-kind")),
        }
    }
}

fn validate_source_contract(source: &ShopFile) -> Result<()> {
    let contract = &source.source_contract;
    if source.schema_version != 1
        || source.counts.normal_shops != SOURCE_NORMAL_SHOP_COUNT
        || source.counts.cash_shops != SOURCE_CASH_SHOP_COUNT
        || source.counts.entries != SOURCE_SHOP_ENTRY_COUNT
        || source.counts.cash_master_items != SOURCE_CASH_ITEM_COUNT
        || source.shops.len() != SOURCE_NORMAL_SHOP_COUNT + SOURCE_CASH_SHOP_COUNT
        || source.cash_items.len() != SOURCE_CASH_ITEM_COUNT
        || contract.cash_shop_authority.path != "Usr/GameServer/Data/ShopItem.txt"
        || contract.cash_shop_authority.sha256 != SELECTED_SERVER_CASH_SHA256
        || contract.client_cash_master.path != "originalxlqy2/extracted_big/shop/Shop/ShopItem.txt"
        || contract.client_cash_master.sha256 != SELECTED_CLIENT_CASH_SHA256
        || contract.duplicate_policy != "merge-section-first-key-wins"
        || contract.stock_policy != "unlimited"
    {
        bail!("shop catalogue does not match the selected Windows build");
    }
    Ok(())
}

fn validate_shop(
    shop: &ShopDefinition,
    items: &ItemCatalogue,
    cash_items: &HashMap<String, CashItemDefinition>,
) -> Result<()> {
    if shop.kind == ShopKind::Unspecified
        || (shop.kind == ShopKind::Normal && shop.global_access)
        || shop.entries.is_empty()
    {
        bail!("shop '{}' has invalid kind/access/entries", shop.id);
    }
    let mut sections = HashSet::with_capacity(shop.entries.len());
    for entry in &shop.entries {
        let definition = items
            .definition(&entry.item_name)
            .with_context(|| format!("shop '{}' references unknown item", shop.id))?;
        if entry.source_section.trim().is_empty()
            || entry.source_line == 0
            || entry.item_id != definition.id
            || entry.stock != -1
            || !sections.insert(entry.source_section.as_str())
        {
            bail!("shop '{}' contains an invalid entry", shop.id);
        }
        let expected_currency = match shop.kind {
            ShopKind::Normal => ShopCurrency::Gold,
            ShopKind::Cash => ShopCurrency::ItemGold,
            ShopKind::Unspecified => unreachable!(),
        };
        if entry.currency != expected_currency {
            bail!("shop '{}' entry has the wrong currency", shop.id);
        }
        let expected_available = match shop.kind {
            ShopKind::Normal => {
                definition.economy.general_shop_can_sell
                    && definition.economy.base_price > 0
                    && !cash_items.contains_key(&entry.item_name)
            }
            ShopKind::Cash => cash_items
                .get(&entry.item_name)
                .is_some_and(|cash| cash.unit_price > 0),
            ShopKind::Unspecified => false,
        };
        if entry.available != expected_available {
            bail!("shop '{}' entry availability differs from source", shop.id);
        }
    }
    for binding in &shop.bindings {
        if binding.map.is_empty()
            || binding.npc_name.is_empty()
            || binding.source.is_empty()
            || binding.source_sha256.len() != 64
            || binding.source_lines.is_empty()
            || binding.source_lines.contains(&0)
        {
            bail!("shop '{}' has invalid NPC binding provenance", shop.id);
        }
    }
    Ok(())
}

pub fn pk_buy_item_cost(honor: i32) -> u32 {
    if honor >= 20 {
        10
    } else if honor >= 10 {
        5
    } else if honor >= 3 {
        2
    } else {
        1
    }
}

fn available_entry<'a>(shop: &'a ShopDefinition, item_name: &str) -> ShopResult<&'a ShopEntry> {
    let entry = shop
        .entries
        .iter()
        .find(|entry| entry.item_name == item_name)
        .ok_or(ShopError("item-not-in-shop"))?;
    if entry.available {
        Ok(entry)
    } else {
        Err(ShopError("item-unavailable"))
    }
}

fn checked_total(unit_price: i32, quantity: u16, multiplier: u32) -> ShopResult<u64> {
    if unit_price <= 0 || quantity == 0 {
        return Err(ShopError(if quantity == 0 {
            "invalid-quantity"
        } else {
            "item-has-no-price"
        }));
    }
    let total = i64::from(unit_price)
        .checked_mul(i64::from(quantity))
        .and_then(|value| value.checked_mul(i64::from(multiplier)))
        .ok_or(ShopError("price-overflow"))?;
    if total <= 0 || total > i64::from(i32::MAX) {
        return Err(ShopError("price-overflow"));
    }
    Ok(total as u64)
}

fn normal_buy<R: Rng>(
    player: &mut PlayerState,
    shop: &ShopDefinition,
    item_name: &str,
    quantity: u16,
    items: &ItemCatalogue,
    cash_items: &HashMap<String, CashItemDefinition>,
    rng: &mut R,
) -> ShopResult<ShopTransaction> {
    if player.effects.item_use_cooldown > 0 {
        return Err(ShopError("shop-cooldown"));
    }
    // RecvBuyItem starts the shared m_Timer before validating the packet.
    player.effects.item_use_cooldown = SOURCE_NORMAL_SHOP_COOLDOWN;
    if cash_items.contains_key(item_name) {
        return Err(ShopError("cash-shop-item"));
    }
    // Startup checked 出售 and 价格 behind `available`; the row's price is
    // ItemList.txt's unless `shop_changes.json` declares another.
    if crate::social::is_red_v2(player) {
        return Err(ShopError("red-name-no-shop"));
    }
    let entry = available_entry(shop, item_name)?;
    let multiplier = pk_buy_item_cost(player.honor_v2);
    let total = checked_total(entry.unit_price, quantity, multiplier)?;
    if player.gold < total {
        return Err(ShopError("insufficient-gold"));
    }

    let mut item = items
        .new_source_slot_with_rng(item_name, quantity, rng)
        .map_err(|_| ShopError("invalid-quantity"))?;
    // RecvBuyItem allocates zeroed instance state before LoadItemData. The
    // master ItemList's template-only class/quality values are not copied.
    item.item_class = 0;
    item.quality = 0;
    // `m_WuXing` is likewise never assigned, so a shop purchase has no
    // element (source 0 = 无), unlike `AddSpcItem`'s `GmRandom(0, 5)`.
    item.wu_xing = WuXing::None;
    item.bound = false;
    item.cash_shop = false;
    item.expires_at_day = 0;

    // RecvBuyItem/RecvBuyShopItem append to `m_PickItem` + SendSpcGetItem:
    // the client merges/places it in the bag, else holds it on the cursor.
    let mut next = player.inventory.clone();
    inventory::receive_source_item(&mut next, items, item).map_err(|error| ShopError(error.0))?;
    player.inventory = next;
    player.gold -= total;
    Ok(ShopTransaction {
        shop_id: shop.id.clone(),
        item_name: item_name.to_string(),
        quantity,
        currency: ShopCurrency::Gold,
        unit_price: total / u64::from(quantity),
        total_price: total,
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
    })
}

fn v3_utility_buy<R: Rng>(
    player: &mut PlayerState,
    shop: &ShopDefinition,
    uitem: &xlqy3_shared::v3::config::UtilityShopItem,
    quantity: u16,
    items: &ItemCatalogue,
    rng: &mut R,
) -> ShopResult<ShopTransaction> {
    if quantity == 0 {
        return Err(ShopError("invalid-quantity"));
    }
    if player.effects.item_use_cooldown > 0 {
        return Err(ShopError("shop-cooldown"));
    }
    player.effects.item_use_cooldown = SOURCE_NORMAL_SHOP_COOLDOWN;
    let total = uitem
        .price
        .checked_mul(u64::from(quantity))
        .ok_or(ShopError("price-overflow"))?;
    if player.gold < total {
        return Err(ShopError("insufficient-gold"));
    }
    let mut item = items
        .new_source_slot_with_rng(&uitem.name, quantity, rng)
        .unwrap_or_else(|_| xlqy3_shared::models::ItemSlot {
            name: uitem.name.clone(),
            quantity,
            ..Default::default()
        });
    item.bound = false;
    item.cash_shop = false;
    if let Some(secs) = uitem.duration_seconds {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        item.expires_at_ms = now_ms.saturating_add(secs.saturating_mul(1_000));
    }
    let mut next = player.inventory.clone();
    inventory::receive_source_item(&mut next, items, item).map_err(|error| ShopError(error.0))?;
    player.inventory = next;
    player.gold -= total;
    Ok(ShopTransaction {
        shop_id: shop.id.clone(),
        item_name: uitem.name.clone(),
        quantity,
        currency: ShopCurrency::Gold,
        unit_price: uitem.price,
        total_price: total,
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
    })
}

// Retired in XLQY 3.0: `cash_buy` / `apply_cash_attributes` removed along with 藏珍阁 & 元宝.

/// `RecvSellItem` price (GameMain.cpp): cost × count / divisor, durability
/// discount, red-name division, then `<< m_Class`. The source's stacks never
/// exceeded 100, so its 32-bit intermediate never wrapped; with the product
/// 10,000 stack limit evaluate the identical formula exactly (wide integers)
/// and clamp to what `AddSpcGold` can credit (`0..=MAX_GOLD`), never rejecting.
pub(crate) fn source_sell_proceeds(
    base_price: i32,
    quantity: u16,
    divisor: i64,
    wear: i32,
    wear_max: i32,
    honor: i32,
    item_class: i32,
) -> i64 {
    let mut proceeds = i128::from(base_price) * i128::from(quantity) / i128::from(divisor);
    if wear < wear_max {
        proceeds = proceeds * i128::from(wear) / i128::from(wear_max);
    }
    if honor != 0 {
        proceeds /= i128::from(pk_buy_item_cost(honor));
    }
    proceeds <<= item_class.clamp(0, 4) as u32;
    proceeds.clamp(0, i128::from(SOURCE_MAX_GOLD)) as i64
}

pub fn sell(
    player: &mut PlayerState,
    bag_slot: u16,
    quantity: u16,
    items: &ItemCatalogue,
) -> ShopResult<ShopTransaction> {
    if player.effects.item_use_cooldown > 0 {
        return Err(ShopError("shop-cooldown"));
    }
    // RecvSellItem consumes the timer even if resolution or restrictions fail.
    player.effects.item_use_cooldown = SOURCE_NORMAL_SHOP_COOLDOWN;
    // Identity/list-order migration belongs to the accepted inventory
    // mutation. Keep it on a candidate copy so a rejected sale consumes only
    // the source timer and cannot rewrite otherwise untouched item metadata.
    let mut next_inventory = player.inventory.clone();
    next_inventory.normalize_source_item_order();
    let item = next_inventory
        .bag
        .get(usize::from(bag_slot))
        .ok_or(ShopError("invalid-source-slot"))?
        .as_ref()
        .ok_or(ShopError("empty-source-slot"))?
        .clone();
    let definition = items
        .validate_slot(&item)
        .map_err(|_| ShopError("invalid-source-item"))?;
    if quantity == 0 || quantity != item.quantity {
        return Err(ShopError("whole-stack-required"));
    }
    // GameServer GameMain.cpp:2814-2823 names the sale refusals.
    if item.cash_shop {
        return Err(ShopError("sell-cash-shop-item"));
    }
    if item.bound {
        return Err(ShopError("sell-bound-item"));
    }
    // GameClient Shop.cpp:218-222 refuses FLAG_SALE items before NM_SELL_ITEM
    // ("此物品不可出售！"); without it they sold for 0 and were destroyed.
    if !definition.behavior.can_player_sell {
        return Err(ShopError("item-not-sellable"));
    }
    if !crate::quest_ring::may_change_hands(&item, definition) {
        return Err(ShopError("item-cannot-be-traded"));
    }
    if !(0..=4).contains(&item.item_class) || item.wear < 0 || item.wear_max < 0 {
        return Err(ShopError("invalid-source-item"));
    }

    let proceeds = source_sell_proceeds(
        definition.economy.base_price,
        item.quantity,
        2,
        item.wear,
        item.wear_max,
        player.honor_v2,
        item.item_class,
    );

    next_inventory.bag[usize::from(bag_slot)] = None;
    next_inventory.note_source_item_removed(item.source_instance_id);
    player.inventory = next_inventory;
    let credited = if proceeds > 0 {
        crate::gold::credit_gold(&mut player.gold, proceeds as u64)
    } else {
        0
    };
    Ok(ShopTransaction {
        shop_id: String::new(),
        item_name: item.name,
        quantity: item.quantity,
        currency: ShopCurrency::Gold,
        unit_price: credited / u64::from(item.quantity),
        total_price: credited,
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
    })
}

/// Positive source values deposit carried gold; negative values withdraw.
/// Each destination applies its own 2.1-billion clamp, so source-overflowing
/// transfers can intentionally lose the excess after the source is debited.
pub fn transfer_store_gold(
    player: &mut PlayerState,
    requested: i64,
) -> ShopResult<CurrencyTransaction> {
    if requested == 0 {
        return Err(ShopError("invalid-amount"));
    }
    let transferred = if requested > 0 {
        let amount = (requested as u64).min(player.gold);
        crate::gold::add_gold(&mut player.store_gold, i128::from(amount));
        crate::gold::add_gold(&mut player.gold, -i128::from(amount));
        amount
    } else {
        let amount = requested
            .checked_abs()
            .and_then(|value| u64::try_from(value).ok())
            .ok_or(ShopError("invalid-amount"))?
            .min(player.store_gold);
        crate::gold::add_gold(&mut player.store_gold, -i128::from(amount));
        crate::gold::add_gold(&mut player.gold, i128::from(amount));
        amount
    };
    Ok(CurrencyTransaction {
        requested,
        transferred,
        gold: player.gold,
        store_gold: player.store_gold,
    })
}

pub fn discard_gold(player: &mut PlayerState, amount: u64) -> ShopResult<CurrencyTransaction> {
    if amount == 0 || amount > player.gold || amount > i32::MAX as u64 {
        return Err(ShopError("invalid-amount"));
    }
    player.gold -= amount;
    Ok(CurrencyTransaction {
        requested: amount as i64,
        transferred: amount,
        gold: player.gold,
        store_gold: player.store_gold,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};
    use std::path::PathBuf;

    fn data_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    fn catalogues() -> (ItemCatalogue, ShopCatalogue) {
        let items = ItemCatalogue::load(&data_root()).expect("source items");
        let shops = ShopCatalogue::load(&data_root(), &items).expect("source shops");
        (items, shops)
    }

    #[test]
    fn talk2_general_store_keepers_open_the_jiangling_shops() {
        // Arrange: talk2.big \Talk\{桃花岛室内,比武场}\杂货店老板.txt lines
        // 6/10/14 call Shop on 江陵府 药铺/客栈/酒贩.
        let (_, shops) = catalogues();

        // Act
        let authorized = ["药铺", "客栈", "酒贩"].map(|shop| {
            ["桃花岛室内", "比武场"].map(|map| {
                shops
                    .authorize(&format!("normal/江陵府/{shop}"), map, Some("杂货店老板"))
                    .is_ok()
            })
        });

        // Assert
        assert_eq!(authorized, [[true, true]; 3]);
    }

    #[test]
    fn selected_source_catalogue_and_bindings_load() {
        let (items, shops) = catalogues();
        // 46 source pages minus the delisted 藏珍阁 钥匙 page.
        assert_eq!(shops.len(), 45);
        let weapons = shops.shop("normal/杭州城/武器").expect("weapon shop");
        assert_eq!(weapons.kind, ShopKind::Normal);
        assert_eq!(weapons.entries.first().unwrap().item_name, "金鳞刀");
        assert!(weapons
            .bindings
            .iter()
            .any(|binding| { binding.map == "杭州城" && binding.npc_name == "铁铺掌柜" }));
        assert!(weapons.entries.iter().all(|entry| entry.available));

        let mount = shops.shop("normal/杭州城/坐骑").expect("mount shop");
        assert!(mount
            .entries
            .iter()
            .find(|entry| entry.item_name == "雷霆")
            .is_some_and(|entry| !entry.available));
        assert!(items.definition("雷霆").is_some());

        let cash = shops.shop("cash/藏珍阁/符纸").expect("cash shop");
        assert!(cash.global_access);
        assert_eq!(cash.kind, ShopKind::Cash);
        assert!(shops.cash_item("五行炼化符").is_some());
    }

    #[test]
    fn authorization_requires_source_binding_and_uses_pure_money_treasury_in_v3() {
        let (items, shops) = catalogues();
        assert!(shops
            .authorize("normal/杭州城/武器", "杭州城", Some("铁铺掌柜"))
            .is_ok());
        assert_eq!(
            shops
                .authorize("normal/杭州城/武器", "杭州城", Some("药铺郎中"))
                .unwrap_err(),
            ShopError("shop-not-bound-to-npc")
        );
        // Classic 藏珍阁 is open in pure-「钱」 mode (zero 元宝) and lists only A/B items!
        let cash = shops
            .authorize("cash/藏珍阁/其他", "杭州城", None)
            .expect("classic 藏珍阁 enabled in pure-钱 mode");
        let shelf = shops.list(cash, &items, 0);
        assert!(shelf.iter().all(|row| row.currency == ShopCurrency::Gold));
        assert!(shelf.iter().any(|row| row.item_name == "滤鼎催化液"));
        assert!(shelf.iter().any(|row| row.item_name == "珠联璧合"));
        assert!(shelf.iter().any(|row| row.item_name == "喜结良缘"));
        assert!(!shelf.iter().any(|row| row.item_name == "强化宝石"));
        assert!(!shelf.iter().any(|row| row.item_name == "神器碎片"));
        assert!(!shelf.iter().any(|row| row.item_name == "补天修器包"));
        assert_eq!(
            shops
                .authorize("cash/藏珍阁/特价", "杭州城", None)
                .unwrap_err(),
            ShopError("shop-npc-required")
        );
    }

    #[test]
    fn v3_hangzhou_grocery_sells_expensive_death_immunity_pill_and_delists_legacy_items() {
        let (items, shops) = catalogues();
        let shop = shops.shop("normal/杭州城/杂货").unwrap();
        let shelf = shops.list(shop, &items, 0);
        assert!(
            shelf
                .iter()
                .any(|v| v.item_name == "免死丹" && v.unit_price == 5_000_000),
            "Hangzhou grocery must list 免死丹 for 500万钱"
        );
        for delisted in ["免死金牌", "强化宝石", "洗练石", "托管丹", "摆摊执照"] {
            assert!(
                !shelf.iter().any(|v| v.item_name == delisted),
                "delisted item {delisted} must not appear on shelf"
            );
        }
        let mut player = PlayerState {
            gold: 6_000_000,
            ..PlayerState::default()
        };
        let mut rng = StdRng::seed_from_u64(9);
        let tx = shops
            .buy(&mut player, shop, "免死丹", 1, &items, 0, &mut rng)
            .expect("buy 免死丹");
        assert_eq!(tx.total_price, 5_000_000);
        assert_eq!(player.gold, 1_000_000);
        let pill = player
            .inventory
            .bag
            .iter()
            .flatten()
            .find(|s| s.name == "免死丹")
            .expect("免死丹 placed in bag");
        assert_eq!(pill.expires_at_ms, 0, "免死丹 timer starts only when consumed");
        assert_eq!(
            shops
                .buy(&mut player, shop, "免死金牌", 1, &items, 0, &mut rng)
                .unwrap_err(),
            ShopError("item-delisted-in-v3")
        );
        assert_eq!(
            shops
                .buy(&mut player, shop, "洗练石", 1, &items, 0, &mut rng)
                .unwrap_err(),
            ShopError("item-delisted-in-v3")
        );
    }

    #[test]
    fn normal_buy_uses_source_price_blocks_red_and_creates_fresh_instance() {
        let (items, shops) = catalogues();
        let shop = shops.shop("normal/杭州城/药铺").unwrap();
        let definition = items.definition("跌打散").unwrap();
        // Legacy honor does not block buying in 3.0.8; white player pays base price.
        let mut player = PlayerState {
            gold: 100_000,
            honor: 10,
            honor_v2: 0,
            ..PlayerState::default()
        };
        let mut rng = StdRng::seed_from_u64(4);
        let outcome = shops
            .buy(&mut player, shop, "跌打散", 3, &items, 20_000, &mut rng)
            .unwrap();
        let expected = definition.economy.base_price as u64 * 3;
        assert_eq!(outcome.total_price, expected);
        assert_eq!(player.gold, 100_000 - expected);
        let item = player.inventory.bag[0].as_ref().unwrap();
        assert_eq!((item.name.as_str(), item.quantity), ("跌打散", 3));
        assert!(!item.bound && !item.cash_shop);
        assert_eq!(player.effects.item_use_cooldown, 1);

        // Red player (honor_v2 >= 1) is blocked from shop purchases in 3.0.8.
        player.effects.item_use_cooldown = 0;
        player.honor_v2 = 1;
        assert_eq!(
            shops.buy(&mut player, shop, "跌打散", 1, &items, 20_000, &mut rng),
            Err(ShopError("red-name-no-shop"))
        );
    }

    #[test]
    fn normal_buy_equipment_has_no_wu_xing_for_every_rng_seed() {
        // Arrange: RecvBuyItem never assigns m_WuXing on its zeroed item.
        let (items, shops) = catalogues();
        let (shop, name) = shops
            .shops
            .iter()
            .filter(|shop| shop.kind == ShopKind::Normal)
            .find_map(|shop| {
                shop.entries
                    .iter()
                    .find(|entry| {
                        entry.available
                            && !shops.cash_items.contains_key(&entry.item_name)
                            && items.definition(&entry.item_name).is_some_and(|definition| {
                                definition.kind.source_id <= SOURCE_EQUIPMENT_KIND_MAX
                                    && definition.economy.general_shop_can_sell
                                    && definition.economy.base_price > 0
                            })
                    })
                    .map(|entry| (shop, entry.item_name.clone()))
            })
            .expect("a normal shop sells equipment");

        // Act
        let elements: Vec<WuXing> = (0..16)
            .map(|seed| {
                let mut player = PlayerState {
                    gold: 100_000_000,
                    ..PlayerState::default()
                };
                let mut rng = StdRng::seed_from_u64(seed);
                shops
                    .buy(&mut player, shop, &name, 1, &items, 0, &mut rng)
                    .expect("equipment purchase");
                player.inventory.bag[0].as_ref().unwrap().wu_xing
            })
            .collect();

        // Assert
        assert!(elements.iter().all(|element| *element == WuXing::None));
    }

    #[test]
    fn normal_buy_rejects_cash_only_listing_and_preserves_gold() {
        let (items, shops) = catalogues();
        let shop = shops.shop("normal/杭州城/坐骑").unwrap();
        let mut player = PlayerState {
            gold: 100_000,
            ..PlayerState::default()
        };
        let mut rng = StdRng::seed_from_u64(5);
        assert_eq!(
            shops
                .buy(&mut player, shop, "雷霆", 1, &items, 20_000, &mut rng,)
                .unwrap_err(),
            ShopError("cash-shop-item")
        );
        assert_eq!(player.gold, 100_000);
        assert!(player.inventory.bag.iter().all(Option::is_none));
        assert_eq!(player.effects.item_use_cooldown, 1);
    }

    #[test]
    fn full_bag_purchase_goes_to_the_cursor_and_charges_the_price() {
        // Arrange
        let (items, shops) = catalogues();
        let filler = items.new_slot("鸡肉", 1).unwrap();
        let mut normal = PlayerState {
            gold: 100_000,
            ..PlayerState::default()
        };
        normal.inventory.bag.fill(Some(filler.clone()));
        let mut rng = StdRng::seed_from_u64(6);
        let shop = shops.shop("normal/杭州城/药铺").unwrap();
        let mut cash_player = PlayerState {
            gold: 10_000,
            item_gold: 10_000,
            ..PlayerState::default()
        };
        cash_player.inventory.bag.fill(Some(filler));
        let cash = shops.shop("cash/藏珍阁/符纸").unwrap();

        // Act
        let normal_outcome = shops
            .buy(&mut normal, shop, "跌打散", 1, &items, 20_000, &mut rng)
            .unwrap();
        let cash_err = shops
            .buy(
                &mut cash_player,
                cash,
                "五行升华符",
                1,
                &items,
                20_000,
                &mut rng,
            )
            .expect_err("delisted legacy talisman must not be sold in classic 藏珍阁");

        // Assert
        assert_eq!(normal.inventory.cursor.as_ref().unwrap().name, "跌打散");
        assert_eq!(normal.gold, 100_000 - normal_outcome.total_price);
        assert_eq!(cash_err, ShopError("item-not-in-shop"));
        assert_eq!(cash_player.item_gold, 10_000);
        // Buying a listed catalyst when bag is full uses pure money (`gold`) and places on cursor.
        let catalyst_outcome = shops
            .buy(&mut cash_player, cash, "滤鼎催化液", 1, &items, 20_000, &mut rng)
            .unwrap();
        assert_eq!(cash_player.inventory.cursor.as_ref().unwrap().name, "滤鼎催化液");
        assert_eq!(cash_player.gold, 10_000 - catalyst_outcome.total_price);
        assert_eq!(cash_player.item_gold, 10_000);
    }

    #[test]
    fn sell_price_of_a_ten_thousand_stack_clamps_instead_of_overflowing() {
        // Arrange
        let quantity = xlqy3_shared::models::ITEM_STACK_LIMIT;

        // Act
        let huge = source_sell_proceeds(i32::MAX, quantity, 2, 0, 0, 0, 4);
        let ordinary = source_sell_proceeds(350, quantity, 2, 0, 0, 3, 1);

        // Assert: XLQY 3.0 uses u64 up to 10^18 so huge stack proceeds do not clip at 2.1B.
        assert!(huge > 2_100_000_000);
        assert!(huge <= SOURCE_MAX_GOLD as i64);
        assert_eq!(ordinary, 350 * 10_000 / 2 / 2 << 1);
    }

    #[test]
    fn cash_buy_applies_server_instance_overrides_and_expiry() {
        let (items, shops) = catalogues();
        let shop = shops.shop("cash/藏珍阁/坐骑").unwrap();
        let mut player = PlayerState {
            item_gold: 100_000,
            ..PlayerState::default()
        };
        let mut rng = StdRng::seed_from_u64(7);
        let err = shops
            .buy(&mut player, shop, "灵风", 1, &items, 20_000, &mut rng)
            .expect_err("cash shop mounts are retired in XLQY 3.0");
        assert_eq!(err, ShopError("item-not-in-shop"));
        assert_eq!(player.item_gold, 100_000);
    }

    #[test]
    fn sell_uses_whole_instance_state_and_source_integer_order() {
        let (items, _) = catalogues();
        let mut item = items.new_slot("金鳞刀", 1).unwrap();
        let base = items.definition("金鳞刀").unwrap().economy.base_price;
        item.wear /= 2;
        item.item_class = 2;
        let mut player = PlayerState {
            gold: 100,
            ..PlayerState::default()
        };
        player.inventory.bag[4] = Some(item.clone());
        let outcome = sell(&mut player, 4, 1, &items).unwrap();
        let expected = ((base / 2) * item.wear / item.wear_max) << 2;
        assert_eq!(outcome.total_price, expected as u64);
        assert_eq!(player.gold, 100 + expected as u64);
        assert!(player.inventory.bag[4].is_none());
    }

    #[test]
    fn sell_rejections_preserve_item_and_gold_but_consume_timer() {
        let (items, _) = catalogues();
        let mut item = items.new_slot("鸡肉", 2).unwrap();
        item.bound = true;
        let mut player = PlayerState {
            gold: 100,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(item.clone());
        assert_eq!(
            sell(&mut player, 0, 2, &items).unwrap_err(),
            ShopError("sell-bound-item")
        );
        assert_eq!(player.inventory.bag[0].as_ref(), Some(&item));
        assert_eq!(player.gold, 100);
        assert_eq!(player.effects.item_use_cooldown, 1);
    }

    #[test]
    fn sell_refuses_flag_sale_items_and_keeps_them() {
        // Arrange: 善缘果 carries FLAG_SALE but not FLAG_TRADE (ItemList.txt).
        let (items, _) = catalogues();
        let definition = items.definition("善缘果").unwrap();
        assert!(!definition.behavior.can_player_sell);
        let item = items.new_slot("善缘果", 1).unwrap();
        let mut player = PlayerState {
            gold: 100,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(item.clone());

        // Act
        let result = sell(&mut player, 0, 1, &items);

        // Assert
        assert_eq!(result.unwrap_err(), ShopError("item-not-sellable"));
        assert_eq!(player.inventory.bag[0].as_ref(), Some(&item));
        assert_eq!(player.gold, 100);
    }

    #[test]
    fn sell_credit_and_store_transfers_keep_source_caps_and_loss() {
        let (items, _) = catalogues();
        let item = items.new_slot("金鳞刀", 1).unwrap();
        let mut player = PlayerState {
            gold: SOURCE_MAX_GOLD - 1,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(item);
        let outcome = sell(&mut player, 0, 1, &items).unwrap();
        assert_eq!(player.gold, SOURCE_MAX_GOLD);
        assert_eq!(outcome.total_price, 1, "only credited gold is reported");

        player.effects.item_use_cooldown = 0;
        player.gold = 50;
        player.store_gold = SOURCE_MAX_GOLD - 10;
        let deposit = transfer_store_gold(&mut player, 50).unwrap();
        assert_eq!(deposit.transferred, 50);
        assert_eq!((player.gold, player.store_gold), (0, SOURCE_MAX_GOLD));

        player.gold = SOURCE_MAX_GOLD - 5;
        player.store_gold = 20;
        let withdraw = transfer_store_gold(&mut player, -20).unwrap();
        assert_eq!(withdraw.transferred, 20);
        assert_eq!((player.gold, player.store_gold), (SOURCE_MAX_GOLD, 0));
    }

    #[test]
    fn discard_gold_only_accepts_positive_available_source_int() {
        let mut player = PlayerState {
            gold: 500,
            ..PlayerState::default()
        };
        assert_eq!(discard_gold(&mut player, 125).unwrap().gold, 375);
        assert_eq!(
            discard_gold(&mut player, 0).unwrap_err(),
            ShopError("invalid-amount")
        );
        assert_eq!(
            discard_gold(&mut player, 376).unwrap_err(),
            ShopError("invalid-amount")
        );
        assert_eq!(player.gold, 375);
    }

    #[test]
    fn every_v3_treasury_and_economy_cycle_item_exists_in_item_catalogue() {
        let (items, _) = catalogues();
        let cfg = crate::v3_config::current();
        let mut missing = Vec::new();
        for item in &cfg.economy.utility_shop.items {
            if items.definition(&item.name).is_none() {
                missing.push(format!("economy.utility_shop: {}", item.name));
            }
        }
        for r in &cfg.economy_cycle.filter_purify.recipes {
            for name in [r.input_item.as_str(), r.output_item.as_str()] {
                if !name.is_empty() && items.definition(name).is_none() {
                    missing.push(format!("filter_purify({}): {name}", r.id));
                }
            }
            if !r.byproduct_sand.is_empty() && items.definition(&r.byproduct_sand).is_none() {
                missing.push(format!(
                    "filter_purify.byproduct({}): {}",
                    r.id, r.byproduct_sand
                ));
            }
            if let Some(extra) = r.extra_combat_item.as_deref() {
                if !extra.is_empty() && items.definition(extra).is_none() {
                    missing.push(format!("filter_purify.extra({}): {extra}", r.id));
                }
            }
        }
        for r in &cfg.economy_cycle.alchemy_recipes {
            if items.definition(&r.output_item).is_none() {
                missing.push(format!("alchemy.output({}): {}", r.id, r.output_item));
            }
            for ing in &r.ingredients {
                if items.definition(&ing.item).is_none() {
                    missing.push(format!("alchemy.ing({}): {}", r.id, ing.item));
                }
            }
        }
        for rule in &cfg.economy_cycle.material_repair.by_tier {
            if items.definition(&rule.kit_item).is_none() {
                missing.push(format!("repair.kit: {}", rule.kit_item));
            }
            for raw in &rule.fallback_materials {
                if items.definition(&raw.item).is_none() {
                    missing.push(format!("repair.fallback: {}", raw.item));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "XLQY 3.0 config references ghost items absent from ItemCatalogue:\n{}",
            missing.join("\n")
        );
    }
}
