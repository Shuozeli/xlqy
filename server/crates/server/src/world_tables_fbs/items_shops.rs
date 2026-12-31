//! FlatBuffers decoders for shops, shop changes, extension items, and potion scaling.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};
use xlqy3_shared::models::{ShopCurrency, ShopKind};
use xlqy3_shared::world_tables_fb as fb;

use super::{opt_str, str_vec, verify};
use crate::item_extensions::{Declaration as ExtItemsDecl, DeclaredItem};
use crate::potion_scaling::{
    Declaration as PotionDecl, ItemDecl as PotionItemDecl, LadderDecl, Resource as PotionResource,
    UnscaledDecl,
};
use crate::shop::changes::{
    Added, Currency as ChangeCurrency, NeverSell, Price, Removed, RemovedPage, Replaced,
    ShopChanges,
};
use crate::shop::{
    CashItemDefinition, ShopBinding, ShopDefinition, ShopEntry, ShopFile, SourceContract,
    SourceCounts, SourceFileHash,
};

fn decode_shop_kind(k: fb::ShopKindStorage) -> ShopKind {
    match k {
        fb::ShopKindStorage::Normal => ShopKind::Normal,
        fb::ShopKindStorage::Cash => ShopKind::Cash,
        _ => ShopKind::Unspecified,
    }
}

fn decode_shop_currency(c: fb::ShopCurrencyStorage) -> ShopCurrency {
    match c {
        fb::ShopCurrencyStorage::Gold => ShopCurrency::Gold,
        fb::ShopCurrencyStorage::ItemGold => ShopCurrency::ItemGold,
        _ => ShopCurrency::Unspecified,
    }
}

fn decode_change_currency(c: fb::ShopCurrencyStorage) -> Result<ChangeCurrency> {
    match c {
        fb::ShopCurrencyStorage::Gold => Ok(ChangeCurrency::Gold),
        fb::ShopCurrencyStorage::ItemGold => Ok(ChangeCurrency::ItemGold),
        other => bail!("invalid ShopChanges currency {:?}", other),
    }
}

fn decode_file_hash(h: Option<fb::SourceFileHashTable<'_>>) -> SourceFileHash {
    let Some(h) = h else {
        return SourceFileHash {
            path: String::new(),
            sha256: String::new(),
        };
    };
    SourceFileHash {
        path: opt_str(h.path()),
        sha256: opt_str(h.sha256()),
    }
}

