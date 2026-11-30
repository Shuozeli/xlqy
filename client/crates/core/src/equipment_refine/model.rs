use crate::equipment_progression::RefineLine;

/// Typed reject reasons, in the order the server checks them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

/// One decoded `S2cEquipmentRefineState`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentRefineSnapshot {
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

/// One `C2sEquipmentRefine` command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentRefineRequest {
    Preview { lock_mask: u8 },
    Roll { lock_mask: u8 },
    Keep,
    Discard,
    Close,
}

/// What the 洗练 view's buttons emit. Each carries what its command needs, so
/// the request does not depend on when the local half is applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentRefineUiEvent {
    /// The 洗练 button of the 欧冶子 window.
    Open,
    /// A lock box was toggled: the new lock mask (only while no candidate).
    SetLocks(u8),
    /// 洗练 with the shown lock mask.
    Roll(u8),
    Keep,
    Discard,
    /// 返回: back to the equipment window (drops a pending candidate).
    Close,
}

impl EquipmentRefineUiEvent {
    pub fn request(self) -> EquipmentRefineRequest {
        match self {
            Self::Open => EquipmentRefineRequest::Preview { lock_mask: 0 },
            Self::SetLocks(lock_mask) => EquipmentRefineRequest::Preview { lock_mask },
            Self::Roll(lock_mask) => EquipmentRefineRequest::Roll { lock_mask },
            Self::Keep => EquipmentRefineRequest::Keep,
            Self::Discard => EquipmentRefineRequest::Discard,
            Self::Close => EquipmentRefineRequest::Close,
        }
    }
}
