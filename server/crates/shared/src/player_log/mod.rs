//! Per-character 日志: the newest 1,000 player events (kills, drops, items,
//! 强化, trades, quests, level-ups, deaths, gold, 挂机 start/stop).
//!
//! The ring buffer is versioned durable storage inside the player save
//! ([`PlayerEventLog`], schema 1, unknown versions fail closed). The network
//! sees only `player_log.fbs` frames built by [`codec`].
pub mod codec;
mod log;
mod model;
mod text;

pub use log::{PlayerEventLog, PlayerLogPage, CAPACITY, PAGE_DEFAULT, PAGE_MAX, SCHEMA_VERSION};
pub use model::{
    stop_reason_code, PlayerLogCategory, PlayerLogEntry, PlayerLogKind, CURRENCY_GOLD,
    CURRENCY_ITEM_GOLD, KILLER_MONSTER, KILLER_PLAYER,
};

#[cfg(test)]
mod tests;
