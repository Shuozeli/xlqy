//! Compilers for shops, shop changes, extension items, and potion scaling.

use crate::common::{build_file_hash, InputLoader, SourceFileHashJson};
use crate::enums::{parse_shop_currency, parse_shop_kind};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct ShopContractJson {
    cash_shop_authority: SourceFileHashJson,
    client_cash_master: SourceFileHashJson,
    duplicate_policy: String,
    stock_policy: String,
}

#[derive(Debug, Deserialize)]
struct ShopCountsJson {
    normal_shops: u32,
    cash_shops: u32,
    entries: u32,
    cash_master_items: u32,
}

#[derive(Debug, Deserialize)]
struct ShopBindingJson {
    map: String,
    npc_name: String,
    source: String,
    source_sha256: String,
    source_lines: Vec<u32>,
}

const fn default_qty() -> u16 {
    1
}

#[derive(Debug, Deserialize)]
struct ShopEntryJson {
    source_section: String,
    source_line: u32,
    item_id: String,
    item_name: String,
    hud_x: i32,
    hud_y: i32,
    currency: String,
    unit_price: i32,
    stock: i32,
    available: bool,
    #[serde(default)]
    cash_definition_line: u32,
    #[serde(default = "default_qty")]
    configured_quantity: u16,
}

#[derive(Debug, Deserialize)]
struct ShopDefJson {
    id: String,
    kind: String,
    name: String,
    area: String,
    global_access: bool,
    #[serde(default)]
    bindings: Vec<ShopBindingJson>,
    entries: Vec<ShopEntryJson>,
}

#[derive(Debug, Deserialize)]
struct CashItemJson {
    item_id: String,
    item_name: String,
    source_line: u32,
    unit_price: i32,
    configured_quantity: u16,
    item_class: i32,
    quality: i32,
    appearance_flags: u32,
    wu_xing: u8,
    bound: bool,
    expiry_days: i32,
    expiry_source: String,
}

#[derive(Debug, Deserialize)]
struct ShopsFileJson {
    schema_version: u8,
    source_contract: ShopContractJson,
    counts: ShopCountsJson,
    cash_items: Vec<CashItemJson>,
    shops: Vec<ShopDefJson>,
}

pub fn compile_shops<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::ShopCatalogueTable<'a>>> {
    let src: ShopsFileJson = loader.read_json("items/shops.json")?;
    ensure!(src.schema_version == 1, "unsupported shops schema_version");

    let cash_offs: Vec<_> = src
        .cash_items
        .iter()
        .map(|c| {
            let item_id = Some(b.create_string(&c.item_id));
            let item_name = Some(b.create_string(&c.item_name));
            let expiry_source = Some(b.create_string(&c.expiry_source));
            fb::CashItemDefinitionTable::create(
                b,
                &fb::CashItemDefinitionTableArgs {
                    item_id,
                    item_name,
                    source_line: c.source_line,
                    unit_price: c.unit_price,
                    configured_quantity: c.configured_quantity,
                    item_class: c.item_class,
                    quality: c.quality,
                    appearance_flags: c.appearance_flags,
                    wu_xing: c.wu_xing,
                    bound: c.bound,
                    expiry_days: c.expiry_days,
                    expiry_source,
                },
            )
        })
        .collect();

    let mut shop_offs = Vec::with_capacity(src.shops.len());
    for s in &src.shops {
        let bind_offs: Vec<_> = s
            .bindings
            .iter()
            .map(|bi| {
                let map = Some(b.create_string(&bi.map));
                let npc_name = Some(b.create_string(&bi.npc_name));
                let source = Some(b.create_string(&bi.source));
                let source_sha256 = Some(b.create_string(&bi.source_sha256));
                let source_lines = Some(b.create_vector(&bi.source_lines));
                fb::ShopBindingTable::create(
                    b,
                    &fb::ShopBindingTableArgs {
                        map,
                        npc_name,
                        source,
                        source_sha256,
                        source_lines,
                    },
                )
            })
            .collect();

        let mut entry_offs = Vec::with_capacity(s.entries.len());
        for e in &s.entries {
            let source_section = Some(b.create_string(&e.source_section));
            let item_id = Some(b.create_string(&e.item_id));
            let item_name = Some(b.create_string(&e.item_name));
            entry_offs.push(fb::ShopEntryTable::create(
                b,
                &fb::ShopEntryTableArgs {
                    source_section,
                    source_line: e.source_line,
                    item_id,
                    item_name,
                    hud_x: e.hud_x,
                    hud_y: e.hud_y,
                    currency: parse_shop_currency(&e.currency)?,
                    unit_price: e.unit_price,
                    stock: e.stock,
                    available: e.available,
                    cash_definition_line: e.cash_definition_line,
                    configured_quantity: e.configured_quantity,
                },
            ));
        }

        let id = Some(b.create_string(&s.id));
        let name = Some(b.create_string(&s.name));
        let area = Some(b.create_string(&s.area));
        let bindings = Some(b.create_vector(&bind_offs));
        let entries = Some(b.create_vector(&entry_offs));
        shop_offs.push(fb::ShopDefinitionTable::create(
            b,
            &fb::ShopDefinitionTableArgs {
                id,
                kind: parse_shop_kind(&s.kind)?,
                name,
                area,
                global_access: s.global_access,
                bindings,
                entries,
            },
        ));
    }

    let cash_shop_authority = Some(build_file_hash(b, &src.source_contract.cash_shop_authority));
    let client_cash_master = Some(build_file_hash(b, &src.source_contract.client_cash_master));
    let duplicate_policy = Some(b.create_string(&src.source_contract.duplicate_policy));
    let stock_policy = Some(b.create_string(&src.source_contract.stock_policy));
    let cash_items = Some(b.create_vector(&cash_offs));
    let shops = Some(b.create_vector(&shop_offs));
    Ok(fb::ShopCatalogueTable::create(
        b,
        &fb::ShopCatalogueTableArgs {
            schema_version: src.schema_version,
            cash_shop_authority,
            client_cash_master,
            duplicate_policy,
            stock_policy,
            count_normal_shops: src.counts.normal_shops,
            count_cash_shops: src.counts.cash_shops,
            count_entries: src.counts.entries,
            count_cash_master_items: src.counts.cash_master_items,
            cash_items,
            shops,
        },
    ))
}

