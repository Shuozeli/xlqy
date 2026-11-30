use super::{
    model::DEFAULT_RECYCLE_MASK, EquipmentRecycleRequest, EquipmentRecycleSnapshot,
    EquipmentRecycleUiEvent,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentRecycleState {
    pub open: bool,
    pub class_mask: u8,
    pub snapshot: Option<EquipmentRecycleSnapshot>,
    pub pending_action: bool,
    pub refresh_requested: bool,
}

impl EquipmentRecycleState {
    pub fn apply_ui(&mut self, event: EquipmentRecycleUiEvent) {
        match event {
            EquipmentRecycleUiEvent::Open => {
                *self = Self {
                    open: true,
                    class_mask: DEFAULT_RECYCLE_MASK,
                    pending_action: true,
                    ..Self::default()
                };
            }
            EquipmentRecycleUiEvent::SetMask(mask) => {
                self.class_mask = mask & 0x0f;
                self.pending_action = true;
            }
            EquipmentRecycleUiEvent::Recycle(mask) => {
                self.class_mask = mask & 0x0f;
                self.pending_action = true;
            }
            EquipmentRecycleUiEvent::Decompose(mask) | EquipmentRecycleUiEvent::SetAuto(mask, _) => {
                self.class_mask = mask & 0x0f;
                self.pending_action = true;
            }
            EquipmentRecycleUiEvent::Close => *self = Self::default(),
        }
    }

    pub fn receive(&mut self, snapshot: EquipmentRecycleSnapshot) -> bool {
        if !self.open {
            return false;
        }
        self.class_mask = snapshot.class_mask & 0x0f;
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

    pub fn take_refresh(&mut self) -> Option<EquipmentRecycleRequest> {
        std::mem::take(&mut self.refresh_requested).then_some(EquipmentRecycleRequest::Preview {
            class_mask: self.class_mask,
        })
    }
}
