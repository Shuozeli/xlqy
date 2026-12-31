//! The chat page (`docs/design/chat-window.md`): the desktop's chat window
//! with the phone's own layout. Tabs, private talks, places, shown items and
//! the seven days of talk are the shared `xlqy_core::chat_window`; here they
//! become a section of the snapshot and the page's verbs become its events.

use std::hash::{Hash, Hasher};

use serde_json::{json, Value};
use xlqy_core::chat_window::{
    kind_label, line_parts, log_entries, mention_choices, place_label, private_talks, tab_of,
    ChatTab, LinePart, ListedLine, Moment, SystemFilterPreset, HIDEABLE_KINDS, LISTED_KINDS,
};
use xlqy_core::v3_ui::UiChatCoord;
use xlqy_core::{ChatLine, SlotRef, UiEvent, UiModel, WorldSnapshot};

use crate::mobile_commands_impl::MobileCmd;
use crate::{details_projection, hud_projection, social_commands};

/// The page draws a button per line, so it gets this many at a time.
const PAGE: usize = 80;

/// What the page itself remembers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChatPage {
    /// How many lines are shown; 更早的 adds a page.
    limit: usize,
}

impl Default for ChatPage {
    fn default() -> Self {
        Self { limit: PAGE }
    }
}

/// The phone's names for the tabs: a channel's own number, -1 for 综合, then
/// 系统 and 掉落.
fn tab_from(id: i32) -> Option<ChatTab> {
    ChatTab::ALL.get(usize::try_from(id + 1).ok()?).copied()
}

fn tab_id(tab: ChatTab) -> i32 {
    ChatTab::ALL.iter().position(|known| *known == tab).map_or(-1, |at| at as i32 - 1)
}

impl ChatPage {
    /// The events of one command of the page; `None` for a foreign one.
    pub(crate) fn events(&mut self, cmd: &MobileCmd, world: &WorldSnapshot) -> Option<Vec<UiEvent>> {
        let event = match cmd.verb.as_str() {
            "chat_tab" => {
                *self = Self::default();
                UiEvent::ChatTab(tab_from(cmd.a)?)
            }
            "chat_partner" => {
                *self = Self::default();
                let name = cmd.arg.trim();
                UiEvent::ChatPartner((!name.is_empty()).then(|| name.to_owned()))
            }
            "chat_older" => {
                self.limit += PAGE;
                return Some(Vec::new());
            }
            "chat_search" => {
                *self = Self::default();
                UiEvent::ChatSearch(cmd.arg.clone())
            }
            "chat_people" => UiEvent::ChatPeople,
            // Which kind of system line the 系统 tab lists, -1 for all.
            "chat_kind" => {
                *self = Self::default();
                UiEvent::ChatOnlyKind(kind_from(&LISTED_KINDS, cmd.a))
            }
            "chat_box_kind" => UiEvent::SystemBoxKind(kind_from(&HIDEABLE_KINDS, cmd.a)?),
            "chat_box_short" => UiEvent::SystemBoxShort,
            "chat_box_preset" => UiEvent::SystemBoxPreset(SystemFilterPreset::from_index(cmd.a)?),
            "chat_box_clear" => UiEvent::SystemBoxClear,
            "chat_channel" => {
                let channel = social_commands::channel_of(cmd.a)?;
                UiEvent::ChatChannel(channel)
            }
            "chat_loot" => UiEvent::ChatLootInOverview,
            "chat_text_size" => UiEvent::ChatNextTextSize,
            // What stands in the box, so that something can be put into it.
            "chat_draft" => UiEvent::ChatDraftChanged(cmd.arg.clone()),
            "chat_insert" => UiEvent::ChatInsertText(cmd.arg.clone()),
            "chat_mention" => UiEvent::ChatMention(cmd.arg.clone()),
            "chat_my_place" => UiEvent::ChatInsertMyPlace,
            "chat_place" => UiEvent::ChatPlace(place_from(&cmd.arg)?),
            "chat_show" => return shown(cmd, world),
            _ => return None,
        };
        Some(vec![event])
    }

