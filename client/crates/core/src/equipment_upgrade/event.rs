use super::{EquipmentUpgradeMode, EquipmentUpgradeRequest};

/// What the upgrade window's buttons emit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EquipmentUpgradeUiEvent {
    /// 确定 with the target the preview showed.
    Confirm {
        target_template_id: String,
        mode: EquipmentUpgradeMode,
    },
    /// 升级 / 锻造神器 tab: ask for that operation's preview.
    SwitchMode(EquipmentUpgradeMode),
    /// 取消 or closing the window.
    Close,
}

impl EquipmentUpgradeUiEvent {
    pub fn request(&self) -> EquipmentUpgradeRequest {
        match self {
            Self::Confirm {
                target_template_id,
                mode,
            } => EquipmentUpgradeRequest::Confirm {
                target_template_id: target_template_id.clone(),
                mode: *mode,
            },
            Self::SwitchMode(mode) => EquipmentUpgradeRequest::Preview { mode: *mode },
            Self::Close => EquipmentUpgradeRequest::Close,
        }
    }
}
