//! What a phone question shows besides its text: goods, price and money of a
//! purchase or sale, what the box takes, and which keyboard it needs.

use serde_json::{json, Value};

use crate::ui::{self, Modal, ServerAction};
use crate::view_json::with;

/// The goods, unit price and money behind the open purchase or sale question.
/// `qty` is missing while the player still types it.
fn deal(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Option<Value> {
    match model.modal.as_ref()? {
        Modal::ShopQuantityInput { item_name, .. } => purchase(world, item_name, None),
        Modal::VendingQuantityInput {
            slot,
            available,
            expected_unit_price,
            ..
        } => stall_purchase(world, *slot, *expected_unit_price, *available, None),
        Modal::Confirm { on_ok, .. } => match on_ok {
            ServerAction::BuyItem {
                item_name,
                quantity,
                ..
            } => purchase(world, item_name, Some(*quantity)),
            ServerAction::SellItem {
                bag_slot, quantity, ..
            } => sale(world, i64::from(*bag_slot), *quantity),
            ServerAction::BuyVendingItem {
                slot,
                quantity,
                expected_unit_price,
                ..
            } => stall_purchase(
                world,
                *slot,
                *expected_unit_price,
                *quantity,
                Some(*quantity),
            ),
            _ => None,
        },
        _ => None,
    }
}

fn purchase(world: &ui::WorldSnapshot, name: &str, quantity: Option<u16>) -> Option<Value> {
    let shop = world.shop.as_ref()?;
    let entry = shop.items.iter().find(|entry| entry.item_name == name)?;
    let cash = entry.currency == ui::ShopCurrency::ItemGold;
    Some(json!({
        "sale": false,
        "name": name,
        "unit": entry.unit_price,
        "currency": currency_name(entry.currency),
        "money": if cash { world.item_gold } else { world.char.gold },
        "max": ui::entry_buy_quantity_limit(world, entry),
        "qty": quantity,
    }))
}

/// A stall sells what lies in it, so the box offers the whole stack (`stock`).
fn stall_purchase(
    world: &ui::WorldSnapshot,
    slot: u8,
    unit: u64,
    stock: u16,
    quantity: Option<u16>,
) -> Option<Value> {
    let stall = world.vending.as_ref()?;
    let listing = stall.listings.iter().find(|listing| listing.slot == slot)?;
    Some(json!({
        "sale": false,
        "name": listing.item.name,
        "unit": unit,
        "currency": currency_name(ui::ShopCurrency::default()),
        "money": world.char.gold,
        "max": stock,
        "stock": true,
        "qty": quantity,
    }))
}

fn sale(world: &ui::WorldSnapshot, slot: i64, quantity: u16) -> Option<Value> {
    let item = world.bag.iter().find(|item| item.i == slot)?;
    let tooltip = ui::item_instance_tooltip(world, item);
    Some(json!({
        "sale": true,
        "name": item.name,
        "unit": tooltip.as_ref().map_or(0, xlqy_core::item_hint::sell_price),
        "currency": currency_name(ui::ShopCurrency::default()),
        "money": world.char.gold,
        "max": item.qty,
        "qty": quantity,
    }))
}

pub(crate) fn currency_name(currency: ui::ShopCurrency) -> &'static str {
    match currency {
        ui::ShopCurrency::ItemGold => "元宝",
        _ => "钱",
    }
}

/// Byte limits of the boxes that refuse a text only on the server: the server's
/// minimum (guild.rs) and the box's own maximum. A Chinese character is 2.
fn text_limits(verb: &str) -> Option<(usize, usize)> {
    Some(match verb {
        "guild-notice-publish" => (8, 44),
        "guild-rank-assign" | "guild-title-assign" => (4, 8),
        "guild-member-kick" | "guild-leave" => (8, 18),
        "guild-master-transfer" | "guild-dissolve" => (1, 18),
        "friendadd" | "enemyadd" | "blockadd" => (2, 14),
        _ => return None,
    })
}

/// What the open box takes: so many `digits` of a number above 0, or a text of
/// `minBytes` to `maxBytes`.
fn limits(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Value {
    match model.modal.as_ref() {
        Some(Modal::Input { verb, .. }) if verb == "guild-donate" => {
            json!({ "digits": 8, "money": world.char.gold })
        }
        Some(Modal::Input { verb, .. }) => text_limits(verb).map_or(
            Value::Null,
            |(min, max)| json!({ "minBytes": min, "maxBytes": max }),
        ),
        Some(Modal::VendingPriceInput { slot, .. }) => {
            let item = world.sale.iter().find(|item| item.i == i64::from(*slot));
            let about = item.map_or(
                Value::Null,
                |item| json!({ "about": format!("{} ×{}", item.name, item.qty) }),
            );
            with(json!({ "digits": 8 }), about)
        }
        Some(Modal::VendingQuantityInput { .. }) => json!({ "digits": 5 }),
        _ => Value::Null,
    }
}

/// A projected question with its details.
pub(crate) fn with_details(prompt: Value, model: &ui::UiModel, world: &ui::WorldSnapshot) -> Value {
    let verb = match model.modal.as_ref() {
        Some(Modal::Input { verb, .. }) => verb.as_str(),
        _ => "",
    };
    let limits = limits(model, world);
    let secret = matches!(
        verb,
        "itemunlock" | ui::LOCK_FIRST_VERB | ui::LOCK_REPEAT_VERB
    );
    let numeric = matches!(model.modal, Some(Modal::ShopQuantityInput { .. }))
        || matches!(verb, "itemsplit" | "itemusemany")
        || limits.get("digits").is_some();
    let deal = deal(model, world).map_or(Value::Null, |deal| json!({ "deal": deal }));
    [
        limits,
        json!({ "secret": secret, "numeric": numeric }),
        deal,
    ]
    .into_iter()
    .fold(prompt, with)
}

#[cfg(test)]
#[path = "prompt_projection_tests.rs"]
mod tests;
