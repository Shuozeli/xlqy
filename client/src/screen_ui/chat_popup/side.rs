//! The tabs on the left: the channels, every private talk under 私聊, and the
//! people around.
use bevy_egui::egui::{self, Align2, CornerRadius};
use xlqy_core::chat_window::{private_talks, ChatTab};
use xlqy_core::{UiEvent, UiModel, WorldSnapshot};
use xlqy_testkit::UiNodeKind;

use super::PARENT;
use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};

const ROW: f32 = 19.0;

enum Opens {
    Tab(ChatTab),
    /// The private lines with everybody.
    Talks,
    Talk(String),
    People,
}

struct Entry {
    id: String,
    label: String,
    indent: f32,
    selected: bool,
    unread: usize,
    opens: Opens,
}

fn entries(world: &WorldSnapshot, model: &UiModel) -> Vec<Entry> {
    let window = &model.chat_window;
    let open = (!window.people_open).then_some(window.tab);
    let mut entries = Vec::new();
    for (index, tab) in ChatTab::ALL.into_iter().enumerate() {
        let label = tab.label().to_owned();
        let id = format!("chat.popup.tab.{index}");
        if tab != ChatTab::Private {
            entries.push(Entry {
                id,
                label,
                indent: 0.0,
                selected: open == Some(tab),
                unread: 0,
                opens: Opens::Tab(tab),
            });
            continue;
        }
        let talks = private_talks(&world.chat_log, &world.char.name, window);
        let partner = window.partner.as_deref().filter(|_| open == Some(tab));
        entries.push(Entry {
            id,
            label,
            indent: 0.0,
            selected: open == Some(tab) && partner.is_none(),
            unread: talks.iter().map(|talk| talk.unread).sum(),
            opens: Opens::Talks,
        });
        // Somebody nothing was said to yet.
        let new = window.partner.as_deref().filter(|name| talks.iter().all(|talk| talk.name != *name));
        let named = new.map(|name| (name, 0)).into_iter();
        let named = named.chain(talks.iter().map(|talk| (talk.name.as_str(), talk.unread)));
        entries.extend(named.enumerate().map(|(index, (name, unread))| Entry {
            id: format!("chat.popup.talk.{index}"),
            label: name.to_owned(),
            indent: 10.0,
            selected: partner == Some(name),
            unread,
            opens: Opens::Talk(name.to_owned()),
        }));
    }
    entries.push(Entry {
        id: "chat.popup.people".into(),
        label: xlqy_core::tr!("附近的人").into(),
        indent: 0.0,
        selected: window.people_open,
        unread: 0,
        opens: Opens::People,
    });
    entries
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, world: &WorldSnapshot, model: &UiModel, source: SourceRect) {
    let area = frame.rect(source.0, source.1, source.2, source.3);
    let entries = entries(world, model);
    let shown = (source.3 / ROW) as usize;
    let offset = super::list_offset(ui, "chat.popup.side", area, entries.len(), shown);
    for (row, entry) in entries.iter().skip(offset).take(shown).enumerate() {
        draw_entry(ui, frame, entry, (source.0, source.1 + row as f32 * ROW, source.2, ROW - 1.0));
    }
    // There are more above or below.
    let more = theme::GOLD_TITLE;
    let middle = area.center().x;
    let s = frame.plane.scale;
    if offset > 0 {
        ui.painter().line_segment(
            [egui::pos2(middle - 8.0 * s, area.top()), egui::pos2(middle + 8.0 * s, area.top())],
            (1.5, more),
        );
    }
    if offset + shown < entries.len() {
        let y = area.top() + shown as f32 * ROW * s;
        ui.painter()
            .line_segment([egui::pos2(middle - 8.0 * s, y), egui::pos2(middle + 8.0 * s, y)], (1.5, more));
    }
}

fn draw_entry(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, entry: &Entry, source: SourceRect) {
    let s = frame.plane.scale;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, &entry.id, rect);
    let (fill, ink) = match (entry.selected, response.hovered()) {
        (true, _) => (theme::THUMB_BG, theme::GOLD_TITLE),
        (false, true) => (theme::HUD_GLASS_HOVER, theme::LABEL),
        (false, false) => (egui::Color32::TRANSPARENT, theme::LABEL_2),
    };
    ui.painter().rect_filled(rect, CornerRadius::same((5.0 * s) as u8), fill);
    let marked = if entry.unread > 0 { 18.0 } else { 0.0 };
    let text = (
        source.0 + 8.0 + entry.indent,
        source.1,
        source.2 - 12.0 - entry.indent - marked,
        source.3,
    );
    glass::text(ui, frame, text, (&entry.label, 10.5, ink), Align2::LEFT_CENTER);
    if entry.unread > 0 {
        let centre = egui::pos2(rect.right() - 10.0 * s, rect.center().y);
        theme::paint_badge(ui.painter(), centre, entry.unread.min(99) as u8, s);
    }
    if response.clicked() {
        match &entry.opens {
            Opens::Tab(tab) => frame.events.push(UiEvent::ChatTab(*tab)),
            Opens::Talks => frame.events.push(UiEvent::ChatPartner(None)),
            Opens::Talk(name) => super::talk_to(frame, name),
            Opens::People => frame.events.push(UiEvent::ChatPeople),
        }
    }
    let mut paint = vec![glass::text_trace(&entry.label, "chat.popup.tab", 10.5, ink)];
    if entry.unread > 0 {
        paint.push(glass::text_trace(&entry.unread.to_string(), "chat.popup.unread", 7.8, theme::LABEL));
    }
    frame.record(&entry.id, PARENT, UiNodeKind::Button, source, paint, Some("typed_ui_event"));
}
