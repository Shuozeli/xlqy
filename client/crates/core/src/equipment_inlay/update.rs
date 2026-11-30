use super::{EquipmentInlayRequest, EquipmentInlaySnapshot, EquipmentInlayUiEvent};
use crate::{ServerAction, WorldSnapshot};

/// After any UI event: the panel closes with its owning 生活技能 window.
pub fn close_with_life_skill(
    life_skill_open: bool,
    world: &mut WorldSnapshot,
    mut out: Vec<ServerAction>,
) -> Vec<ServerAction> {
    out.extend(
        world
            .equipment_inlay
            .close_without_owner(life_skill_open)
            .map(ServerAction::EquipmentInlay),
    );
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentInlayState {
    pub open: bool,
    pub snapshot: Option<EquipmentInlaySnapshot>,
    pub pending_action: bool,
    pub refresh_requested: bool,
}

impl EquipmentInlayState {
    pub fn apply_ui(&mut self, event: EquipmentInlayUiEvent) {
        match event {
            EquipmentInlayUiEvent::Open => {
                *self = Self {
                    open: true,
                    pending_action: true,
                    ..Self::default()
                };
            }
            EquipmentInlayUiEvent::Inlay(_) => {
                self.pending_action = true;
            }
            EquipmentInlayUiEvent::Close => *self = Self::default(),
        }
    }

    pub fn receive(&mut self, snapshot: EquipmentInlaySnapshot) -> bool {
        if !self.open {
            return false;
        }
        self.snapshot = Some(snapshot);
        self.pending_action = false;
        self.refresh_requested = false;
        true
    }

    pub fn inventory_changed(&mut self) {
        if self.open && !self.pending_action {
            self.refresh_requested = true;
        }
    }

    /// The panel belongs to the 生活技能 window whose 镶嵌 operation opens
    /// it. Closing that window by any path (its X, the HUD button, the
    /// hotkey, Esc) closes the panel too; returns the close request to send.
    pub fn close_without_owner(&mut self, life_skill_open: bool) -> Option<EquipmentInlayRequest> {
        if !self.open || life_skill_open {
            return None;
        }
        *self = Self::default();
        Some(EquipmentInlayRequest::Close)
    }

    /// A login or reconnect baseline: an answer in flight on the old link is
    /// lost, so ask again instead of waiting (with every 镶嵌 disabled) for
    /// a reply that never comes.
    pub fn resync(&mut self) {
        if self.open {
            self.pending_action = false;
            self.refresh_requested = true;
        }
    }

    pub fn take_refresh(&mut self) -> Option<EquipmentInlayRequest> {
        std::mem::take(&mut self.refresh_requested).then_some(EquipmentInlayRequest::Preview)
    }
}