pub(crate) fn decode_shops(bytes: &[u8]) -> Result<ShopFile> {
    let root = verify(bytes)?;
    let t = root.shops().ok_or_else(|| anyhow!("missing shops"))?;
    let cash_items = t
        .cash_items()
        .map(|v| {
            v.iter()
                .map(|c| CashItemDefinition {
                    item_id: opt_str(c.item_id()),
                    item_name: opt_str(c.item_name()),
                    source_line: c.source_line() as usize,
                    unit_price: c.unit_price(),
                    configured_quantity: c.configured_quantity(),
                    item_class: c.item_class(),
                    quality: c.quality(),
                    appearance_flags: c.appearance_flags(),
                    wu_xing: c.wu_xing(),
                    bound: c.bound(),
                    expiry_days: c.expiry_days(),
                    expiry_source: opt_str(c.expiry_source()),
                })
                .collect()
        })
        .unwrap_or_default();
    let shops = t
        .shops()
        .map(|v| {
            v.iter()
                .map(|s| ShopDefinition {
                    id: opt_str(s.id()),
                    kind: decode_shop_kind(s.kind()),
                    name: opt_str(s.name()),
                    area: opt_str(s.area()),
                    global_access: s.global_access(),
                    bindings: s
                        .bindings()
                        .map(|bv| {
                            bv.iter()
                                .map(|b| ShopBinding {
                                    map: opt_str(b.map()),
                                    npc_name: opt_str(b.npc_name()),
                                    source: opt_str(b.source()),
                                    source_sha256: opt_str(b.source_sha256()),
                                    source_lines: b
                                        .source_lines()
                                        .map(|ls| ls.iter().map(|l| l as usize).collect())
                                        .unwrap_or_default(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    entries: s
                        .entries()
                        .map(|ev| {
                            ev.iter()
                                .map(|e| ShopEntry {
                                    source_section: opt_str(e.source_section()),
                                    source_line: e.source_line() as usize,
                                    item_id: opt_str(e.item_id()),
                                    item_name: opt_str(e.item_name()),
                                    hud_x: e.hud_x(),
                                    hud_y: e.hud_y(),
                                    currency: decode_shop_currency(e.currency()),
                                    unit_price: e.unit_price(),
                                    stock: e.stock(),
                                    available: e.available(),
                                    cash_definition_line: e.cash_definition_line() as usize,
                                    configured_quantity: e.configured_quantity(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(ShopFile {
        schema_version: t.schema_version(),
        source_contract: SourceContract {
            cash_shop_authority: decode_file_hash(t.cash_shop_authority()),
            client_cash_master: decode_file_hash(t.client_cash_master()),
            duplicate_policy: opt_str(t.duplicate_policy()),
            stock_policy: opt_str(t.stock_policy()),
        },
        counts: SourceCounts {
            normal_shops: t.count_normal_shops() as usize,
            cash_shops: t.count_cash_shops() as usize,
            entries: t.count_entries() as usize,
            cash_master_items: t.count_cash_master_items() as usize,
        },
        cash_items,
        shops,
    })
}

pub(crate) fn decode_shop_changes(bytes: &[u8]) -> Result<ShopChanges> {
    let root = verify(bytes)?;
    let t = root
        .shop_changes()
        .ok_or_else(|| anyhow!("missing shop_changes"))?;
    let mut added = Vec::new();
    if let Some(av) = t.added() {
        for a in av.iter() {
            added.push(Added {
                shop: opt_str(a.shop()),
                item: opt_str(a.item()),
                price: a.price(),
                currency: decode_change_currency(a.currency())?,
                reason: opt_str(a.reason()),
            });
        }
    }
    let mut prices = Vec::new();
    if let Some(pv) = t.prices() {
        for p in pv.iter() {
            prices.push(Price {
                item: opt_str(p.item()),
                currency: decode_change_currency(p.currency())?,
                original: p.original(),
                price: p.price(),
                reason: opt_str(p.reason()),
            });
        }
    }
    Ok(ShopChanges {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: String::new(),
        never_sell: t
            .never_sell()
            .map(|v| {
                v.iter()
                    .map(|n| NeverSell {
                        items: str_vec(n.items()),
                        reason: opt_str(n.reason()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        removed_pages: t
            .removed_pages()
            .map(|v| {
                v.iter()
                    .map(|r| RemovedPage {
                        page: opt_str(r.page()),
                        reason: opt_str(r.reason()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        removed: t
            .removed()
            .map(|v| {
                v.iter()
                    .map(|r| Removed {
                        shop: opt_str(r.shop()),
                        items: str_vec(r.items()),
                        reason: opt_str(r.reason()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        replaced: t
            .replaced()
            .map(|v| {
                v.iter()
                    .map(|r| Replaced {
                        item: opt_str(r.item()),
                        with: opt_str(r.replacement()),
                        reason: opt_str(r.reason()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        added,
        prices,
    })
}

pub(crate) fn decode_extension_items(bytes: &[u8]) -> Result<ExtItemsDecl> {
    let root = verify(bytes)?;
    let t = root
        .item_extensions()
        .ok_or_else(|| anyhow!("missing item_extensions"))?;
    let items = t
        .items()
        .map(|v| {
            v.iter()
                .map(|i| DeclaredItem {
                    name: opt_str(i.name()),
                    id: opt_str(i.id()),
                    base: opt_str(i.base()),
                    description: opt_str(i.description()),
                    base_price: i.base_price(),
                    general_shop_can_sell: i.general_shop_can_sell(),
                    visual_asset_id: i.has_visual_asset_id().then(|| opt_str(i.visual_asset_id())),
                    icon: i.has_icon().then(|| opt_str(i.icon())),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(ExtItemsDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: String::new(),
        items,
    })
}

pub(crate) fn decode_potion_scaling(bytes: &[u8]) -> Result<PotionDecl> {
    let root = verify(bytes)?;
    let t = root
        .potion_scaling()
        .ok_or_else(|| anyhow!("missing potion_scaling"))?;
    let mut items = Vec::new();
    if let Some(iv) = t.items() {
        for i in iv.iter() {
            let resource = match i.resource() {
                fb::PotionResourceKind::Life => PotionResource::Life,
                fb::PotionResourceKind::Thew => PotionResource::Thew,
                fb::PotionResourceKind::Mana => PotionResource::Mana,
                other => bail!("unknown PotionResourceKind {:?}", other),
            };
            items.push(PotionItemDecl {
                item_id: opt_str(i.item_id()),
                item_name: opt_str(i.item_name()),
                resource,
                flat: i.flat(),
                duration_seconds: i.duration_seconds(),
                tier: i.tier(),
                pct_bp: i.pct_bp(),
            });
        }
    }
    let unscaled = t
        .unscaled()
        .map(|v| {
            v.iter()
                .map(|u| UnscaledDecl {
                    item_id: opt_str(u.item_id()),
                    item_name: opt_str(u.item_name()),
                    reason: opt_str(u.reason()),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(PotionDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: HashMap::new(),
        rounding: opt_str(t.rounding()),
        pool: opt_str(t.pool()),
        ladder: LadderDecl {
            base_bp: t.ladder_base_bp(),
            step_bp: t.ladder_step_bp(),
            max_tier: t.ladder_max_tier(),
        },
        items,
        unscaled,
    })
}
