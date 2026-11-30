//! 藏珍阁 no longer sells treasure-chest keys (user decision 2026-11-22, an
//! intentional divergence; see docs/rewards-core.md).
//!
//! The original 钥匙 page (`Shop/藏珍阁/钥匙.txt`) sold 金/木/水/火/土/遗落
//! 宝箱钥匙 for 元宝. Keys now come only from play: 每日签到 milestones,
//! 活跃度宝箱, monster drops and event scripts. Like `delisted_scrolls`, this
//! is a runtime overlay: `data/items/shops.json` stays an exact copy of the
//! original shop files (its schema, counts and source hashes are unchanged,
//! so the parity audit needs no exception). The page is dropped as a whole,
//! and the 藏珍阁 category menu loses its 钥匙 row in `task_ir`. The key
//! definitions stay in `ShopItem.txt`'s master list, which only marks them as
//! cash goods; nothing can be bought without a shelf row.

use anyhow::{ensure, Result};
use xlqy3_shared::models::{ShopCurrency, ShopKind};

use super::ShopDefinition;

/// The delisted 藏珍阁 page.
pub(crate) const KEY_PAGE: &str = xlqy3_shared::tr!("cash/藏珍阁/钥匙");

/// What the original page sold, in source order.
pub(crate) const DELISTED: [&str; 6] = [
    xlqy3_shared::tr!("金宝箱钥匙"),
    xlqy3_shared::tr!("木宝箱钥匙"),
    xlqy3_shared::tr!("水宝箱钥匙"),
    xlqy3_shared::tr!("火宝箱钥匙"),
    xlqy3_shared::tr!("土宝箱钥匙"),
    xlqy3_shared::tr!("遗落宝箱钥匙"),
];

/// Every treasure-chest key name ends with this.
const KEY_SUFFIX: &str = xlqy3_shared::tr!("宝箱钥匙");

pub(super) fn install(shops: &mut Vec<ShopDefinition>) -> Result<()> {
    let index = shops.iter().position(|shop| shop.id == KEY_PAGE);
    ensure!(index.is_some(), "missing shop {KEY_PAGE}");
    let page = shops.remove(index.expect("checked above"));
    let names = page
        .entries
        .iter()
        .map(|entry| entry.item_name.as_str())
        .collect::<Vec<_>>();
    ensure!(
        names == DELISTED,
        "{KEY_PAGE} changed to {names:?}; review the key delisting"
    );
    for shop in shops.iter() {
        let sells_key_for_cash = shop.entries.iter().any(|entry| {
            entry.item_name.ends_with(KEY_SUFFIX)
                && (shop.kind == ShopKind::Cash || entry.currency == ShopCurrency::ItemGold)
        });
        ensure!(
            !sells_key_for_cash,
            "{} also sells a treasure key for yuanbao; review the key delisting",
            shop.id
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{items::ItemCatalogue, shop::ShopCatalogue};
    use std::path::Path;

    fn catalogues() -> (ItemCatalogue, ShopCatalogue) {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = ItemCatalogue::load(&data).expect("items");
        let shops = ShopCatalogue::load(&data, &items).expect("shops");
        (items, shops)
    }

    #[test]
    fn the_key_page_is_gone_from_the_cash_shop() {
        // Arrange
        let (_, shops) = catalogues();

        // Act
        let page = shops.shop(KEY_PAGE);

        // Assert
        assert!(page.is_none());
    }

    #[test]
    fn no_shelf_sells_a_treasure_key_for_yuanbao() {
        // Arrange
        let (_, shops) = catalogues();

        // Act
        let cash_key_rows = shops
            .shops
            .iter()
            .flat_map(|shop| shop.entries.iter().map(move |entry| (shop, entry)))
            .filter(|(shop, entry)| {
                entry.item_name.contains("钥匙")
                    && (shop.kind == ShopKind::Cash || entry.currency == ShopCurrency::ItemGold)
            })
            .count();

        // Assert
        assert_eq!(cash_key_rows, 0);
    }

    #[test]
    fn the_key_definitions_survive_the_delisting() {
        // Arrange
        let (items, shops) = catalogues();

        // Act
        let missing = DELISTED
            .into_iter()
            .filter(|name| items.definition(name).is_none() || shops.cash_item(name).is_none())
            .collect::<Vec<_>>();

        // Assert
        assert!(missing.is_empty(), "missing key definitions: {missing:?}");
    }
}
