//! The typed item definition delivered once in the FlatBuffers catalogue.
use crate::view::ItemKind;
use super::{ItemReq, ItemStats};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ItemDef {
    pub definition_id: String,
    pub visual_asset_id: String,
    pub name: String,
    pub kind: ItemKind,
    pub equip_slot: i64,
    pub req: ItemReq,
    pub stats: ItemStats,
    pub use_life: i64,
    pub use_thew: i64,
    pub use_mana: i64,
    pub description: String,
    pub cannot_drop: bool,
    pub cannot_trade: bool,
    pub cannot_player_sell: bool,
    pub duration_seconds: i64,
    /// Original m_Cost. None means an older catalogue did not provide it.
    pub source_cost: Option<i64>,
    /// Kind-11 restore floor in basis points, `[life, thew, mana]`.
    pub restore_pct_bp: [u16; 3],
}
