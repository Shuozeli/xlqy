//! 藏珍阁 丹药 sells 经验丹 for 1000 元宝 (owner request 2026-11-29, an
//! intentional divergence; design decision 40 in
//! docs/design/afk-quest-reward-design.md, docs/gameplay-overview.md §3).
//!
//! The original never sold it: `ShopItem.txt` (the server's 元宝 price
//! table) has no `[经验丹]` section, `ItemList.txt` prices it 0, and none of
//! the client's 藏珍阁 pages (`shop.big` `Shop/藏珍阁/*.txt`) lists it. So
//! there is no source price to copy; 1000 is the 丹药 page's tier of
//! 一次飞升丹 and 大元神丹, and above the ~2万 元神 (200 元宝 of 元神丹) a
//! pill's overshoot at a stage cap converts to.
//!
//! Like `listed_extras`, this is a runtime overlay: `data/items/shops.json`
//! stays an exact copy of the original shop files. The row takes the next
//! free cell of the page's 8-column, 37-pixel grid after 补体丹 and delivers
//! the same instance as every other 藏珍阁 good (class/quality 0, unbound,
//! permanent, `m_IbFlag` set by `apply_cash_attributes`). It is added after
//! `register_cash_shop_names`, so 经验丹 stays outside the source
//! `m_ShopItem` list: a starter-pack pill keeps `m_IbFlag` 0 when traded.
//! Using a pill at the stage cap is still refused (`task_ir::exp_pill`).

use std::collections::HashMap;

use anyhow::{ensure, Context, Result};
use xlqy3_shared::models::{ShopCurrency, ShopKind};

use super::{CashItemDefinition, ShopDefinition, ShopEntry};
use crate::items::ItemCatalogue;
use crate::task_ir::exp_pill::EXP_PILL_ITEM;

/// The page that gains the row.
pub(crate) const PAGE: &str = xlqy3_shared::tr!("cash/藏珍阁/丹药");

/// 元宝 per pill.
pub(crate) const UNIT_PRICE: i32 = 1000;

/// The last source cell of the page (补体丹).
const LAST_SOURCE_CELL: (i32, i32) = (44, 151);
/// The next cell of the 8-column, 37-pixel grid.
const CELL: (i32, i32) = (81, 151);

pub(super) fn install(
    shops: &mut [ShopDefinition],
    cash_items: &mut HashMap<String, CashItemDefinition>,
    items: &ItemCatalogue,
) -> Result<()> {
    ensure!(
        !cash_items.contains_key(EXP_PILL_ITEM),
        "ShopItem.txt now prices {EXP_PILL_ITEM}; review the pill-page listing"
    );
    for shop in shops.iter() {
        ensure!(
            shop.entries
                .iter()
                .all(|entry| entry.item_name != EXP_PILL_ITEM),
            "{} already lists {EXP_PILL_ITEM}; review the pill-page listing",
            shop.id
        );
    }
    let definition = items
        .definition(EXP_PILL_ITEM)
        .with_context(|| format!("item catalogue has no {EXP_PILL_ITEM}"))?;
    let page = shops
        .iter_mut()
        .find(|shop| shop.id == PAGE)
        .with_context(|| format!("missing shop {PAGE}"))?;
    ensure!(page.kind == ShopKind::Cash, "{PAGE} is not a cash page");
    let last = page
        .entries
        .iter()
        .map(|entry| (entry.hud_x, entry.hud_y))
        .max_by_key(|(x, y)| (*y, *x))
        .context("empty pill page")?;
    ensure!(
        last == LAST_SOURCE_CELL,
        "{PAGE} ends at {last:?}; review the pill-page listing"
    );

    // No ShopItem.txt row exists; the ItemList.txt definition line is the
    // only source line of the item.
    let source_line = definition.source.server_line;
    cash_items.insert(
        EXP_PILL_ITEM.into(),
        CashItemDefinition {
            item_id: definition.id.clone(),
            item_name: EXP_PILL_ITEM.into(),
            source_line,
            unit_price: UNIT_PRICE,
            configured_quantity: 1,
            item_class: 0,
            quality: 0,
            appearance_flags: 0,
            wu_xing: 0,
            bound: false,
            expiry_days: 0,
            expiry_source: "$".into(),
        },
    );
    page.entries.push(ShopEntry {
        source_section: EXP_PILL_ITEM.into(),
        source_line,
        item_id: definition.id.clone(),
        item_name: EXP_PILL_ITEM.into(),
        hud_x: CELL.0,
        hud_y: CELL.1,
        currency: ShopCurrency::ItemGold,
        unit_price: UNIT_PRICE,
        stock: -1,
        available: true,
        cash_definition_line: 0,
        configured_quantity: 1,
    });
    Ok(())
}
