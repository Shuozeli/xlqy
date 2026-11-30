//! 日志 view: the entries of the current filter, newest first, with the
//! item icon of item entries.

use xlqy_core::player_log::{LogCategory, LogEntry, PlayerLog};
use xlqy_core::world::WorldSnapshot;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// Wire `PlayerLogKind` values whose subject is an item (拾取 … 装备升级).
const ITEM_KINDS: std::ops::RangeInclusive<u8> = 2..=10;

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct LogEntryView {
    /// Server sequence (low 32 bits; a stable list key).
    pub seq: u32,
    /// Unix seconds of the event.
    pub at_secs: u32,
    pub category: String,
    pub text: String,
    /// Item icon (`/icons/i/<id>.png`); empty when none.
    pub icon_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct LogView {
    /// Wire value of the active filter (index into `filters`).
    pub filter: u32,
    /// Filter chip labels by wire value (全部, 战斗, …).
    pub filters: Vec<String>,
    pub entries: Vec<LogEntryView>,
    pub has_more: bool,
    pub loading: bool,
}

fn icon(entry: &LogEntry, world: &WorldSnapshot) -> String {
    if !ITEM_KINDS.contains(&entry.kind) {
        return String::new();
    }
    world
        .item_defs
        .iter()
        .find(|def| def.name == entry.subject)
        .map_or_else(String::new, |def| {
            super::items::icon_id(&def.visual_asset_id)
        })
}

pub fn project_log(log: &PlayerLog, world: &WorldSnapshot) -> LogView {
    LogView {
        filter: u32::from(log.filter().wire_value()),
        filters: LogCategory::FILTERS
            .iter()
            .map(|category| category.label().to_owned())
            .collect(),
        entries: log
            .entries()
            .iter()
            .map(|entry| LogEntryView {
                seq: entry.seq as u32,
                at_secs: u32::try_from(entry.at_unix_ms / 1_000).unwrap_or(u32::MAX),
                category: entry.category.label().to_owned(),
                text: entry.text.clone(),
                icon_id: icon(entry, world),
            })
            .collect(),
        has_more: log.has_more(),
        loading: log.loading(),
    }
}
