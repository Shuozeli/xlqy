//! `SnapItemDef` → typed `ItemDef`, including the kind-11 restore floor
//! (docs/potion-scaling-design.md).
use super::{item_kind, item_req, item_stats, p, s};
use xlqy_core::world::ItemDef;

pub(super) fn item_def(d: p::SnapItemDef) -> ItemDef {
    ItemDef {
        definition_id: s(d.definition_id()),
        visual_asset_id: s(d.visual_asset_id()),
        name: s(d.name()),
        kind: item_kind(d.kind().0),
        equip_slot: d.equip_slot() as i64,
        req: d.req().map(item_req).unwrap_or_default(),
        stats: d.stats().map(item_stats).unwrap_or_default(),
        use_life: d.use_life() as i64,
        use_thew: d.use_thew() as i64,
        use_mana: d.use_mana() as i64,
        description: s(d.description()),
        cannot_drop: !d.can_drop(),
        cannot_trade: !d.can_trade(),
        cannot_player_sell: !d.can_player_sell(),
        duration_seconds: d.duration_seconds() as i64,
        source_cost: d.source_cost_known().then(|| i64::from(d.source_cost())),
        restore_pct_bp: [d.life_pct_bp(), d.thew_pct_bp(), d.mana_pct_bp()],
    }
}

#[cfg(test)]
#[path = "item_definition_tests.rs"]
mod tests;
