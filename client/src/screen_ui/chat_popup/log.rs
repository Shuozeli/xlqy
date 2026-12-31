//! The list of lines: the newest at the bottom, every day under its date.
use std::hash::{Hash, Hasher};

use bevy_egui::egui::{self, Align2, Color32};
use xlqy_core::chat_window::{
    kind_color_rgb, kind_label, line_parts, log_entries, tab_of, ChatTab, ListedLine, LogScroll,
    SystemFilterPreset, LISTED_KINDS,
};
use xlqy_core::{ChatLine, SystemLineKind, UiEvent, UiModel, WorldSnapshot};
use xlqy_testkit::UiNodeKind;

use super::PARENT;
use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::hud::chat::chat_color;
use crate::screen_ui::hud::chat::line_layout::{lay_out, LaidLine, LineStyle};

const BAR: f32 = 6.0;
/// Rows per notch of the mouse wheel.
const WHEEL_ROWS: usize = 3;
const GM: Color32 = Color32::from_rgb(233, 113, 33);
/// The colour the small window gives system lines.
const SYSTEM_COLOR: u8 = 4;
/// How far the open list is scrolled, and up to where it was seen.
#[derive(Clone, Default)]
struct Reading {
    /// Which tab, talk and search it is.
    list: u64,
    scroll: LogScroll,
    newest: u64,
    /// Lines that came in below while something older was read.
    unseen: usize,
}

fn list_of(model: &UiModel) -> u64 {
    let window = &model.chat_window;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ChatTab::ALL.iter().position(|tab| *tab == window.tab).hash(&mut hasher);
    window.partner.hash(&mut hasher);
    window.search.hash(&mut hasher);
    window.only_kind.map(|kind| kind as u8).hash(&mut hasher);
    hasher.finish()
}

fn serial(entry: &ListedLine<'_>) -> Option<u64> {
    match entry {
        ListedLine::Line { line, .. } => Some(line.serial),
        ListedLine::Day(_) => None,
    }
}

impl Reading {
    /// Takes the new lines in; what is being read stands still.
    fn follow(&mut self, list: u64, entries: &[ListedLine<'_>]) {
        let newest = entries.iter().find_map(serial).unwrap_or(0);
        if self.list != list || newest < self.newest {
            *self = Self {
                list,
                newest,
                ..Self::default()
            };
            return;
        }
        if newest > self.newest {
            let known = |entry: &ListedLine<'_>| serial(entry).is_some_and(|serial| serial <= self.newest);
            let added = entries.iter().position(known).unwrap_or(entries.len());
            self.scroll.keep_reading(added);
            self.unseen += entries[..added].iter().filter(|entry| serial(entry).is_some()).count();
            self.newest = newest;
        }
        if self.scroll.is_at_end() {
            self.unseen = 0;
        }
    }
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, world: &WorldSnapshot, model: &UiModel, source: SourceRect) {
    let window = &model.chat_window;
    let chips = if window.narrows_kinds() {
        draw_kinds(ui, frame, model, source)
    } else if window.tab == ChatTab::Loot {
        draw_loot_choice(ui, frame, window.loot_in_overview, source)
    } else {
        0.0
    };
    let source = (source.0, source.1 + chips, source.2, source.3 - chips);
    let entries = log_entries(model, world);
    if entries.is_empty() {
        let empty = if model.chat_window.search.trim().is_empty() {
            xlqy_core::tr!("还没有消息")
        } else {
            xlqy_core::tr!("没有找到")
        };
        glass::text(ui, frame, source, (empty, 11.0, theme::LABEL_3), Align2::CENTER_CENTER);
        return;
    }
    let s = frame.plane.scale;
    let size = f32::from(model.chat_window.text_size());
    let style = LineStyle {
        font: glass::font(frame, size),
        row: (size + 4.0) * s,
        width: (source.2 - BAR - 6.0) * s,
        scale: s,
    };
    let me = world.char.name.as_str();
    let painter = ui.painter().clone();
    let lay = |entry: &ListedLine<'_>| match entry {
        ListedLine::Line { line, at } => Some(lay_out_line(&painter, &style, line, *at, me, model)),
        ListedLine::Day(_) => None,
    };
    let height = |index: usize| entries.get(index).and_then(lay).map_or(1, |laid| laid.rows());

    let area = frame.rect(source.0, source.1, source.2, source.3);
    let view = ((area.height() / style.row) as usize).max(1);
    let state = egui::Id::new("chat.popup.reading");
    let mut reading = ui.data(|data| data.get_temp::<Reading>(state)).unwrap_or_default();
    reading.follow(list_of(model), &entries);
    let notches = super::wheel(ui, area);
    if notches > 0.0 {
        reading.scroll.up(WHEEL_ROWS, entries.len(), height);
    } else if notches < 0.0 {
        reading.scroll.down(WHEEL_ROWS, height);
    }
    let mut furthest = LogScroll {
        entries: entries.len(),
        rows: 0,
    };
    furthest.limit(view, entries.len(), height);
    if furthest.entries > 0 || furthest.rows > 0 {
        let bar = (source.0 + source.2 - BAR, source.1, BAR, source.3);
        if let Some(entry) = drag_bar(ui, frame, bar, reading.scroll.entries, furthest.entries) {
            reading.scroll = LogScroll { entries: entry, rows: 0 };
        }
    }
    reading.scroll.limit(view, entries.len(), height);