    /// Everything [`Self::project`] shows, cheap enough for every frame.
    pub(crate) fn hash(self, world: &WorldSnapshot, model: &UiModel, hasher: &mut impl Hasher) {
        Hash::hash(&self, hasher);
        let window = &model.chat_window;
        tab_id(window.tab).hash(hasher);
        window.partner.hash(hasher);
        (window.loot_in_overview, window.text_size(), window.inserted(), window.folded).hash(hasher);
        window.history.is_empty().hash(hasher);
        world.char.name.hash(hasher);
        world.chat_log.len().hash(hasher);
        // At the line cap the length stands still, the number does not.
        world.chat_log.last().map(|line| line.serial).hash(hasher);
        (model.chat_channel as u8).hash(hasher);
        model.chat_target.hash(hasher);
        model.chat_channel_enabled.hash(hasher);
        model.chat_colors.hash(hasher);
        social_commands::hash_chat_controls(model, hasher);
        mention_choices(model, world).hash(hasher);
        (window.search.as_str(), window.people_open).hash(hasher);
        window.only_kind.map(kind_label).hash(hasher);
        HIDEABLE_KINDS.map(|kind| window.system_box.hides(kind)).hash(hasher);
        if window.people_open {
            for player in xlqy_core::nearby_players(world) {
                (player.name.as_str(), player.level, player.prof.as_str()).hash(hasher);
            }
        }
    }

    /// The `chat` section.
    pub(crate) fn project(self, world: &WorldSnapshot, model: &UiModel) -> Value {
        let me = world.char.name.as_str();
        let window = &model.chat_window;
        // The newest first; the page shows them the other way round.
        let entries = log_entries(model, world);
        let older = entries.len() > self.limit;
        let mut lines: Vec<Value> = entries
            .into_iter()
            .take(self.limit)
            .map(|entry| match entry {
                ListedLine::Line { line, at } => row(line, at.map(clock), world, model),
                ListedLine::Day(day) => json!({ "day": day }),
            })
            .collect();
        lines.reverse();

        let talks = private_talks(&world.chat_log, me, window);
        json!({
            "tab": tab_id(window.tab),
            "tabs": ChatTab::ALL.map(|tab| json!([tab_id(tab), tab.label()])),
            "partner": window.partner,
            "talks": talks.iter().map(|talk| json!([talk.name, talk.unread])).collect::<Vec<_>>(),
            "search": window.search,
            "people": window.people_open.then(|| people(world)),
            "kinds": kinds(model),
            "unread": talks.iter().map(|talk| talk.unread).sum::<usize>(),
            "loot": window.loot_in_overview,
            "textSize": window.text_size(),
            "phrases": xlqy_core::chat_window::phrases(),
            "draft": model.chat_draft,
            "mentions": mention_choices(model, world),
            "inserted": window.inserted(),
            "older": older,
            "channel": model.chat_channel.name(),
            "channelId": model.chat_channel.source_id(),
            "target": model.chat_target,
            "lines": lines,
            "controls": social_commands::chat_controls(model),
            "palette": social_commands::chat_palette(),
        })
    }
}

/// 展示 of something in the bag, worn, or in 3.0's own bag.
fn shown(cmd: &MobileCmd, world: &WorldSnapshot) -> Option<Vec<UiEvent>> {
    let (container, at) = cmd.arg.split_once(':')?;
    let name = match container {
        "piece" => {
            let uid: u64 = at.parse().ok()?;
            crate::runtime::inbox::v3::with_latest(|live| {
                let piece = live?.equips.iter().find(|piece| piece.item_uid == uid)?;
                Some(piece.name.clone())
            })?
        }
        "bag" => xlqy_core::slot_occupant(world, SlotRef::Bag(at.parse().ok()?))?.name,
        "equip" => {
            let slot = xlqy_core::EquipSlot::from_idx(at.parse().ok()?)?;
            xlqy_core::slot_occupant(world, SlotRef::Equip(slot))?.name
        }
        _ => return None,
    };
    Some(vec![UiEvent::ChatShow { place: cmd.arg.clone(), name }])
}

