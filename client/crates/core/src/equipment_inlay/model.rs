use crate::equipment_progression::InlayStat;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EquipmentInlayReject {
    #[default]
    None,
    CraftEmpty,
    CraftSlotCount,
    NotInlayable,
    InvalidStat,
    GemShort,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EquipmentInlayRowSnapshot {
    pub stat: InlayStat,
    pub tier: u8,
    pub gem: String,
    pub stacks: u16,
    pub total_bonus: i32,
    pub next_bonus: i32,
    pub next_cost: u32,
    pub gems_available: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct EquipmentInlaySnapshot {
    pub reject: EquipmentInlayReject,
    pub message: String,
    pub item_name: String,
    pub item_class: u8,
    pub total_stacks: u32,
    pub rows: Vec<EquipmentInlayRowSnapshot>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EquipmentInlayRequest {
    Preview,
    Inlay { stat: InlayStat },
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EquipmentInlayUiEvent {
    Open,
    Inlay(InlayStat),
    Close,
}

impl EquipmentInlayUiEvent {
    pub fn request(self) -> EquipmentInlayRequest {
        match self {
            Self::Open => EquipmentInlayRequest::Preview,
            Self::Inlay(stat) => EquipmentInlayRequest::Inlay { stat },
            Self::Close => EquipmentInlayRequest::Close,
        }
    }
}
