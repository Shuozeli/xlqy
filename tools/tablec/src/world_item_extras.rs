//! Compilers for `items/extension_items.json` and `items/potion_scaling.json`.

use crate::common::InputLoader;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, ensure, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionItemsJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    items: Vec<ExtensionItemJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionItemJson {
    name: String,
    id: String,
    base: String,
    description: String,
    base_price: i32,
    general_shop_can_sell: bool,
    #[serde(default)]
    visual_asset_id: Option<String>,
    #[serde(default)]
    icon: Option<String>,
}

pub fn compile_item_extensions<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::ExtensionItemsTable<'a>>> {
    let src: ExtensionItemsJson = loader.read_json("items/extension_items.json")?;
    ensure!(
        src.format == "xlqy-extension-items" && src.schema_version == 1,
        "unsupported extension_items format/version"
    );
    let offs: Vec<_> = src
        .items
        .iter()
        .map(|it| {
            let name = Some(b.create_string(&it.name));
            let id = Some(b.create_string(&it.id));
            let base = Some(b.create_string(&it.base));
            let description = Some(b.create_string(&it.description));
            let visual_asset_id = it.visual_asset_id.as_deref().map(|s| b.create_string(s));
            let icon = it.icon.as_deref().map(|s| b.create_string(s));
            fb::ExtensionItemDeclTable::create(
                b,
                &fb::ExtensionItemDeclTableArgs {
                    name,
                    id,
                    base,
                    description,
                    base_price: it.base_price,
                    general_shop_can_sell: it.general_shop_can_sell,
                    visual_asset_id,
                    has_visual_asset_id: it.visual_asset_id.is_some(),
                    icon,
                    has_icon: it.icon.is_some(),
                },
            )
        })
        .collect();
    let format = Some(b.create_string(&src.format));
    let items = Some(b.create_vector(&offs));
    Ok(fb::ExtensionItemsTable::create(
        b,
        &fb::ExtensionItemsTableArgs {
            format,
            schema_version: src.schema_version,
            items,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PotionScalingJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: BTreeMap<String, String>,
    rounding: String,
    pool: String,
    ladder: PotionLadderJson,
    items: Vec<PotionItemJson>,
    unscaled: Vec<PotionUnscaledJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PotionLadderJson {
    base_bp: u16,
    step_bp: u16,
    max_tier: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PotionItemJson {
    item_id: String,
    item_name: String,
    resource: String,
    flat: i32,
    duration_seconds: i32,
    tier: u8,
    pct_bp: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PotionUnscaledJson {
    item_id: String,
    item_name: String,
    reason: String,
}

pub fn compile_potion_scaling<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::PotionScalingTable<'a>>> {
    let src: PotionScalingJson = loader.read_json("items/potion_scaling.json")?;
    ensure!(
        src.format == "xlqy-potion-scaling" && src.schema_version == 1,
        "unsupported potion_scaling format/version"
    );
    let mut item_offs = Vec::with_capacity(src.items.len());
    for it in &src.items {
        let resource = match it.resource.as_str() {
            "life" => fb::PotionResourceKind::Life,
            "thew" => fb::PotionResourceKind::Thew,
            "mana" => fb::PotionResourceKind::Mana,
            other => bail!("unknown potion resource '{other}'"),
        };
        let item_id = Some(b.create_string(&it.item_id));
        let item_name = Some(b.create_string(&it.item_name));
        item_offs.push(fb::PotionScalingItemTable::create(
            b,
            &fb::PotionScalingItemTableArgs {
                item_id,
                item_name,
                resource,
                flat: it.flat,
                duration_seconds: it.duration_seconds,
                tier: it.tier,
                pct_bp: it.pct_bp,
            },
        ));
    }
    let unscaled_offs: Vec<_> = src
        .unscaled
        .iter()
        .map(|u| {
            let item_id = Some(b.create_string(&u.item_id));
            let item_name = Some(b.create_string(&u.item_name));
            let reason = Some(b.create_string(&u.reason));
            fb::PotionUnscaledItemTable::create(
                b,
                &fb::PotionUnscaledItemTableArgs {
                    item_id,
                    item_name,
                    reason,
                },
            )
        })
        .collect();
    let format = Some(b.create_string(&src.format));
    let rounding = Some(b.create_string(&src.rounding));
    let pool = Some(b.create_string(&src.pool));
    let items = Some(b.create_vector(&item_offs));
    let unscaled = Some(b.create_vector(&unscaled_offs));
    Ok(fb::PotionScalingTable::create(
        b,
        &fb::PotionScalingTableArgs {
            format,
            schema_version: src.schema_version,
            rounding,
            pool,
            ladder_base_bp: src.ladder.base_bp,
            ladder_step_bp: src.ladder.step_bp,
            ladder_max_tier: src.ladder.max_tier,
            items,
            unscaled,
        },
    ))
}
