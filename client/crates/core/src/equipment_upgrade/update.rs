use super::{
    EquipmentUpgradeReject, EquipmentUpgradeReply, EquipmentUpgradeRequest, EquipmentUpgradeState,
    EquipmentUpgradeUiEvent,
};

impl EquipmentUpgradeState {
    /// Apply one server reply. Every preview opens (or refreshes) the window;
    /// `NotOpen` means the server holds no window for this player.
    pub fn receive(&mut self, reply: EquipmentUpgradeReply) -> bool {
        match reply {
            EquipmentUpgradeReply::Preview(preview) => {
                if preview.reject == EquipmentUpgradeReject::NotOpen {
                    *self = Self::default();
                    return true;
                }
                self.open = true;
                self.mode = preview.mode;
                self.preview = Some(preview);
                self.pending_confirm = false;
                self.awaiting_preview = false;
                self.refresh_requested = false;
            }
            EquipmentUpgradeReply::Result(result) => {
                if result.reject == EquipmentUpgradeReject::NotOpen {
                    *self = Self::default();
                    return true;
                }
                if !self.open {
                    return false;
                }
                self.pending_confirm = false;
                self.awaiting_preview = true;
                self.last_result = Some(result);
            }
        }
        true
    }

    /// An authoritative inventory frame arrived: the craft slot or the gem
    /// stacks may have changed, so ask for a fresh plan unless the server is
    /// already sending one after a confirm.
    pub fn inventory_changed(&mut self) {
        if self.open && !self.pending_confirm && !self.awaiting_preview {
            self.refresh_requested = true;
        }
    }

    /// The pending refresh command, at most once per request.
    pub fn take_refresh(&mut self) -> Option<EquipmentUpgradeRequest> {
        std::mem::take(&mut self.refresh_requested)
            .then_some(EquipmentUpgradeRequest::Preview { mode: self.mode })
    }

    /// The local half of a window button, applied before the command is sent.
    pub fn apply_ui(&mut self, event: &EquipmentUpgradeUiEvent) {
        match event {
            EquipmentUpgradeUiEvent::Confirm { .. } => {
                self.pending_confirm = true;
                self.last_result = None;
            }
            EquipmentUpgradeUiEvent::SwitchMode(mode) => {
                self.mode = *mode;
                self.last_result = None;
            }
            EquipmentUpgradeUiEvent::Close => *self = Self::default(),
        }
    }
}