    let clip = area.intersect(ui.clip_rect());
    let mut bottom = area.bottom() + reading.scroll.rows as f32 * style.row;
    for (index, entry) in entries.iter().enumerate().skip(reading.scroll.entries) {
        if bottom <= area.top() {
            break;
        }
        let laid = lay(entry);
        let top = bottom - laid.as_ref().map_or(1, LaidLine::rows) as f32 * style.row;
        match (entry, laid) {
            (ListedLine::Line { line, .. }, Some(laid)) => {
                draw_line(ui, frame, world, line, &laid, index, egui::pos2(area.left(), top), clip);
            }
            (ListedLine::Day(day), _) => draw_day(ui, frame, day, (area, top, style.row), index),
            _ => {}
        }
        bottom = top;
    }
    if !reading.scroll.is_at_end() {
        let new = reading.unseen > 0;
        let label = if new {
            xlqy_core::tr!("有新消息")
        } else {
            xlqy_core::tr!("回到最新")
        };
        let place = (source.0 + source.2 * 0.5 - 42.0, source.1 + source.3 - 22.0, 84.0, 18.0);
        if super::input::button(ui, frame, "chat.popup.newest", place, label, new) {
            reading.scroll = LogScroll::default();
            reading.unseen = 0;
        }
    }
    ui.data_mut(|data| data.insert_temp(state, reading));
}

fn lay_out_line(
    painter: &egui::Painter,
    style: &LineStyle,
    line: &ChatLine,
    at: Option<xlqy_core::chat_window::Moment>,
    me: &str,
    model: &UiModel,
) -> LaidLine {
    let time = at
        .map(|at| format!("{:02}:{:02} ", at.minute_of_day / 60, at.minute_of_day % 60))
        .unwrap_or_default();
    let tab = tab_of(line).unwrap_or_default();
    let channel = match (tab, line.kind()) {
        (ChatTab::System, SystemLineKind::Other) => tab.label(),
        (ChatTab::System, kind) => kind_label(kind),
        _ => tab.label(),
    };
    let channel = format!("[{channel}] ");
    let color = match line.channel {
        xlqy_core::chat_channel::GM => GM,
        xlqy_core::chat_channel::SYSTEM => {
            let (r, g, b) = kind_color_rgb(line.kind());
            Color32::from_rgb(r, g, b)
        }
        channel => chat_color(model.chat_colors.get(usize::from(channel)).copied().unwrap_or(SYSTEM_COLOR)),
    };
    let head = [(time.as_str(), theme::LABEL_3), (channel.as_str(), theme::LABEL_2)];
    lay_out(painter, style, &head, line_parts(line, me), color)
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    line: &ChatLine,
    laid: &LaidLine,
    index: usize,
    origin: egui::Pos2,
    clip: egui::Rect,
) {
    let id = format!("chat.popup.line.{index}");
    ui.painter()
        .with_clip_rect(clip)
        .galley(origin, laid.galley.clone(), Color32::WHITE);
    let source = frame.plane.source_rect(egui::Rect::from_min_size(origin, laid.galley.size()));
    let paint = vec![glass::text_trace(&laid.galley.job.text, "chat.popup.line", 12.0, theme::LABEL)];
    frame.record(&id, PARENT, UiNodeKind::Text, source, paint, None);
    laid.draw_links(ui, frame, world, Some(line), (&id, PARENT), origin, clip);
}

fn draw_day(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, day: &str, (area, top, row): (egui::Rect, f32, f32), index: usize) {
    let painter = ui.painter().with_clip_rect(area);
    let centre = egui::pos2(area.center().x, top + row * 0.5);
    let text = painter.text(centre, Align2::CENTER_CENTER, day, glass::font(frame, 9.5), theme::LABEL_3);
    let gap = 8.0 * frame.plane.scale;
    for (from, to) in [
        (area.left() + gap, text.left() - gap),
        (text.right() + gap, area.right() - gap * 2.0),
    ] {
        painter.line_segment([egui::pos2(from, centre.y), egui::pos2(to, centre.y)], (0.85, theme::SEPARATOR));
    }
    let source = frame.plane.source_rect(egui::Rect::from_min_size(
        egui::pos2(area.left(), top),
        egui::vec2(area.width(), row),
    ));
    let paint = vec![glass::text_trace(day, "chat.popup.day", 9.5, theme::LABEL_3)];
    frame.record(format!("chat.popup.day.{index}"), PARENT, UiNodeKind::Text, source, paint, None);
}

