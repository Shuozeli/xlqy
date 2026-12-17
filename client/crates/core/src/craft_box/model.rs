use crate::model::{EquipSlot, SlotRef};

/// One tap on the 生活技能 box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CraftBoxUiEvent {
    /// Bag or worn item → first free box slot.
    Put(SlotRef),
    /// Box slot → where it came from, else the bag.
    Take(u32),
    ReturnAll,
    /// 开始 of the selected operation. `quantity` counts only for
    /// 烹饪/酿酒/制药/炼丹, the operations the server repeats.
    Start {
        quantity: u8,
    },
}

/// Worn gear a tap put into box slot `slot`, so it can be worn again after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WornOrigin {
    pub slot: u32,
    pub name: String,
    pub worn: EquipSlot,
}
