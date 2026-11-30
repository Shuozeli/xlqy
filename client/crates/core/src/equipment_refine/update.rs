use super::{EquipmentRefineReject, EquipmentRefineRequest, EquipmentRefineSnapshot, EquipmentRefineUiEvent};

/// Connection-local view state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentRefineState {
    pub open: bool,
    pub snapshot: Option<EquipmentRefineSnapshot>,
    pub lock_mask: u8,
    /// An action was sent and its state has not arrived.
    pub pending_action: bool,
    pub refresh_requested: bool,
}

impl EquipmentRefineState {
    /// The local half of a button, applied before its command is sent.
    pub fn apply_ui(&mut self, event: EquipmentRefineUiEvent) {
        match event {
            EquipmentRefineUiEvent::Open => {
                *self = Self {
                    open: true,
                    pending_action: true,
                    ..Self::default()
                };
            }
            EquipmentRefineUiEvent::SetLocks(lock_mask) => {
                self.lock_mask = lock_mask;
                self.pending_action = true;
            }
            EquipmentRefineUiEvent::Roll(_) | EquipmentRefineUiEvent::Discard => {
                self.pending_action = true;
            }
            EquipmentRefineUiEvent::Keep => {
                self.pending_action = true;
                self.lock_mask = 0;
            }
            EquipmentRefineUiEvent::Close => *self = Self::default(),
        }
    }

    /// Apply one server state. `NotOpen` closes the view.
    pub fn receive(&mut self, snapshot: EquipmentRefineSnapshot) -> bool {
        if snapshot.reject == EquipmentRefineReject::NotOpen {
            *self = Self::default();
            return true;
        }
        if !self.open {
            return false;
        }
        if !snapshot.candidate.is_empty() {
            self.lock_mask = snapshot.lock_mask;
        }
        self.snapshot = Some(snapshot);
        self.pending_action = false;
        self.refresh_requested = false;
        true
    }

    /// An authoritative inventory frame arrived: the craft item may differ.
    pub fn inventory_changed(&mut self) {
        if self.open && !self.pending_action {
            self.refresh_requested = true;
        }
    }

    /// The pending refresh command, at most once per request.
    pub fn take_refresh(&mut self) -> Option<EquipmentRefineRequest> {
        std::mem::take(&mut self.refresh_requested).then_some(EquipmentRefineRequest::Preview {
            lock_mask: self.lock_mask,
        })
    }
}
