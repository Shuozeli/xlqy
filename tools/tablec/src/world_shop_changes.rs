//! Compiler for `items/shop_changes.json`.

use crate::common::{str_vec, InputLoader};
use crate::enums::parse_shop_currency;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShopChangesJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    never_sell: Vec<NeverSellJson>,
    removed_pages: Vec<RemovedPageJson>,
    removed: Vec<RemovedJson>,
    replaced: Vec<ReplacedJson>,
    added: Vec<AddedJson>,
    prices: Vec<PriceJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NeverSellJson {
    items: Vec<String>,
    reason: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RemovedPageJson {
    page: String,
    reason: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RemovedJson {
    shop: String,
    items: Vec<String>,
    reason: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplacedJson {
    item: String,
    with: String,
    reason: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AddedJson {
    shop: String,
    item: String,
    price: i32,
    currency: String,
    reason: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PriceJson {
    item: String,
    currency: String,
    original: i32,
    price: i32,
    reason: String,
}

pub fn compile_shop_changes<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::ShopChangesTable<'a>>> {
    let src: ShopChangesJson = loader.read_json("items/shop_changes.json")?;
    ensure!(
        src.format == "xlqy-shop-changes" && src.schema_version == 1,
        "unsupported shop_changes format/version"
    );

    let ns: Vec<_> = src
        .never_sell
        .iter()
        .map(|g| {
            let items = Some(str_vec(b, &g.items));
            let reason = Some(b.create_string(&g.reason));
            fb::ShopNeverSellTable::create(b, &fb::ShopNeverSellTableArgs { items, reason })
        })
        .collect();
    let rp: Vec<_> = src
        .removed_pages
        .iter()
        .map(|p| {
            let page = Some(b.create_string(&p.page));
            let reason = Some(b.create_string(&p.reason));
            fb::ShopRemovedPageTable::create(b, &fb::ShopRemovedPageTableArgs { page, reason })
        })
        .collect();
    let rm: Vec<_> = src
        .removed
        .iter()
        .map(|g| {
            let shop = Some(b.create_string(&g.shop));
            let items = Some(str_vec(b, &g.items));
            let reason = Some(b.create_string(&g.reason));
            fb::ShopRemovedGoodsTable::create(
                b,
                &fb::ShopRemovedGoodsTableArgs {
                    shop,
                    items,
                    reason,
                },
            )
        })
        .collect();
    let rep: Vec<_> = src
        .replaced
        .iter()
        .map(|g| {
            let item = Some(b.create_string(&g.item));
            let replacement = Some(b.create_string(&g.with));
            let reason = Some(b.create_string(&g.reason));
            fb::ShopReplacedGoodsTable::create(
                b,
                &fb::ShopReplacedGoodsTableArgs {
                    item,
                    replacement,
                    reason,
                },
            )
        })
        .collect();
    let mut add = Vec::with_capacity(src.added.len());
    for g in &src.added {
        let shop = Some(b.create_string(&g.shop));
        let item = Some(b.create_string(&g.item));
        let reason = Some(b.create_string(&g.reason));
        add.push(fb::ShopAddedGoodsTable::create(
            b,
            &fb::ShopAddedGoodsTableArgs {
                shop,
                item,
                price: g.price,
                currency: parse_shop_currency(&g.currency)?,
                reason,
            },
        ));
    }
    let mut pr = Vec::with_capacity(src.prices.len());
    for g in &src.prices {
        let item = Some(b.create_string(&g.item));
        let reason = Some(b.create_string(&g.reason));
        pr.push(fb::ShopPriceChangeTable::create(
            b,
            &fb::ShopPriceChangeTableArgs {
                item,
                currency: parse_shop_currency(&g.currency)?,
                original: g.original,
                price: g.price,
                reason,
            },
        ));
    }

    let format = Some(b.create_string(&src.format));
    let never_sell = Some(b.create_vector(&ns));
    let removed_pages = Some(b.create_vector(&rp));
    let removed = Some(b.create_vector(&rm));
    let replaced = Some(b.create_vector(&rep));
    let added = Some(b.create_vector(&add));
    let prices = Some(b.create_vector(&pr));
    Ok(fb::ShopChangesTable::create(
        b,
        &fb::ShopChangesTableArgs {
            format,
            schema_version: src.schema_version,
            never_sell,
            removed_pages,
            removed,
            replaced,
            added,
            prices,
        },
    ))
}

