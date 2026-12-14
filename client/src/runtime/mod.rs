//! Client runtime: inboxes and shared state between platform adapters and
//! the Bevy schedule.

pub(crate) mod asset_loading;
pub(crate) mod crash_report;
pub(crate) mod frame_cap;
mod guild_capabilities;
pub(crate) mod inbox;
pub(crate) mod latency;
pub(crate) mod locale_pref;
pub(crate) mod options_pref;
pub(crate) mod reconnect;
pub(crate) mod resource_probe;
pub(crate) mod screen_mode;
pub(crate) mod send_gate;
pub(crate) mod window_idle;

pub(crate) use guild_capabilities::expire_guild_capabilities_at;
