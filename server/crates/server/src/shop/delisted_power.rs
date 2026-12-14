//! 藏珍阁 no longer sells levels, 声望 or finished gear progress (owner
//! decision 2026-12-14; docs/design/afk-quest-reward-design.md decision 41).
//!
//! 声望 buys experience, 精致升级宝石 and 80/100-level 神器, and 试炼仙子
//! turns 1万 元神 into 1 声望, so 声望丹, 元神丹 and the packages holding them
//! go together. The other names raise a character, an item, a mount or a pet
//! directly. 经验丹, on sale by owner request since 2026-11-29, is simply no
//! longer added to the shelf.
//!
//! Like `delisted_scrolls`, this is a runtime overlay: `data/items/shops.json`
//! stays an exact copy of the original shop files, and the names stay in the
//! `ShopItem.txt` list that marks cash goods. Owned items keep their scripts.

use anyhow::{ensure, Result};
use xlqy3_shared::models::{ShopCurrency, ShopKind};

use super::ShopDefinition;

/// Every delisted item. Each was on at least one 藏珍阁 page.
pub(crate) const DELISTED: [&str; 20] = [
    // 声望 and what converts to it.
    "声望丹",
    "元神丹",
    "大元神丹",
    "四飞促销礼包",
    "庆公测礼包",
    "六一大礼包",
    // Ascension.
    "一次飞升丹",
    "二次飞升丹",
    "三次飞升丹",
    "四次飞升丹",
    // Equipment and mounts.
    "强化礼包",
    "强化幸运符",
    "强化灵符",
    "五行炼化符",
    "坐骑炼神符",
    "70级坐骑升级符",
    // Pets.
    "神兽卷轴",
    "炼兽卷轴",
    "雪刃虎卷轴",
    "宠物经验丹",
];

pub(super) fn install(shops: &mut [ShopDefinition]) -> Result<()> {
    for name in DELISTED {
        ensure!(
            shops.iter().any(|shop| shop.kind == ShopKind::Cash
                && shop.entries.iter().any(|entry| entry.item_name == name)),
            "藏珍阁 no longer lists {name}; review the delisting"
        );
    }
    for shop in shops.iter_mut() {
        if shop.kind != ShopKind::Cash {
            ensure!(
                !shop.entries.iter().any(|entry| {
                    entry.currency == ShopCurrency::ItemGold
                        && DELISTED.contains(&entry.item_name.as_str())
                }),
                "{} also sells a delisted item for yuanbao; review the delisting",
                shop.id
            );
            continue;
        }
        remove_and_close_gaps(shop);
    }
    Ok(())
}

/// Drop the delisted rows; the rest move up into the page's own cells, in
/// reading order.
fn remove_and_close_gaps(shop: &mut ShopDefinition) {
    let before = shop.entries.len();
    let mut cells: Vec<(i32, i32)> = shop
        .entries
        .iter()
        .map(|entry| (entry.hud_y, entry.hud_x))
        .collect();
    shop.entries
        .retain(|entry| !DELISTED.contains(&entry.item_name.as_str()));
    if shop.entries.len() == before {
        return;
    }
    cells.sort_unstable();
    shop.entries
        .sort_by_key(|entry| (entry.hud_y, entry.hud_x));
    for (entry, (hud_y, hud_x)) in shop.entries.iter_mut().zip(cells) {
        (entry.hud_x, entry.hud_y) = (hud_x, hud_y);
    }
}

#[cfg(test)]
#[path = "delisted_power_tests.rs"]
mod tests;
