//! What the remake changes in the original shops: one declaration,
//! `data/items/shop_changes.json` (docs/shop-changes.md).
//!
//! `data/items/shops.json` stays an exact copy of the original shop files.
//! Goods added, removed, replaced or repriced, and the goods that may never
//! be sold are declared in this file and nowhere else in code. It is read once at startup and validated
//! fail-closed against the original shops and the item catalogue: an unknown
//! field, an unknown item, or a change that no longer fits the original shops
//! stops the server. Clients get the resulting shelves over FlatBuffers.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use xlqy3_shared::models::{ShopCurrency, ShopKind};

use super::{CashItemDefinition, ShopDefinition, ShopEntry};
use crate::items::ItemCatalogue;

#[cfg(test)]
pub(crate) const PATH: &str = "items/shop_changes.json";
const FORMAT: &str = "xlqy-shop-changes";
const SCHEMA_VERSION: u32 = 1;
/// `<prefix>/*` in `removed.shop` means every page of that cash shop.
const EVERY_PAGE: &str = "/*";

/// The original grid of a shop page: first cell, pitch and columns
/// (`Shop/*.txt`). The client window has room for eight rows.
const GRID_ORIGIN: (i32, i32) = (7, 40);
const GRID_PITCH: i32 = 37;
const GRID_COLUMNS: i32 = 8;
const GRID_ROWS: i32 = 8;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ShopChanges {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)] // provenance for reviewers
    pub(crate) provenance: String,
    pub(crate) never_sell: Vec<NeverSell>,
    pub(crate) removed_pages: Vec<RemovedPage>,
    pub(crate) removed: Vec<Removed>,
    pub(crate) replaced: Vec<Replaced>,
    pub(crate) added: Vec<Added>,
    pub(crate) prices: Vec<Price>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NeverSell {
    pub(crate) items: Vec<String>,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RemovedPage {
    pub(crate) page: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Removed {
    pub(crate) shop: String,
    pub(crate) items: Vec<String>,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Replaced {
    pub(crate) item: String,
    pub(crate) with: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Added {
    pub(crate) shop: String,
    pub(crate) item: String,
    pub(crate) price: i32,
    pub(crate) currency: Currency,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Price {
    pub(crate) item: String,
    pub(crate) currency: Currency,
    /// The price before the change, so a changed original is noticed.
    pub(crate) original: i32,
    pub(crate) price: i32,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum Currency {
    #[serde(rename = "仙币")]
    Gold,
    #[serde(rename = "元宝")]
    ItemGold,
}

impl Currency {
    fn of(kind: ShopKind) -> Self {
        match kind {
            ShopKind::Cash => Self::ItemGold,
            _ => Self::Gold,
        }
    }

    fn wire(self) -> ShopCurrency {
        match self {
            Self::Gold => ShopCurrency::Gold,
            Self::ItemGold => ShopCurrency::ItemGold,
        }
    }
}

impl ShopChanges {
    pub(super) fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read shop changes {}", path.display()))?;
        let changes = crate::world_tables_fbs::items_shops::decode_shop_changes(&raw)
            .with_context(|| format!("decode shop changes {}", path.display()))?;
        Self::validate(changes).with_context(|| format!("validate shop changes {}", path.display()))
    }

    fn validate(changes: Self) -> Result<Self> {
        ensure!(
            changes.format == FORMAT && changes.schema_version == SCHEMA_VERSION,
            "unsupported shop changes {} v{}",
            changes.format,
            changes.schema_version
        );
        let reasons = (changes.never_sell.iter().map(|group| &group.reason))
            .chain(changes.removed_pages.iter().map(|page| &page.reason))
            .chain(changes.removed.iter().map(|group| &group.reason))
            .chain(changes.replaced.iter().map(|swap| &swap.reason))
            .chain(changes.added.iter().map(|good| &good.reason))
            .chain(changes.prices.iter().map(|price| &price.reason));
        for reason in reasons {
            ensure!(
                !reason.trim().is_empty(),
                "every shop change needs a reason"
            );
        }
        Ok(changes)
    }

    #[cfg(test)]
    pub(super) fn removed_pages(&self) -> impl Iterator<Item = &str> {
        self.removed_pages
            .iter()
            .map(|removed| removed.page.as_str())
    }

    /// 藏珍阁 goods that another item replaces: same place, price and
    /// attributes. Applied to the `ShopItem.txt` list too, so it comes before
    /// the list marks which items are cash goods.
    pub(super) fn replace_goods(
        &self,
        shops: &mut [ShopDefinition],
        cash_items: &mut HashMap<String, CashItemDefinition>,
        items: &ItemCatalogue,
    ) -> Result<()> {
        for swap in &self.replaced {
            let definition = known_item(items, &swap.with)?;
            ensure!(
                !cash_items.contains_key(&swap.with),
                "replacement {} is already a cash good",
                swap.with
            );
            let mut cash = cash_items
                .remove(&swap.item)
                .with_context(|| format!("replaced item {} is not a cash good", swap.item))?;
            cash.item_id = definition.id.clone();
            cash.item_name = swap.with.clone();
            cash_items.insert(swap.with.clone(), cash);
            let mut rows = 0;
            for shop in shops.iter_mut().filter(|shop| shop.kind == ShopKind::Cash) {
                for entry in &mut shop.entries {
                    if entry.item_name == swap.item {
                        entry.item_id = definition.id.clone();
                        entry.item_name = swap.with.clone();
                        rows += 1;
                    }
                }
            }
            ensure!(
                rows > 0,
                "no cash page sells the replaced item {}",
                swap.item
            );
        }
        Ok(())
    }

    /// Apply every other change to the (already validated) original shops,
    /// then check the result against the never-sell list.
    pub(super) fn apply(
        &self,
        shops: &mut Vec<ShopDefinition>,
        cash_items: &mut HashMap<String, CashItemDefinition>,
        items: &ItemCatalogue,
    ) -> Result<()> {
        let gapless: HashSet<String> = shops
            .iter()
            .filter(|shop| is_gapless(shop))
            .map(|shop| shop.id.clone())
            .collect();
        let mut touched = HashSet::new();
        self.remove_pages(shops)?;
        self.remove_goods(shops, items, &mut touched)?;
        self.change_prices(shops, cash_items, items)?;
        self.add_goods(shops, cash_items, items, &mut touched)?;
        for shop in shops.iter_mut().filter(|shop| touched.contains(&shop.id)) {
            if gapless.contains(&shop.id) {
                close_gaps(shop);
            }
            ensure!(
                !shop.entries.is_empty(),
                "{} has nothing left to sell; a cash page goes into removed_pages",
                shop.id
            );
        }
        self.check_never_sold(shops, items)
    }

    fn remove_pages(&self, shops: &mut Vec<ShopDefinition>) -> Result<()> {
        for removed in &self.removed_pages {
            let index = shops
                .iter()
                .position(|shop| shop.id == removed.page)
                .with_context(|| format!("removed page {} does not exist", removed.page))?;
            ensure!(
                shops[index].kind == ShopKind::Cash && shops[index].global_access,
                "{} is not a page of the cash shop menu; remove its goods instead",
                removed.page
            );
            shops.remove(index);
        }
        Ok(())
    }

    fn remove_goods(
        &self,
        shops: &mut [ShopDefinition],
        items: &ItemCatalogue,
        touched: &mut HashSet<String>,
    ) -> Result<()> {
        for removed in &self.removed {
            let covers = |shop: &ShopDefinition| match removed.shop.strip_suffix(EVERY_PAGE) {
                Some(prefix) => {
                    shop.kind == ShopKind::Cash
                        && shop
                            .id
                            .strip_prefix(prefix)
                            .is_some_and(|rest| rest.starts_with('/'))
                }
                None => shop.id == removed.shop,
            };
            ensure!(
                shops.iter().any(covers),
                "removed goods name the unknown shop {}",
                removed.shop
            );
            for name in &removed.items {
                known_item(items, name)?;
                let mut kind = None;
                for shop in shops.iter_mut().filter(|shop| covers(shop)) {
                    let before = shop.entries.len();
                    shop.entries.retain(|entry| entry.item_name != *name);
                    if shop.entries.len() != before {
                        touched.insert(shop.id.clone());
                        kind = Some(shop.kind);
                    }
                }
                let kind = kind.with_context(|| {
                    format!(
                        "{} does not sell {name}, so it cannot be removed",
                        removed.shop
                    )
                })?;
                if kind == ShopKind::Cash {
                    if let Some(shop) = shops.iter().find(|shop| {
                        shop.kind == ShopKind::Cash
                            && shop.entries.iter().any(|entry| entry.item_name == *name)
                    }) {
                        bail!(
                            "{name} is removed from {}, but {} still sells it",
                            removed.shop,
                            shop.id
                        );
                    }
                }
            }
        }
        Ok(())
    }

    fn change_prices(
        &self,
        shops: &mut [ShopDefinition],
        cash_items: &mut HashMap<String, CashItemDefinition>,
        items: &ItemCatalogue,
    ) -> Result<()> {
        let mut seen = HashSet::new();
        for change in &self.prices {
            known_item(items, &change.item)?;
            ensure!(
                seen.insert((change.item.as_str(), change.currency.wire() as u8)),
                "{} has two price changes",
                change.item
            );
            check_price(items, &change.item, change.currency, change.price)?;
            let mut rows = 0;
            for shop in shops.iter_mut() {
                if Currency::of(shop.kind) != change.currency {
                    continue;
                }
                for entry in shop
                    .entries
                    .iter_mut()
                    .filter(|entry| entry.available && entry.item_name == change.item)
                {
                    ensure!(
                        entry.unit_price == change.original,
                        "{} costs {} in {}, not the declared original price {}",
                        change.item,
                        entry.unit_price,
                        shop.id,
                        change.original
                    );
                    entry.unit_price = change.price;
                    rows += 1;
                }
            }
            ensure!(
                rows > 0,
                "{} is on no shelf of its currency; an added good states its own price",
                change.item
            );
            if change.currency == Currency::ItemGold {
                if let Some(cash) = cash_items.get_mut(&change.item) {
                    cash.unit_price = change.price;
                }
            }
        }
        Ok(())
    }

    fn add_goods(
        &self,
        shops: &mut [ShopDefinition],
        cash_items: &mut HashMap<String, CashItemDefinition>,
        items: &ItemCatalogue,
        touched: &mut HashSet<String>,
    ) -> Result<()> {
        for good in &self.added {
            let definition = known_item(items, &good.item)?;
            let index = shops
                .iter()
                .position(|shop| shop.id == good.shop)
                .with_context(|| {
                    format!("{} is added to the unknown shop {}", good.item, good.shop)
                })?;
            ensure!(
                Currency::of(shops[index].kind) == good.currency,
                "{} does not sell for the currency declared for {}",
                good.shop,
                good.item
            );
            check_price(items, &good.item, good.currency, good.price)?;
            for shop in shops
                .iter()
                .filter(|shop| Currency::of(shop.kind) == good.currency)
            {
                for entry in shop
                    .entries
                    .iter()
                    .filter(|entry| entry.item_name == good.item)
                {
                    ensure!(
                        shop.id != good.shop,
                        "{} already sells {}",
                        shop.id,
                        good.item
                    );
                    ensure!(
                        !entry.available || entry.unit_price == good.price,
                        "{} would cost {} in {} and {} in {}",
                        good.item,
                        good.price,
                        good.shop,
                        entry.unit_price,
                        shop.id
                    );
                }
            }
            // ShopItem.txt goods are sold for 元宝 only (RecvBuyItem).
            let sold_for_gold = shops.iter().any(|shop| {
                shop.kind == ShopKind::Normal
                    && shop
                        .entries
                        .iter()
                        .any(|entry| entry.available && entry.item_name == good.item)
            });
            match good.currency {
                Currency::Gold => ensure!(
                    !cash_items.contains_key(&good.item),
                    "{} is a cash good and cannot be sold for gold",
                    good.item
                ),
                Currency::ItemGold => ensure!(
                    !sold_for_gold,
                    "{} is sold for gold and cannot be a cash good",
                    good.item
                ),
            }
            let shop = &mut shops[index];
            let mut row = ShopEntry {
                source_section: good.item.clone(),
                source_line: definition.source.server_line,
                item_id: definition.id.clone(),
                item_name: good.item.clone(),
                hud_x: 0,
                hud_y: 0,
                currency: good.currency.wire(),
                unit_price: good.price,
                stock: -1,
                available: true,
                cash_definition_line: 0,
                configured_quantity: 1,
            };
            if good.currency == Currency::ItemGold {
                // An item of ShopItem.txt keeps its class, quality and expiry.
                let cash = cash_items
                    .entry(good.item.clone())
                    .or_insert_with(|| CashItemDefinition::plain(definition, good.price));
                cash.unit_price = good.price;
                row.source_line = cash.source_line;
                row.cash_definition_line = cash.source_line;
                row.configured_quantity = cash.configured_quantity;
            }
            (row.hud_x, row.hud_y) = cell_after_last(shop);
            ensure!(
                row.hud_y < GRID_ORIGIN.1 + GRID_ROWS * GRID_PITCH,
                "{} has no room for {}",
                shop.id,
                good.item
            );
            shop.entries.push(row);
            touched.insert(good.shop.clone());
        }
        Ok(())
    }

    fn check_never_sold(&self, shops: &[ShopDefinition], items: &ItemCatalogue) -> Result<()> {
        let mut seen = HashSet::new();
        for name in self.never_sell.iter().flat_map(|group| &group.items) {
            known_item(items, name)?;
            ensure!(seen.insert(name), "never_sell names {name} twice");
            if let Some(shop) = shops
                .iter()
                .find(|shop| shop.entries.iter().any(|entry| entry.item_name == *name))
            {
                bail!(
                    "{name} is on the never_sell list of shop_changes, but shop {} sells it",
                    shop.id
                );
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn never_sold(&self) -> Vec<&str> {
        self.never_sell
            .iter()
            .flat_map(|group| group.items.iter().map(String::as_str))
            .collect()
    }

    #[cfg(test)]
    pub(super) fn removed_goods(&self) -> Vec<(&str, &str)> {
        self.removed
            .iter()
            .flat_map(|group| group.items.iter().map(|item| (group.shop.as_str(), item.as_str())))
            .collect()
    }
}

fn known_item<'a>(
    items: &'a ItemCatalogue,
    name: &str,
) -> Result<&'a crate::items::ItemDefinition> {
    items
        .definition(name)
        .with_context(|| format!("unknown item {name}"))
}

/// A shop pays half the item's base price for 仙币 goods, so a lower price
/// would let players buy and sell back for a profit.
fn check_price(items: &ItemCatalogue, item: &str, currency: Currency, price: i32) -> Result<()> {
    ensure!(price > 0, "{item} needs a price above 0");
    if currency == Currency::Gold {
        let base = known_item(items, item)?.economy.base_price;
        ensure!(
            i64::from(price) * 2 >= i64::from(base),
            "{item} for {price} is cheaper than the {} a shop pays for it",
            base / 2
        );
    }
    Ok(())
}

fn cell(index: i32) -> (i32, i32) {
    (
        GRID_ORIGIN.0 + (index % GRID_COLUMNS) * GRID_PITCH,
        GRID_ORIGIN.1 + (index / GRID_COLUMNS) * GRID_PITCH,
    )
}

fn is_gapless(shop: &ShopDefinition) -> bool {
    (0..)
        .zip(&shop.entries)
        .all(|(index, entry)| (entry.hud_x, entry.hud_y) == cell(index))
}

fn cell_after_last(shop: &ShopDefinition) -> (i32, i32) {
    let Some((y, x)) = shop
        .entries
        .iter()
        .map(|entry| (entry.hud_y, entry.hud_x))
        .max()
    else {
        return GRID_ORIGIN;
    };
    let column = (x - GRID_ORIGIN.0) / GRID_PITCH;
    if column + 1 >= GRID_COLUMNS {
        (GRID_ORIGIN.0, y + GRID_PITCH)
    } else {
        (x + GRID_PITCH, y)
    }
}

/// Goods of a page that had no gaps move up to fill the removed cells.
/// A page with gaps of its own (杂货 groups its rows) keeps every cell.
fn close_gaps(shop: &mut ShopDefinition) {
    for (index, entry) in (0..).zip(&mut shop.entries) {
        (entry.hud_x, entry.hud_y) = cell(index);
    }
}

#[cfg(test)]
impl ShopChanges {
    pub(super) fn parse(raw: &[u8]) -> Result<Self> {
        let changes: Self = serde_json::from_slice(raw)?;
        Self::validate(changes)
    }
}
