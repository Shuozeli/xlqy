//! Typed text-UI projections rendered by the TypeScript page.
//!
//! Plain structs of strings and small integers (no 64-bit values, no
//! FlatBuffers types); on wasm32 they are exported through wasm-bindgen so
//! the generated `.d.ts` is the TypeScript contract.

mod afk;
mod assistant_config;
mod assistant_pages;
mod celebration;
mod extras;
mod chat;
#[cfg(test)]
mod chat_tests;
mod combat;
mod create;
mod items;
mod log;
mod mailbox;
mod map_guide;
mod model;
mod play;
mod play_model;
mod scene;
mod session;
mod sheet;
mod social;
mod social_model;
mod tasks;
mod welfare;

pub use model::{
    AppView, CharacterRowView, FriendRowView, ItemRowView, ScreenView, SheetView, StatRowView,
};
pub use assistant_config::{
    project_assistant_config, AssistantConfigView, MedicineRowView, SkillSlotView, ToggleView,
};
pub use assistant_pages::{
    project_assistant_pages, AssistantPagesView, FilterGroupView, LegacyFilterView,
    ThresholdRowView,
};
pub use celebration::{project_celebration, CelebrationView};
pub use combat::{project_combat, ActorView, CombatView, HeroNoticeView, QuickSlotView};
pub use create::{project_character_create, CharacterCreateView, ChoiceView};
pub use extras::{
    project_extras, CraftRecipeView, ExtrasView, RankingRowView, RankingView, ResourceNodeView,
    TaskExtraView, V3EnchantView, V3MapRecView, V3RealmView, V3RecipeView, V3TimedTierView,
    V3TitleView, V3TowerRowView, V3View, VendingListingView, VendingView, VendingWordView,
};
pub use afk::{project_afk, AfkView};
pub use log::{project_log, LogEntryView, LogView};
pub use mailbox::{project_mailbox, MailboxView, REWARD_SEPARATOR};
pub use welfare::{project_welfare, WelfareView, CHEST_CLAIMABLE, CHEST_CLAIMED, CHEST_LOCKED};
pub use play::project_play;
pub use play_model::{
    AssistantView, DialogueView, NavTargetView, NavigationView, PlayView, ShopRowView, ShopView,
};
pub use scene::{
    project_map_grid, project_map_resource, project_scene, SceneBuffView, SceneEntityView,
    SceneFxView, SceneInlayRowView, SceneInlayView, SceneMapGridView, SceneMapObjectView,
    SceneMapResourceView, ScenePlayerView, ScenePortalView, SceneQuickItemView, SceneRecycleView,
    SceneRefineView, SceneSkillView, SceneUpgradeView, SceneView,
};
pub use session::project_app;

/// The item icon id a visual names (shared by the bag and the scene).
pub(crate) fn item_icon_id(visual: &str) -> String {
    items::icon_id(visual)
}
pub use social::project_social;
pub use social_model::{
    GuildView, PersonRowView, SocialView, TeamView, TradeSideView, TradeView,
};
pub use sheet::{project_sheet, project_sheet_localized};
pub use tasks::{project_tasks, TaskLogView};

#[cfg(test)]
mod tests;
