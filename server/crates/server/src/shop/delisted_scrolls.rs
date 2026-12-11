//! 藏珍阁 no longer sells the attribute scrolls, 极品卷轴 or 七宝卷轴 (user
//! decision 24, 2026-11-19; docs/equipment-progression-v2.md).
//!
//! The 19 single-attribute scrolls of the 卷轴 page (`Task/物品/*卷轴.txt`,
//! design §9.4 counts them as 18), plus 极品卷轴 and 七宝卷轴, are taken off
//! that page. Their 30-day effects were retired on 2026-11-21: save version
//! 12 (`db.rs`) converts owned attribute scrolls 1:1 into single-attribute
//! inlay gems (docs/equipment-progression-v2.md §4). Like `enhancement_sales`, this is a
//! runtime overlay: `data/items/shops.json` stays an exact copy of the
//! original shop files and `ShopItem.txt`, so the parity audit needs no
//! exception, and the names stay in the `m_ShopItem` list that marks traded
//! items as cash-shop goods (`m_IbFlag`). The remaining entries keep their
//! source order and move up to fill the page's 8-column, 37-pixel grid.
//! Owned 极品卷轴 and 七宝卷轴 keep their source scripts (七宝卷轴 still enters
//! 花雨洞二层).

use anyhow::{ensure, Context, Result};

use super::ShopDefinition;

/// The 藏珍阁 卷轴 page.
pub(crate) const SCROLL_PAGE: &str = "cash/藏珍阁/卷轴";

/// Every delisted item, in the original page order.
pub(crate) const DELISTED: [&str; 21] = [
    "极品卷轴",
    "七宝卷轴",
    "摄取生命卷轴",
    "摄取体力卷轴",
    "摄取法力卷轴",
    "回复生命卷轴",
    "回复体力卷轴",
    "回复法力卷轴",
    "提高力量卷轴",
    "提高体质卷轴",
    "提高敏捷卷轴",
    "提高精神卷轴",
    "附加法力卷轴",
    "附加体力卷轴",
    "附加生命卷轴",
    "增强电防卷轴",
    "增强火防卷轴",
    "增强冰防卷轴",
    "增强电攻卷轴",
    "增强火攻卷轴",
    "增强冰攻卷轴",
];

/// The source grid of shop pages: first cell, column/row pitch, columns.
const GRID_ORIGIN: (i32, i32) = (7, 40);
const GRID_PITCH: i32 = 37;
const GRID_COLUMNS: i32 = 8;

pub(super) fn install(shops: &mut [ShopDefinition]) -> Result<()> {
    let page = shops
        .iter_mut()
        .find(|shop| shop.id == SCROLL_PAGE)
        .with_context(|| format!("missing shop {SCROLL_PAGE}"))?;
    for name in DELISTED {
        ensure!(
            page.entries.iter().any(|entry| entry.item_name == name),
            "{SCROLL_PAGE} no longer lists {name}; review the delisting"
        );
    }
    for other in shops.iter().filter(|shop| shop.id != SCROLL_PAGE) {
        ensure!(
            other
                .entries
                .iter()
                .all(|entry| !DELISTED.contains(&entry.item_name.as_str())),
            "{} also sells a delisted scroll; review the delisting",
            other.id
        );
    }
    let page = shops
        .iter_mut()
        .find(|shop| shop.id == SCROLL_PAGE)
        .expect("checked above");
    page.entries
        .retain(|entry| !DELISTED.contains(&entry.item_name.as_str()));
    for (index, entry) in page.entries.iter_mut().enumerate() {
        let index = i32::try_from(index).context("shop page index")?;
        entry.hud_x = GRID_ORIGIN.0 + (index % GRID_COLUMNS) * GRID_PITCH;
        entry.hud_y = GRID_ORIGIN.1 + (index / GRID_COLUMNS) * GRID_PITCH;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{items::ItemCatalogue, shop::ShopCatalogue};
    use std::path::Path;
    use xlqy3_shared::models::PlayerState;

    fn catalogues() -> (ItemCatalogue, ShopCatalogue) {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = ItemCatalogue::load(&data).expect("items");
        let shops = ShopCatalogue::load(&data, &items).expect("shops");
        (items, shops)
    }

    #[test]
    fn the_scroll_page_keeps_only_the_undelisted_scrolls_on_a_packed_grid() {
        // Arrange
        let (_, shops) = catalogues();

        // Act
        let page = shops.shop(SCROLL_PAGE).expect("卷轴 page");

        // Assert
        let names = page
            .entries
            .iter()
            .map(|entry| entry.item_name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                "四世开源卷轴",
                "启世轮回卷轴",
                "宠物忠诚卷轴",
                "试炼卷轴",
                "土地卷轴",
                "技能洗点卷轴",
                "神兽卷轴",
                "炼兽卷轴",
                "驯兽卷轴",
                "雪刃虎卷轴",
            ]
        );
        let cells = page
            .entries
            .iter()
            .map(|entry| (entry.hud_x, entry.hud_y))
            .collect::<Vec<_>>();
        assert_eq!(cells[0], (7, 40));
        assert_eq!(cells[7], (266, 40));
        assert_eq!(cells[8], (7, 77));
    }

    #[test]
    fn a_delisted_scroll_cannot_be_bought() {
        // Arrange
        let (items, shops) = catalogues();
        let page = shops.shop(SCROLL_PAGE).unwrap();
        let mut player = PlayerState {
            wallet: xlqy3_shared::models::PlayerWallet {
                item_gold: 1_000_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        let bought = shops.buy(
            &mut player,
            page,
            "增强电攻卷轴",
            1,
            &items,
            20_000,
            &mut rand::thread_rng(),
        );

        // Assert
        assert!(bought.is_err());
        assert_eq!(player.wallet.item_gold, 1_000_000);
    }

    #[test]
    fn delisted_scrolls_stay_cash_shop_goods_for_trade_marking() {
        // Arrange
        let (items, _) = catalogues();

        // Act
        let marked = DELISTED.map(|name| items.is_source_cash_shop_item(name));

        // Assert
        assert!(marked.iter().all(|marked| *marked));
    }
}
