//! In-world gameplay of the text client: navigation (前往/停止), items,
//! warehouse, shops, NPC dialogue and 挂机. Every rule comes from the shared
//! crates (`xlqy_core::navigation`, `xlqy_app` commands, `xlqy_wire`
//! encoders); this module only routes typed events and server frames.

mod afk;
mod assistant_config;
mod assistant_pages;
mod celebration;
mod commands;
mod dialogue;
mod equipment;
mod extras;
mod hero;
mod inventory;
mod items;
mod log;
mod map_guide;
mod mailbox;
mod map_files;
mod model;
mod navigation;
mod portals;
mod receive;
mod routes;
mod scene_state;
mod social;
mod task_marks;
mod welfare;

pub use afk::{AfkIntent, AfkState};
pub use assistant_config::{AssistantConfigAction, MEDICINE_RESOURCES};
pub use assistant_pages::{
    AssistantPageEdit, CHAT_CHANNELS, EFFICIENCY_INTERVALS, ESCAPE_COLORS, filter_groups,
    MEDITATION_RESOURCES,
};
pub use celebration::CelebrationState;
pub use dialogue::DialogueAction;
pub use equipment::EquipmentAction;
pub use extras::RankingState;
pub(crate) use equipment::other_upgrade_mode;
pub(crate) use hero::{quick_bar_refusal, tap_action};
pub use hero::{
    HeroNotice, HeroState, MotionOwner, NoticeKind, PressOutcome, PressResult, CAST_SWING_HOLD_MS,
    HERO_NOTICE_LIMIT, HERO_PATH_REQUEST_BASE, QUICK_SLOTS,
};
pub use inventory::STATS;
pub use items::{ItemAction, BAG_SLOTS, STORE_SLOTS};
pub use log::LogAction;
pub use mailbox::{mail_id_from_js, MailboxState};
pub use map_files::{map_asset_path, map_bg_asset_path, map_fbs_asset_path};
pub use model::{GameState, Panel, NOTICE_LIMIT};
pub use navigation::{navigation_text, NavTarget, PORTAL_ENTRY_GRACE_MS};
pub use portals::portal_graph;
pub use social::{GuildAction, SocialAction, TradeAction, TRADE_SLOTS};
pub use routes::{BrowsedMap, CrossMapRoute};
pub use scene_state::{FxEvent, SceneState, FX_LIMIT};
pub use welfare::{WelfareIntent, WelfareState};

#[cfg(test)]
mod tests;
