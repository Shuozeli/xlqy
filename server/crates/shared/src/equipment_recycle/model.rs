use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EquipmentRecycleAction {
    Preview,
    Recycle,
    Close,
    /// 一键分解: every eligible bag equipment into its 分解.txt materials.
    Decompose,
    /// Store the 自动回收 toggle and filter carried with the request.
    SetAutoRecycle,
}

/// The 自动回收 fields of a request (only read for `SetAutoRecycle`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoRecycleRequest {
    pub enabled: bool,
    pub max_level: u8,
    pub class_mask: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentRecycleState {
    pub class_mask: u8,
    pub count_class1: u16,
    pub count_class2: u16,
    pub count_class3: u16,
    pub count_class4: u16,
    pub preview_items: u16,
    pub preview_gold: u64,
    pub preview_numen: u32,
    pub enhance_today: u16,
    pub enhance_cap: u16,
    pub refine_today: u16,
    pub refine_cap: u16,
    pub inlay_today: u16,
    pub inlay_cap: u16,
    pub message: String,
    /// 一键分解 preview: bag equipment the decompose filter would take.
    pub decompose_items: u16,
    pub auto: AutoRecycleRequest,
}
