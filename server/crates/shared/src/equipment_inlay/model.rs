use crate::equipment_progression::InlayStat;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EquipmentInlayAction {
    Preview,
    Inlay,
    Close,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EquipmentInlayReject {
    #[default]
    None,
    CraftEmpty,
    CraftSlotCount,
    NotInlayable,
    InvalidStat,
    GemShort,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentInlayRow {
    pub stat: InlayStat,
    pub tier: u8,
    pub gem: String,
    pub stacks: u16,
    pub total_bonus: i32,
    pub next_bonus: i32,
    pub next_cost: u32,
    pub gems_available: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentInlayState {
    pub reject: EquipmentInlayReject,
    pub message: String,
    pub item_name: String,
    pub item_class: u8,
    pub total_stacks: u32,
    pub rows: Vec<EquipmentInlayRow>,
}
