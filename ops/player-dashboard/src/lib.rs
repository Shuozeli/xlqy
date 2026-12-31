//! Read-only player activity dashboard for the game server.
//!
//! * `collect` follows the server's journal and polls the save over SSH.
//! * `event_log` copies the characters' 日志 from beside the save.
//! * `feedback` reads what players reported and holds it in memory.
//! * `store` keeps the history in a local SQLite file.
//! * `activity` turns log lines into sessions and figures.
//! * `logbook` reads the 日志: lines, what players are doing, tallies.
//! * `report` encodes one FlatBuffers `Report` (`schema/ops/player_dashboard.fbs`).
//! * `web` serves the React page and `/api/report` (binary, never JSON).

pub mod act;
pub mod activity;
pub mod collect;
pub mod event_log;
pub mod feedback;
pub mod logbook;
pub mod report;
pub mod store;
pub mod web;

#[allow(clippy::all, dead_code, unused_imports, non_snake_case, non_camel_case_types)]
pub mod fbs {
    include!(concat!(env!("OUT_DIR"), "/player_dashboard_generated.rs"));
}
