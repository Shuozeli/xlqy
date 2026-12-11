//! 藏珍阁 其他 also sells the single-reset books and 转职丹 (gameplay survey
//! 2026-11-22, docs/gameplay-overview.md §9).
//!
//! `ShopItem.txt` prices 泠瑶归源经 (潜能 single reset), the three sect
//! single-branch skill resets 尚儒徙心经 / 三藏洗髓经 / 真武返世经 and 转职丹,
//! and the 洗点 NPC scripts (`Task/洗点/潜能/*.txt`, `Task/洗点/技能/*.txt`)
//! and `Task/物品/转职丹.txt` ask for them, but no original shelf lists them,
//! so players could never get one. Like `delisted_keys`, this is a runtime
//! overlay: the `data/items/shops` declaration stays an exact copy of the original shop
//! files. The rows sell at the `ShopItem.txt` price and take the next free
//! cells of the page's 8-column, 37-pixel grid after 强化礼包.

use anyhow::{ensure, Context, Result};
use xlqy3_shared::models::ShopCurrency;

use super::{CashItemDefinition, ShopDefinition, ShopEntry};

/// The page that gains the rows.
pub(crate) const PAGE: &str = xlqy3_shared::tr!("cash/藏珍阁/其他");

/// The added items, in shelf order.
pub(crate) const LISTED: [&str; 5] = [
    xlqy3_shared::tr!("泠瑶归源经"),
    xlqy3_shared::tr!("尚儒徙心经"),
    xlqy3_shared::tr!("三藏洗髓经"),
    xlqy3_shared::tr!("真武返世经"),
    xlqy3_shared::tr!("转职丹"),
];

/// The last source cell of the page (强化礼包).
const LAST_SOURCE_CELL: (i32, i32) = (118, 77);
const GRID_ORIGIN_X: i32 = 7;
const GRID_PITCH: i32 = 37;
const GRID_COLUMNS: i32 = 8;

fn next_cell((x, y): (i32, i32)) -> (i32, i32) {
    let column = (x - GRID_ORIGIN_X) / GRID_PITCH;
    if column + 1 >= GRID_COLUMNS {
        (GRID_ORIGIN_X, y + GRID_PITCH)
    } else {
        (x + GRID_PITCH, y)
    }
}

pub(super) fn install(
    shops: &mut [ShopDefinition],
    cash_items: &std::collections::HashMap<String, CashItemDefinition>,
) -> Result<()> {
    for shop in shops.iter() {
        ensure!(
            shop.entries
                .iter()
                .all(|entry| !LISTED.contains(&entry.item_name.as_str())),
            "{} already sells {:?}; review the other-page listing",
            shop.id,
            LISTED
        );
    }
    let page = shops
        .iter_mut()
        .find(|shop| shop.id == PAGE)
        .with_context(|| format!("missing shop {PAGE}"))?;
    let last = page
        .entries
        .iter()
        .map(|entry| (entry.hud_x, entry.hud_y))
        .max_by_key(|(x, y)| (*y, *x))
        .context("empty other page")?;
    ensure!(
        last == LAST_SOURCE_CELL,
        "{PAGE} ends at {last:?}; review the other-page listing"
    );
    let mut cell = last;
    for name in LISTED {
        let cash = cash_items
            .get(name)
            .with_context(|| format!("ShopItem.txt has no price for {name}"))?;
        cell = next_cell(cell);
        page.entries.push(ShopEntry {
            source_section: name.into(),
            source_line: cash.source_line,
            item_id: cash.item_id.clone(),
            item_name: name.into(),
            hud_x: cell.0,
            hud_y: cell.1,
            currency: ShopCurrency::ItemGold,
            unit_price: cash.unit_price,
            stock: -1,
            available: true,
            cash_definition_line: cash.source_line,
            configured_quantity: cash.configured_quantity,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{items::ItemCatalogue, shop::ShopCatalogue};
    use std::path::Path;

    fn shops() -> ShopCatalogue {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = ItemCatalogue::load(&data).expect("items");
        ShopCatalogue::load(&data, &items).expect("shops")
    }

    #[test]
    fn the_other_page_sells_the_reset_books_and_the_class_pill() {
        // Arrange
        let shops = shops();

        // Act
        let page = shops.shop(PAGE).expect("其他 page");

        // Assert
        let rows: Vec<_> = page
            .entries
            .iter()
            .filter(|entry| LISTED.contains(&entry.item_name.as_str()))
            .map(|entry| {
                (
                    entry.item_name.as_str(),
                    entry.unit_price,
                    (entry.hud_x, entry.hud_y),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("泠瑶归源经", 1000, (155, 77)),
                ("尚儒徙心经", 1000, (192, 77)),
                ("三藏洗髓经", 1000, (229, 77)),
                ("真武返世经", 1000, (266, 77)),
                ("转职丹", 10000, (7, 114)),
            ]
        );
        assert!(page
            .entries
            .iter()
            .filter(|entry| LISTED.contains(&entry.item_name.as_str()))
            .all(|entry| entry.currency == ShopCurrency::ItemGold));
    }

    #[test]
    fn grid_cells_wrap_after_the_eighth_column() {
        // Arrange
        let last_column = (7 + 7 * 37, 40);

        // Act
        let next = next_cell(last_column);

        // Assert
        assert_eq!(next, (7, 77));
    }
}
