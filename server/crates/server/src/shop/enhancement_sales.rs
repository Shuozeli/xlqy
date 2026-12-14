//! 强化宝石 is sold by the 符纸道人 of 杭州城 and 江陵府 (user decision
//! 2026-11-18, an intentional divergence; see
//! docs/new-character-starter-pack.md).
//!
//! The original sells no 强化宝石: it comes from 强化礼包 (藏珍阁, 3000 元宝),
//! 新手卡大礼包 and 四次飞升丹. The enhancement charms 强化幸运符 and 强化灵符
//! were on sale in 藏珍阁 until 2026-12-14 (`delisted_power`). 强化宝石 is the one
//! enhancement material with a source shop price (`ItemList.txt` 价格=160,
//! 出售=1), so it is added to the general 符纸 shop, which the source prices
//! by that field like every other normal-shop entry; `normal_buy` charges it.
//! It takes the next free grid cell after 逆回城符.

use anyhow::{ensure, Context, Result};
use xlqy3_shared::models::ShopCurrency;

use super::{ShopDefinition, ShopEntry};
use crate::items::ItemCatalogue;

pub(crate) const ENHANCEMENT_GEM: &str = "强化宝石";
pub(crate) const GEM_SHOPS: [&str; 2] = [xlqy3_shared::tr!("normal/杭州城/符纸"), xlqy3_shared::tr!("normal/江陵府/符纸")];
/// The cell after 逆回城符 (118, 77) on the 8-column, 37-pixel shop grid.
const GEM_CELL: (i32, i32) = (155, 77);

pub(super) fn install(shops: &mut [ShopDefinition], items: &ItemCatalogue) -> Result<()> {
    let definition = items
        .definition(ENHANCEMENT_GEM)
        .context("item catalogue has no 强化宝石")?;
    ensure!(
        definition.economy.general_shop_can_sell && definition.economy.base_price > 0,
        "强化宝石 lost its source shop price"
    );
    for id in GEM_SHOPS {
        let shop = shops
            .iter_mut()
            .find(|shop| shop.id == id)
            .with_context(|| format!("missing shop {id}"))?;
        ensure!(
            shop.entries
                .iter()
                .all(|entry| entry.item_name != ENHANCEMENT_GEM
                    && (entry.hud_x, entry.hud_y) != GEM_CELL),
            "{id} already uses the 强化宝石 cell"
        );
        shop.entries.push(ShopEntry {
            source_section: ENHANCEMENT_GEM.into(),
            source_line: definition.source.server_line,
            item_id: definition.id.clone(),
            item_name: ENHANCEMENT_GEM.into(),
            hud_x: GEM_CELL.0,
            hud_y: GEM_CELL.1,
            currency: ShopCurrency::Gold,
            unit_price: definition.economy.base_price,
            stock: -1,
            available: true,
            cash_definition_line: 0,
            configured_quantity: 1,
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "enhancement_sales_tests.rs"]
mod tests;
