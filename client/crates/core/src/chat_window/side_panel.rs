//! Renderer-neutral, zero-dependency projection and action model for the 3.0.8
//! external side-by-side 「聊天 + 系统」 DOM panel (Option A, desktop + web).
//!
//! `xlqy_core::chat_window` remains the single source of truth: the WASM shell
//! pushes a lightweight snapshot when chat/system state changes and drains DOM
//! user interactions back into standard [`crate::UiEvent`]s.

use std::fmt::Write as _;

use super::{
    body_parts, kind_label, line_parts, log_entries, unread_marks, ChatTab, LinePart,
    SystemFilterPreset, HIDEABLE_KINDS,
};
use crate::event::{ChatChannel, ChatFocus, UiEvent};
use crate::v3_ui::UiChatCoord;
use crate::world::SystemLineKind;
use crate::{ChatLine, UiModel, WorldSnapshot};

const MAX_SIDE_LINES: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SideChatPart {
    Text { t: String },
    Name { n: String },
    Shown { t: String, tip: String },
    Mention { t: String },
    Place { t: String, map: String, x: i32, y: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideChatLine {
    pub serial: u64,
    pub channel: u8,
    pub parts: Vec<SideChatPart>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideSystemLine {
    pub serial: u64,
    pub kind: &'static str,
    pub parts: Vec<SideChatPart>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideSystemFilter {
    pub id: &'static str,
    pub label: &'static str,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideChatSnapshot {
    pub in_world: bool,
    pub tab: &'static str,
    pub channel: &'static str,
    pub target: String,
    pub draft: String,
    pub draft_rev: u32,
    pub unread: usize,
    pub system_short: bool,
    pub system_preset: &'static str,
    pub system_filters: Vec<SideSystemFilter>,
    pub chat_lines: Vec<SideChatLine>,
    pub system_lines: Vec<SideSystemLine>,
}

pub fn tab_id(tab: ChatTab) -> &'static str {
    match tab {
        ChatTab::Overview => "overview",
        ChatTab::World => "world",
        ChatTab::Map => "map",
        ChatTab::Near => "near",
        ChatTab::Team => "team",
        ChatTab::Guild => "guild",
        ChatTab::Private => "private",
        ChatTab::Loot => "loot",
        ChatTab::System => "system",
    }
}

pub fn parse_tab_id(id: &str) -> Option<ChatTab> {
    Some(match id {
        "overview" => ChatTab::Overview,
        "world" => ChatTab::World,
        "map" => ChatTab::Map,
        "near" => ChatTab::Near,
        "team" => ChatTab::Team,
        "guild" => ChatTab::Guild,
        "private" => ChatTab::Private,
        "loot" => ChatTab::Loot,
        "system" => ChatTab::System,
        _ => return None,
    })
}

pub fn channel_id(ch: ChatChannel) -> &'static str {
    match ch {
        ChatChannel::World => "world",
        ChatChannel::Map => "map",
        ChatChannel::Near => "near",
        ChatChannel::Team => "team",
        ChatChannel::Guild => "guild",
        ChatChannel::Private => "private",
    }
}

pub fn parse_channel_id(id: &str) -> Option<ChatChannel> {
    Some(match id {
        "world" => ChatChannel::World,
        "map" => ChatChannel::Map,
        "near" => ChatChannel::Near,
        "team" => ChatChannel::Team,
        "guild" => ChatChannel::Guild,
        "private" => ChatChannel::Private,
        _ => return None,
    })
}

pub fn system_kind_id(kind: SystemLineKind) -> &'static str {
    match kind {
        SystemLineKind::Other => "other",
        SystemLineKind::Announcement => "announcement",
        SystemLineKind::Refusal => "refusal",
        SystemLineKind::Loot => "loot",
        SystemLineKind::Gain => "gain",
        SystemLineKind::Assistant => "assistant",
        SystemLineKind::Social => "social",
        SystemLineKind::Celebration => "celebration",
    }
}

pub fn parse_system_kind_id(id: &str) -> Option<SystemLineKind> {
    Some(match id {
        "other" => SystemLineKind::Other,
        "announcement" => SystemLineKind::Announcement,
        "refusal" => SystemLineKind::Refusal,
        "loot" => SystemLineKind::Loot,
        "gain" => SystemLineKind::Gain,
        "assistant" => SystemLineKind::Assistant,
        "social" => SystemLineKind::Social,
        "celebration" => SystemLineKind::Celebration,
        _ => return None,
    })
}

fn push_wire_field(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
}

fn push_wire_parts(out: &mut String, parts: &[SideChatPart]) {
    for part in parts {
        match part {
            SideChatPart::Text { t } => {
                out.push_str("P\ttext\t");
                push_wire_field(out, t);
                out.push('\n');
            }
            SideChatPart::Name { n } => {
                out.push_str("P\tname\t");
                push_wire_field(out, n);
                out.push('\n');
            }
            SideChatPart::Shown { t, tip } => {
                out.push_str("P\tshown\t");
                push_wire_field(out, t);
                out.push('\t');
                push_wire_field(out, tip);
                out.push('\n');
            }
            SideChatPart::Mention { t } => {
                out.push_str("P\tmention\t");
                push_wire_field(out, t);
                out.push('\n');
            }
            SideChatPart::Place { t, map, x, y } => {
                out.push_str("P\tplace\t");
                push_wire_field(out, t);
                out.push('\t');
                push_wire_field(out, map);
                let _ = writeln!(out, "\t{x}\t{y}");
            }
        }
    }
}

fn convert_parts(line: &ChatLine, parts: Vec<LinePart>) -> Vec<SideChatPart> {
    parts
        .into_iter()
        .map(|part| match part {
            LinePart::Text(t) => SideChatPart::Text { t },
            LinePart::Name(n) => SideChatPart::Name { n },
            LinePart::Shown(t) => SideChatPart::Shown {
                tip: line
                    .shown
                    .as_ref()
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| t.clone()),
                t,
            },
            LinePart::Mention(t) => SideChatPart::Mention { t },
            LinePart::Place(coord) => SideChatPart::Place {
                t: LinePart::Place(coord.clone()).label(),
                map: coord.map_name,
                x: coord.x,
                y: coord.y,
            },
        })
        .collect()
}

