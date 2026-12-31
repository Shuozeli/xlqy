//! Street stalls.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    bag::project_item,
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    Input,
};
use crate::{details_projection::hash_items, social_commands, ui};

/// Street stalls.
pub(super) fn update_vending(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let model = input.model;
    let vending_fp = hash_of(|h| {
        model.is_open(ui::WindowId::VendingSeller).hash(h);
        model.is_open(ui::WindowId::VendingBuyer).hash(h);
        world.on_sale.hash(h);
        world.sale_ad.hash(h);
        hash_items(h, &world.sale);
        if let Some(v) = world.vending.as_ref() {
            (&v.seller_id, &v.seller_name).hash(h);
            v.advertisement.hash(h);
            v.listings.len().hash(h);
            for listing in &v.listings {
                (listing.slot, listing.unit_price).hash(h);
                hash_items(h, std::slice::from_ref(&listing.item));
            }
            v.last_result.as_ref().map(|r| &r.reason).hash(h);
        }
        if let Some(w) = world.vending_words.as_ref() {
            w.seller_id.hash(h);
            for row in &w.words {
                (&row.author, &row.word).hash(h);
            }
            w.words.len().hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.vending_fp,
        vending_fp,
        "vending",
        || project_vending(model, world),
    );
}

fn project_vending(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Value {
    let mut sale_items: Vec<&ui::ItemInstance> = world
        .sale
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .collect();
    sale_items.sort_by_key(|it| it.i);

    let buyer = world.vending.as_ref().map(|v| {
        json!({
            "sellerId": v.seller_id,
            "sellerName": v.seller_name,
            "ad": v.advertisement,
            "listings": v.listings.iter().map(|l| json!({
                "slot": l.slot,
                "price": l.unit_price,
                "item": project_item(world, &l.item),
            })).collect::<Vec<_>>(),
            "notice": social_commands::stall_notice(v),
        })
    });

    let words = world.vending_words.as_ref().map(|w| {
        json!({
            "sellerId": w.seller_id,
            "sellerName": w.seller_name,
            "mine": w.seller_name == world.char.name,
            "rows": w.words.iter().enumerate().map(|(idx, row)| json!({
                "idx": idx,
                "author": row.author,
                "word": row.word,
            })).collect::<Vec<_>>(),
        })
    });

    json!({
        "sellerOpen": model.is_open(ui::WindowId::VendingSeller),
        "buyerOpen": model.is_open(ui::WindowId::VendingBuyer) && buyer.is_some(),
        "onSale": world.on_sale,
        "saleAd": world.sale_ad,
        "selfSellerId": format!("entity/player/{}", world.char.name),
        "saleItems": sale_items.into_iter().map(|it| project_item(world, it)).collect::<Vec<_>>(),
        "buyer": buyer,
        "words": words,
    })
}