fn clock(at: Moment) -> String {
    format!("{:02}:{:02}", at.minute_of_day / 60, at.minute_of_day % 60)
}

/// A kind of system line by its place in a list the page is given.
fn kind_from(kinds: &[xlqy_core::SystemLineKind], at: i32) -> Option<xlqy_core::SystemLineKind> {
    kinds.get(usize::try_from(at).ok()?).copied()
}

/// The kinds of system line: those the 系统 tab can be narrowed to with the
/// open one, whether the box on the screen is short, and for every kind that
/// box can leave out its name and whether it is shown.
fn kinds(model: &UiModel) -> Value {
    let window = &model.chat_window;
    let only = LISTED_KINDS.iter().position(|kind| Some(*kind) == window.only_kind);
    let preset = window
        .system_box
        .active_preset()
        .and_then(|active| SystemFilterPreset::ALL.iter().position(|p| *p == active));
    json!({
        "only": only.map_or(-1, |at| at as i32),
        "tab": LISTED_KINDS.map(kind_label),
        "short": window.system_box.is_short(),
        "preset": preset.map_or(-1, |at| at as i32),
        "presets": SystemFilterPreset::ALL.map(SystemFilterPreset::label),
        "box": HIDEABLE_KINDS.map(|kind| json!([kind_label(kind), !window.system_box.hides(kind)])),
    })
}

/// 附近的人.
fn people(world: &WorldSnapshot) -> Vec<Value> {
    let me = world.char.name.as_str();
    let others = xlqy_core::nearby_players(world).into_iter().filter(|player| player.name != me);
    others
        .map(|player| json!({ "name": player.name, "level": player.level, "prof": xlqy_core::i18n::display_name(&player.prof) }))
        .collect()
}

fn place_arg(place: &UiChatCoord) -> String {
    format!("{}|{}|{}", place.map_name, place.x, place.y)
}

fn place_from(arg: &str) -> Option<UiChatCoord> {
    let mut parts = arg.split('|');
    Some(UiChatCoord {
        map_name: parts.next()?.to_owned(),
        x: parts.next()?.parse().ok()?,
        y: parts.next()?.parse().ok()?,
    })
}

/// One line: what stands in it, and what can be opened from it.
fn row(line: &ChatLine, time: Option<String>, world: &WorldSnapshot, model: &UiModel) -> Value {
    let me = world.char.name.as_str();
    let mut label = time.map_or_else(String::new, |time| format!("{time} "));
    if let Some(kind) = tab_of(line) {
        label.push_str(&format!("[{}] ", kind.label()));
    }
    let mut links = Vec::new();
    let mut mention = false;
    for part in line_parts(line, me) {
        label.push_str(&part.label());
        match part {
            LinePart::Place(place) => links.push(json!({
                "text": xlqy_core::tr!("去 {}", place_label(&place)),
                "place": place_arg(&place),
            })),
            LinePart::Shown(tag) => {
                let item = line.shown.as_deref();
                if let Some(tooltip) = item.and_then(|item| xlqy_core::item_instance_tooltip(world, item)) {
                    links.push(json!({
                        "text": xlqy_core::tr!("看 {}", tag),
                        "hint": details_projection::item_hint(&tooltip),
                    }));
                }
            }
            LinePart::Mention(_) => mention = true,
            LinePart::Text(_) | LinePart::Name(_) => {}
        }
    }
    json!({
        "label": crate::mobile_snapshot_impl::strip_color_tags(&label),
        "color": hud_projection::line_color(line, model),
        "mention": mention,
        "ch": line.channel,
        "from": line.from,
        "to": line.to,
        "text": crate::mobile_snapshot_impl::strip_color_tags(&line.text),
        "menu": !line.from.is_empty() && line.from != me,
        "links": links,
    })
}

#[cfg(test)]
#[path = "chat_page_tests.rs"]
mod tests;