impl SideChatSnapshot {
    /// Tab-delimited wire format for `window.xlqySideChat.pushState` (no JSON
    /// anywhere in the client bundle, keeping `no-json-gate` strictly green).
    pub fn to_wire_lines(&self) -> String {
        let mut out = String::with_capacity(512);
        let _ = write!(
            out,
            "H\t{}\t{}\t{}\t",
            u8::from(self.in_world),
            self.tab,
            self.channel
        );
        push_wire_field(&mut out, &self.target);
        let _ = writeln!(out, "\t{}\t{}\t{}", self.unread, u8::from(self.system_short), self.system_preset);
        let _ = write!(out, "D\t{}\t", self.draft_rev);
        push_wire_field(&mut out, &self.draft);
        out.push('\n');
        for f in &self.system_filters {
            let _ = write!(out, "F\t{}\t", f.id);
            push_wire_field(&mut out, f.label);
            let _ = writeln!(out, "\t{}", u8::from(f.enabled));
        }
        for line in &self.chat_lines {
            let _ = writeln!(out, "C\t{}\t{}", line.serial, line.channel);
            push_wire_parts(&mut out, &line.parts);
        }
        for line in &self.system_lines {
            let _ = writeln!(out, "S\t{}\t{}", line.serial, line.kind);
            push_wire_parts(&mut out, &line.parts);
        }
        out
    }
}

