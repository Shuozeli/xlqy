//! Unified 欧冶子「神兵工坊」5-in-1 equipment workshop state, enhancement
//! preview, transparent slot staging (allowing players to click worn or bag
//! items directly), and unified UI projection.

mod enhance_preview;
mod model;
mod projection;
mod staging;
#[cfg(test)]
mod tests;
mod update;

pub(crate) use enhance_preview::item_required_level;
pub use enhance_preview::{
    count_bag_item, enhance_preview, enhance_preview_of, is_pet, star_cap, EnhancePreviewView,
};
pub use model::{
    help_tips, EquipmentWorkshopState, EquipmentWorkshopUiEvent, MaterialSource, WorkshopSource, WorkshopTab,
};
pub use projection::{view, WorkshopItemRow, WorkshopItemSummary, WorkshopResources, WorkshopView};
pub use staging::{
    aim_auto_enhance, at_smith, auto_enhance_blocked, enhance_blocked, restore_actions,
    take_auto_select,
};
pub use update::{dispatch_workshop, receive_upgrade_reply, take_ouyezi_shortcut, OuyeziDialogueStep};
