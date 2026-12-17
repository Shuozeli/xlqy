//! One `S2cShopList` shelf row. A missing identity or an unknown currency
//! fails the whole list closed (`None`).
use super::{p, s, shop_currency, source_wu_xing};
use xlqy_core::world::{ShopCurrency, ShopEntry};

pub(super) fn shop_entry(item: p::ShopEntry) -> Option<ShopEntry> {
    let currency = shop_currency(item.currency())?;
    let item_id = s(item.item_id());
    let item_name = s(item.item_name());
    (!item_id.is_empty() && !item_name.is_empty()).then_some(ShopEntry {
        item_id,
        item_name,
        unit_price: item.unit_price(),
        currency,
        stock: item.stock(),
        available: item.available(),
        hud_x: item.hud_x(),
        hud_y: item.hud_y(),
        configured_quantity: item.configured_quantity(),
        // 藏珍阁: the delivered item's ShopItem.txt attributes (SHOP-08).
        item_class: i64::from(item.item_class()),
        quality: i64::from(item.quality()),
        wu_xing: source_wu_xing(item.wu_xing()),
        bound: item.bound(),
        appearance_flags: item.appearance_flags(),
        expires_at_day: item.expires_at_day(),
    })
}

/// A refused purchase or sale names no currency: nothing was paid.
pub(super) fn result_currency(result: &p::S2cShopResult) -> Option<ShopCurrency> {
    if !result.ok() && result.currency() == p::ShopCurrency::ShopCurrencyUnspecified {
        return Some(ShopCurrency::Unspecified);
    }
    shop_currency(result.currency())
}

#[cfg(test)]
#[path = "shop_entry_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "shop_result_tests.rs"]
mod result_tests;
