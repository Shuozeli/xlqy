//! Unified 欧冶子「神兵工坊」5-in-1 equipment workshop state, enhancement
//! preview, transparent slot staging (allowing players to click worn or bag
//! items directly), and unified UI projection.

mod enhance_preview;
mod model;
mod projection;
#[cfg(test)]
mod tests;
mod update;

pub use enhance_preview::{enhance_preview, is_pet, EnhancePreviewView, PET_STAR_CAP};
pub use model::{
    EquipmentWorkshopState, EquipmentWorkshopUiEvent, MaterialSource, WorkshopSource, WorkshopTab,
};
pub use projection::{view, WorkshopItemRow, WorkshopItemSummary, WorkshopResources, WorkshopView};
pub use update::{
    aim_auto_enhance, dispatch_workshop, receive_upgrade_reply, restore_actions, take_auto_select,
    take_ouyezi_shortcut, OuyeziDialogueStep,
};