/// The scroll bar, the newest entry below; the entry it was dragged to.
fn drag_bar(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, source: SourceRect, entry: usize, furthest: usize) -> Option<usize> {
    let track = frame.rect(source.0, source.1, source.2, source.3);
    let response = ui.interact(track, egui::Id::new("chat.popup.bar"), egui::Sense::click_and_drag());
    frame.record(
        "chat.popup.bar",
        PARENT,
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_drag_event"),
    );
    ui.painter().rect_filled(track, track.width() * 0.5, theme::WELL_BG);
    let thumb = 26.0 * frame.plane.scale;
    let travel = (track.height() - thumb).max(1.0);
    let held = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked());
    let target = held.map(|at| {
        let up = (track.bottom() - thumb * 0.5 - at.y) / travel;
        (up.clamp(0.0, 1.0) * furthest as f32).round() as usize
    });
    let up = target.unwrap_or(entry) as f32 / furthest.max(1) as f32;
    let bottom = track.bottom() - up.min(1.0) * travel;
    let place = egui::Rect::from_min_max(egui::pos2(track.left(), bottom - thumb), egui::pos2(track.right(), bottom));
    let ink = if response.hovered() || response.dragged() {
        theme::GOLD_TITLE
    } else {
        theme::GLASS_EDGE
    };
    ui.painter().rect_filled(place, track.width() * 0.5, ink);
    target
}

/// Whether 综合 lists what was picked up too; the height it takes.
fn draw_loot_choice(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, on: bool, source: SourceRect) -> f32 {
    let label = xlqy_core::tr!("也放进「综合」");
    let place = (source.0, source.1, 92.0, 17.0);
    if super::input::button(ui, frame, "chat.popup.loot-in-overview", place, label, on) {
        frame.events.push(UiEvent::ChatLootInOverview);
    }
    22.0
}

/// The kinds of system line to choose one from, plus quick HUD filter presets; the height they take.
fn draw_kinds(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, model: &UiModel, source: SourceRect) -> f32 {
    const HEIGHT: f32 = 17.0;
    let (mut x, mut y) = (source.0, source.1);
    let kinds = std::iter::once(None).chain(LISTED_KINDS.map(Some));
    for (index, kind) in kinds.enumerate() {
        let label = kind.map_or(xlqy_core::tr!("全部"), kind_label);
        let text = ui
            .painter()
            .layout_no_wrap(label.to_owned(), glass::font(frame, 10.0), Color32::WHITE);
        let width = text.size().x / frame.plane.scale + 14.0;
        if x + width > source.0 + source.2 && x > source.0 {
            (x, y) = (source.0, y + HEIGHT + 3.0);
        }
        let chosen = model.chat_window.only_kind == kind;
        let id = format!("chat.popup.kind.{index}");
        if super::input::button(ui, frame, &id, (x, y, width, HEIGHT), label, chosen) {
            frame.events.push(UiEvent::ChatOnlyKind(kind));
        }
        x += width + 4.0;
    }
    // Second row: quick presets + 他人喜报 toggle for the on-screen HUD system box.
    y += HEIGHT + 4.0;
    let sys_box = &model.chat_window.system_box;
    let active = sys_box.active_preset();
    let prefix = xlqy_core::tr!("主界面筛选");
    let prefix_w = ui
        .painter()
        .layout_no_wrap(prefix.to_owned(), glass::font(frame, 9.5), theme::LABEL_2)
        .size()
        .x
        / frame.plane.scale
        + 6.0;
    glass::text(ui, frame, (source.0, y, prefix_w, HEIGHT), (prefix, 9.5, theme::LABEL_2), Align2::LEFT_CENTER);
    x = source.0 + prefix_w + 2.0;
    for preset in SystemFilterPreset::ALL {
        let label = preset.label();
        let width = ui
            .painter()
            .layout_no_wrap(label.to_owned(), glass::font(frame, 10.0), Color32::WHITE)
            .size()
            .x
            / frame.plane.scale
            + 12.0;
        let id = format!("chat.popup.sys-preset.{}", preset.id());
        if super::input::button(ui, frame, &id, (x, y, width, HEIGHT), label, active == Some(preset)) {
            frame.events.push(UiEvent::SystemBoxPreset(preset));
        }
        x += width + 4.0;
    }
    let cel_label = kind_label(SystemLineKind::Celebration);
    let cel_w = ui
        .painter()
        .layout_no_wrap(cel_label.to_owned(), glass::font(frame, 10.0), Color32::WHITE)
        .size()
        .x
        / frame.plane.scale
        + 14.0;
    if x + cel_w > source.0 + source.2 && x > source.0 {
        (x, y) = (source.0, y + HEIGHT + 3.0);
    }
    if super::input::button(
        ui,
        frame,
        "chat.popup.sys-kind.celebration",
        (x, y, cel_w, HEIGHT),
        cel_label,
        !sys_box.hides(SystemLineKind::Celebration),
    ) {
        frame.events.push(UiEvent::SystemBoxKind(SystemLineKind::Celebration));
    }
    y + HEIGHT + 5.0 - source.1
}
