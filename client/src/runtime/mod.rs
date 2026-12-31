//! Client runtime: inboxes and shared state between platform adapters and
//! the Bevy schedule.

pub(crate) mod account_service;
pub(crate) mod asset_loading;
pub(crate) mod chat_store;
pub(crate) mod client_facts;
#[cfg(target_arch = "wasm32")]
pub(crate) mod constructors;
pub(crate) mod crash_report;
pub(crate) mod frame_cap;
pub(crate) mod game_window;
pub(crate) mod guide_page;
mod guild_capabilities;
pub(crate) mod inbox;
pub(crate) mod inbound;
pub(crate) mod latency;
pub(crate) mod locale_pref;
pub(crate) mod map_timeline;
pub(crate) mod options_pref;
pub(crate) mod reconnect;
pub(crate) mod resource_probe;
pub(crate) mod screen_mode;
pub(crate) mod send_gate;
pub(crate) mod side_chat;
pub(crate) mod window_idle;

pub(crate) use guild_capabilities::expire_guild_capabilities_at;
