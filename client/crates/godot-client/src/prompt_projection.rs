//! What a phone question shows besides its text: goods, price and money of a
//! purchase or sale, and which keyboard the answer needs.

use serde_json::{json, Value};

use crate::ui::{self, Modal, ServerAction};

/// The goods, unit price and money behind the open purchase or sale question.
/// `qty` is missing while the player still types it.
fn deal(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Option<Value> {
    match model.modal.as_ref()? {
        Modal::ShopQuantityInput { item_name, .. } => purchase(world, item_name, None),
        Modal::Confirm { on_ok, .. } => match on_ok {
            ServerAction::BuyItem {
                item_name,
                quantity,
                ..
            } => purchase(world, item_name, Some(*quantity)),
            ServerAction::SellItem {
                bag_slot, quantity, ..
            } => sale(world, i64::from(*bag_slot), *quantity),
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
        _ => "银两",
    }
}

/// Adds the details to a projected question.
pub(crate) fn add_details(prompt: &mut Value, model: &ui::UiModel, world: &ui::WorldSnapshot) {
    let verb = match model.modal.as_ref() {
        Some(Modal::Input { verb, .. }) => verb.as_str(),
        _ => "",
    };
    prompt["secret"] = matches!(
        verb,
        "itemunlock" | ui::LOCK_FIRST_VERB | ui::LOCK_REPEAT_VERB
    )
    .into();
    prompt["numeric"] = (matches!(model.modal, Some(Modal::ShopQuantityInput { .. }))
        || matches!(verb, "itemsplit" | "itemusemany"))
    .into();
    if let Some(deal) = deal(model, world) {
        prompt["deal"] = deal;
    }
}

#[cfg(test)]
#[path = "prompt_projection_tests.rs"]
mod tests;
