use serde::{Deserialize, Serialize};

use crate::equipment_progression::RefineLine;

/// What the client asks of the 洗练 view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EquipmentRefineAction {
    Preview,
    Roll,
    Keep,
    Discard,
    Close,
}

/// Typed reject reasons, in the order the server checks them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EquipmentRefineReject {
    #[default]
    None,
    NotOpen,
    CraftSlotCount,
    NotRefinable,
    LockInvalid,
    StoneShort,
    CandidatePending,
    NoCandidate,
    Stale,
}

/// One `S2cEquipmentRefineState`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentRefineState {
    pub reject: EquipmentRefineReject,
    pub message: String,
    pub item_name: String,
    pub item_class: u8,
    pub line_slots: u8,
    pub lines: Vec<RefineLine>,
    pub candidate: Vec<RefineLine>,
    pub lock_mask: u8,
    pub stone: String,
    pub stone_cost: u16,
    pub stones_available: u32,
    pub rolls_since_purple: u16,
    pub rolls_since_gold: u16,
    pub purple_pity: u16,
    pub gold_pity: u16,
}