/// Project the current chat & system box state from the single source of truth
/// (`UiModel::chat_window` + `WorldSnapshot::chat_log`).
pub fn project_side_chat(
    model: &UiModel,
    world: &WorldSnapshot,
    in_world: bool,
) -> SideChatSnapshot {
    let me = &world.char.name;
    let is_overview = model.chat_window.tab == ChatTab::Overview;
    let entries: Vec<_> = log_entries(model, world)
        .into_iter()
        .filter_map(|entry| match entry {
            super::ListedLine::Line { line, .. } => {
                // External side panel has a dedicated bottom 「系统消息」 pane,
                // so keep regular system lines out of the top 「综合」 tab.
                if is_overview && line.channel == crate::chat_route::chat_channel::SYSTEM {
                    None
                } else {
                    Some(line)
                }
            }
            super::ListedLine::Day(_) => None,
        })
        .take(MAX_SIDE_LINES)
        .collect();
    let chat_lines = entries
        .into_iter()
        .rev()
        .map(|line| SideChatLine {
            serial: line.serial,
            channel: line.channel,
            parts: convert_parts(line, line_parts(line, me)),
        })
        .collect();

    let sys_box = &model.chat_window.system_box;
    let all_sys: Vec<_> = world
        .chat_log
        .iter()
        .filter(|line| line.channel == crate::chat_route::chat_channel::SYSTEM && sys_box.shows(line))
        .collect();
    let skip_sys = all_sys.len().saturating_sub(MAX_SIDE_LINES);
    let system_lines = all_sys
        .into_iter()
        .skip(skip_sys)
        .map(|line| SideSystemLine {
            serial: line.serial,
            kind: system_kind_id(line.kind()),
            parts: convert_parts(line, body_parts(line, me)),
        })
        .collect();

    let system_filters = HIDEABLE_KINDS
        .into_iter()
        .map(|kind| SideSystemFilter {
            id: system_kind_id(kind),
            label: kind_label(kind),
            enabled: !sys_box.hides(kind),
        })
        .collect();

    SideChatSnapshot {
        in_world,
        tab: tab_id(model.chat_window.tab),
        channel: channel_id(model.chat_channel),
        target: model.chat_target.clone(),
        draft: model.chat_draft.clone(),
        draft_rev: model.chat_window.inserted(),
        unread: unread_marks(model, world),
        system_short: sys_box.is_short(),
        system_preset: sys_box.active_preset().map_or("custom", SystemFilterPreset::id),
        system_filters,
        chat_lines,
        system_lines,
    }
}

/// Typed DOM -> WASM interaction events queued by `client/web/side_chat.js`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SideChatAction {
    SetTab { tab: String },
    SetChannel { channel: String },
    SetTarget { target: String },
    SetDraft { text: String },
    Submit { text: String },
    Focus { focused: bool },
    Place { map: String, x: i32, y: i32 },
    Mention { name: String },
    InsertMyPlace,
    SystemShort,
    SystemPreset { preset: String },
    SystemKind { kind: String },
    SystemClear,
}

impl SideChatAction {
    pub fn into_ui_events(self) -> Vec<UiEvent> {
        match self {
            Self::SetTab { tab } => parse_tab_id(&tab)
                .map(|t| vec![UiEvent::ChatTab(t)])
                .unwrap_or_default(),
            Self::SetChannel { channel } => parse_channel_id(&channel)
                .map(|c| vec![UiEvent::ChatChannel(c)])
                .unwrap_or_default(),
            Self::SetTarget { target } => vec![UiEvent::ChatTargetChanged(target)],
            Self::SetDraft { text } => vec![UiEvent::ChatDraftChanged(text)],
            Self::Submit { text } => {
                if text.trim().is_empty() {
                    Vec::new()
                } else {
                    vec![UiEvent::ChatSubmit(text)]
                }
            }
            Self::Focus { focused } => vec![UiEvent::ChatFocus(if focused {
                ChatFocus::Popup
            } else {
                ChatFocus::None
            })],
            Self::Place { map, x, y } => vec![UiEvent::ChatPlace(UiChatCoord {
                map_name: map,
                x,
                y,
            })],
            Self::Mention { name } => vec![UiEvent::ChatMention(name)],
            Self::InsertMyPlace => vec![UiEvent::ChatInsertMyPlace],
            Self::SystemShort => vec![UiEvent::SystemBoxShort],
            Self::SystemPreset { preset } => SystemFilterPreset::parse_id(&preset)
                .map(|p| vec![UiEvent::SystemBoxPreset(p)])
                .unwrap_or_default(),
            Self::SystemKind { kind } => parse_system_kind_id(&kind)
                .map(|k| vec![UiEvent::SystemBoxKind(k)])
                .unwrap_or_default(),
            Self::SystemClear => vec![UiEvent::SystemBoxClear],
        }
    }
}

#[cfg(test)]
#[path = "side_panel_tests.rs"]
mod tests;
