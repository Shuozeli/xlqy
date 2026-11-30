#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct EquipmentRecycleSnapshot {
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
    /// 一键分解 preview: eligible bag equipment.
    pub decompose_items: u16,
    /// The stored 自动回收 settings.
    pub auto: AutoRecycleSettings,
}

/// 自动回收 toggle and filter. `class_mask` bit 0 = 凡器 … bit 3 = 仙器;
/// `max_level` 0 = any required level.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AutoRecycleSettings {
    pub enabled: bool,
    pub max_level: u8,
    pub class_mask: u8,
}

/// The default 自动回收 filter: 凡器 and 法器 up to level 60.
pub const DEFAULT_AUTO_RECYCLE: AutoRecycleSettings = AutoRecycleSettings {
    enabled: false,
    max_level: 60,
    class_mask: 0b0011,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EquipmentRecycleRequest {
    Preview { class_mask: u8 },
    Recycle { class_mask: u8 },
    Close,
    /// 一键分解 into 分解.txt materials.
    Decompose { class_mask: u8 },
    /// Store the 自动回收 settings.
    SetAuto { class_mask: u8, auto: AutoRecycleSettings },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EquipmentRecycleUiEvent {
    Open,
    SetMask(u8),
    Recycle(u8),
    Close,
    /// 一键分解 with the panel's current class mask.
    Decompose(u8),
    /// Store 自动回收, with the panel's current class mask.
    SetAuto(u8, AutoRecycleSettings),
}

pub const DEFAULT_RECYCLE_MASK: u8 = 0b0011; // 法器(绿) + 宝器(蓝)

impl EquipmentRecycleUiEvent {
    pub fn request(self) -> EquipmentRecycleRequest {
        match self {
            Self::Open => EquipmentRecycleRequest::Preview {
                class_mask: DEFAULT_RECYCLE_MASK,
            },
            Self::SetMask(class_mask) => EquipmentRecycleRequest::Preview { class_mask },
            Self::Recycle(class_mask) => EquipmentRecycleRequest::Recycle { class_mask },
            Self::Close => EquipmentRecycleRequest::Close,
            Self::Decompose(class_mask) => EquipmentRecycleRequest::Decompose { class_mask },
            Self::SetAuto(class_mask, auto) => EquipmentRecycleRequest::SetAuto { class_mask, auto },
        }
    }
}
