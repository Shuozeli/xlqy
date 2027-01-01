//! The chat log and the system log as the original paints them: plain lines
//! over the map with the scroll bar at the left. A name opens the name menu
//! (right button: speak to him with @), a place is walked to, a shown item
//! gives its tooltip.
use bevy_egui::egui::{self, Color32};
use xlqy_core::chat_window::hud_place::SCROLLBAR_WIDTH;
use xlqy_core::chat_window::{body_parts, line_parts, HudChatPlace, LinePart};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::super::HudFrame;
use super::handles;
use super::line_layout::{self, LaidLine, LineStyle};
use super::log_chrome::{draw_line_background, draw_scrollbar};
use super::system_box;
use crate::screen_ui::chat_popup;
use crate::ui;

pub(super) const LINE_HEIGHT: f32 = 14.0;
/// Older lines stay in the log but are not laid out every frame.
const SHOWN_LINES: usize = 300;
/// The colour of the system log and of a local notice.
const SYSTEM_COLOR: u8 = 4;
const GM: Color32 = Color32::from_rgb(233, 113, 33);
const TIME: Color32 = Color32::from_rgb(130, 146, 142);

/// One of the two lists.
struct Feed {
    id: &'static str,
    line_id: &'static str,
    /// Scrollbar left edge in source pixels.
    left: f32,
    /// Text column width in source pixels.
    width: f32,
    top: f32,
    /// Top of the scroll bar; its lower end follows from the rows.
    bar_top: f32,
    rows: usize,
    scroll: usize,
    event: fn(usize) -> ui::UiEvent,
}

struct Laid<'a> {
    line: Option<&'a ui::ChatLine>,
    id: String,
    /// 0 for a line of an earlier run and for a local notice.
    serial: u64,
    text: LaidLine,
}

impl Laid<'_> {
    fn rows(&self) -> usize {
        self.text.rows()
    }
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, world: &ui::WorldSnapshot, model: &ui::UiModel) {
    let eff_sys_rows = effective_system_rows(model);
    let place = model.chat_window.active_hud_place().fitted(eff_sys_rows, frame.plane.ui_scale());
    let chat_top = place.chat_top(eff_sys_rows);
    if model.chat_window.hud_folded() {
        let mut top = place.bottom - 18.0;
        if let Some(notice) = model.chat_notice.as_deref().filter(|_| shows_system_log(model)) {
            top -= LINE_HEIGHT;
            text(ui, frame, "hud.system-log.local-notice", "hud.chat-log", notice,
                place.x + SCROLLBAR_WIDTH, top, place.width, LINE_HEIGHT, chat_color(SYSTEM_COLOR));
        }
        draw_gm_log(ui, frame, world, model, place, top);
    } else {
        draw_chat(ui, frame, world, model, place, chat_top);
        draw_gm_log(ui, frame, world, model, place, chat_top - 12.0);
    }
    handles::draw(ui, frame, model, place, eff_sys_rows, chat_top);
    if !model.chat_window.hud_folded() {
        // The filter popup must remain above the grips when it flips to the left.
        draw_system_log(ui, frame, world, model, place);
    }
}

fn shows_system_log(model: &ui::UiModel) -> bool {
    model.chat_channel_enabled[usize::from(ui::chat_channel::SYSTEM)]
        && model.system_options[ui::SystemOption::SystemLog.index()]
}

fn effective_system_rows(model: &ui::UiModel) -> u8 {
    if shows_system_log(model) { model.chat_window.hud_rows() } else { 0 }
}

fn draw_chat(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, world: &ui::WorldSnapshot, model: &ui::UiModel, place: HudChatPlace, chat_top: f32) {
    let me = world.char.name.as_str();
    let window = &model.chat_window;
    let shown = |line: &ui::ChatLine| {
        ui::routes_to(line, ui::ChatRoute::ChatWindow) && model.chat_channel_enabled[usize::from(line.channel)]
    };
    let running = world.chat_log.iter().rev().filter(|line| shown(line)).map(|line| (line, None));
    let past = window.history.past(me).rev().filter(|past| shown(&past.line));
    let past = past.map(|past| (&past.line, Some(window.past_label(past.at))));
    let mut lines: Vec<Laid<'_>> = running
        .chain(past)
        .take(SHOWN_LINES)
        .map(|(line, time)| {
            let channel = usize::from(line.channel);
            let color = chat_color(model.chat_colors[channel]);
            let tag = format!("【{}】", ui::CHAT_WINDOW_TAGS[channel]);
            let mut laid = lay_out(ui, frame.plane.scale, place.width, time.as_deref(), tag, line_parts(line, me), color);
            laid.serial = if time.is_some() { 0 } else { line.serial };
            laid.line = Some(line);
            laid
        })
        .collect();
    name_lines(&mut lines, "hud.chat.log");
    let feed = Feed {
        id: "hud.chat-log",
        line_id: "hud.chat.log",
        left: place.x,
        width: place.width,
        top: chat_top,
        bar_top: chat_top - 4.0,
        rows: usize::from(place.chat_rows),
        scroll: model.chat_scroll,
        event: ui::UiEvent::ChatScroll,
    };
    draw_feed(ui, frame, world, model, &feed, &lines);
}

fn draw_gm_log(ui: &egui::Ui, frame: &mut HudFrame<'_>, world: &ui::WorldSnapshot, model: &ui::UiModel, place: HudChatPlace, chat_top: f32) {
    let banner = |line: &&ui::ChatLine| ui::routes_to(line, ui::ChatRoute::GmBanner);
    let Some(line) = world.chat_log.iter().rev().find(banner) else { return };
    let label = ui::gm_banner_label(line);
    let text_left = place.x + SCROLLBAR_WIDTH;
    let top = chat_top - 16.0;
    draw_line_background(ui, frame, model, (text_left, top, source_text_width(&label).min(place.width), LINE_HEIGHT), "hud.gm-log");
    text(ui, frame, "hud.gm-log", "hud.chat-log", &label, text_left, top, place.width, LINE_HEIGHT, GM);
}

fn draw_system_log(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, world: &ui::WorldSnapshot, model: &ui::UiModel, place: HudChatPlace) {
    if !shows_system_log(model) {
        return;
    }
    let sys_rows = model.chat_window.hud_rows();
    let top = place.system_top(sys_rows);
    system_box::draw_edge(ui, frame, model, place, top);
    let scale = frame.plane.scale;
    let notice_color = chat_color(SYSTEM_COLOR);
    let tag = || xlqy_core::tr!("【系】{}", "");
    let me = world.char.name.as_str();
    let visible = world.chat_log.iter().rev().filter(|line| {
        ui::routes_to(line, ui::ChatRoute::SystemLog)
            && ui::system_log_option_allows(&model.system_options, line)
            && model.chat_window.system_box.shows(line)
    });
    let feed_rows: Vec<_> = xlqy_core::chat_window::gain_feed(visible).take(SHOWN_LINES).collect();
    let mut lines: Vec<Laid<'_>> = feed_rows.iter()
        .map(|(row, _)| {
            let line = row.as_ref();
            let (r, g, b) = xlqy_core::chat_window::kind_color_rgb(line.kind());
            let color = Color32::from_rgb(r, g, b);
            let mut laid = lay_out(ui, scale, place.width, None, tag(), body_parts(line, me), color);
            laid.serial = line.serial;
            laid.line = Some(line);
            laid
        })
        .collect();
    name_lines(&mut lines, "hud.system-log");
    if let Some(notice) = model.chat_notice.as_deref() {
        let mut laid = lay_out(ui, scale, place.width, None, tag(), vec![LinePart::Text(notice.to_owned())], notice_color);
        laid.id = "hud.system-log.local-notice".into();
        lines.insert(0, laid);
    }
    let feed = Feed {
        id: "hud.system-log",
        line_id: "hud.system-log",
        left: place.x,
        width: place.width,
        top,
        bar_top: top - 2.0,
        rows: usize::from(sys_rows),
        scroll: model.system_log_scroll,
        event: ui::UiEvent::SystemLogScroll,
    };
    draw_feed(ui, frame, world, model, &feed, &lines);
    system_box::draw_menu(ui, frame, model, place, top);
}

/// The oldest line is number 0; `lines` starts with the newest.
fn name_lines(lines: &mut [Laid<'_>], prefix: &str) {
    for (index, line) in lines.iter_mut().rev().enumerate() {
        line.id = format!("{prefix}.{index}");
    }
}

fn lay_out<'a>(ui: &egui::Ui, scale: f32, width: f32, time: Option<&str>, tag: String, parts: Vec<LinePart>, color: Color32) -> Laid<'a> {
    let style = LineStyle {
        font: crate::screen_ui::fonts::source(scale),
        row: LINE_HEIGHT * scale,
        width: width * scale,
        scale,
    };
    let time = time.map(|time| format!("{time} ")).unwrap_or_default();
    let head = [(time.as_str(), TIME), (tag.as_str(), color)];
    Laid { line: None, id: String::new(), serial: 0, text: line_layout::lay_out(ui.painter(), &style, &head, parts, color) }
}

/// Paints the rows in view, the newest at the bottom.
fn draw_feed(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
    feed: &Feed,
    lines: &[Laid<'_>],
) {
    let height = feed.rows as f32 * LINE_HEIGHT;
    let total: usize = lines.iter().map(Laid::rows).sum();
    let last = total.saturating_sub(feed.rows);
    let mut scroll = feed.scroll.min(last);
    if scroll > 0 {
        // Read further up, the lines stand still when new ones come in.
        scroll = (scroll + rows_since_last_frame(ui, feed, lines)).min(last);
    } else {
        remember_newest(ui, feed, lines);
    }
    let text_left = feed.left + SCROLLBAR_WIDTH;
    let region = frame.rect(text_left, feed.top, feed.width, height);
    let covered = ui
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|at| chat_popup::covers(frame.plane, model, at));
    let turned = if covered { 0.0 } else { wheel(ui, region) };
    scroll = match turned {
        wheel if wheel > 0.0 => (scroll + 1).min(last),
        wheel if wheel < 0.0 => scroll.saturating_sub(1),
        _ => scroll,
    };
    if scroll != feed.scroll {
        frame.events.push((feed.event)(scroll));
    }
    let mut bottom = feed.top + height + scroll as f32 * LINE_HEIGHT;
    for line in lines {
        let tall = line.rows() as f32 * LINE_HEIGHT;
        let top = bottom - tall;
        if top < feed.top + height {
            draw_line(ui, frame, world, model, feed, line, top, region);
        }
        bottom = top;
        if bottom <= feed.top {
            break;
        }
    }
    draw_scrollbar(ui, frame, feed.id, feed.left, feed.bar_top, feed.top + height - 13.0, total, feed.rows, scroll, feed.event);
}

/// The turn of the mouse wheel over `region`, upwards positive.
pub(in crate::screen_ui) fn wheel(ui: &egui::Ui, region: egui::Rect) -> f32 {
    ui.input(|input| {
        if !input.pointer.hover_pos().is_some_and(|at| region.contains(at)) {
            return 0.0;
        }
        let turned = |event: &egui::Event| match event {
            egui::Event::MouseWheel { delta, .. } => Some(delta.y),
            _ => None,
        };
        input.raw.events.iter().filter_map(turned).sum()
    })
}

fn newest(lines: &[Laid<'_>]) -> u64 {
    lines.iter().map(|line| line.serial).max().unwrap_or(0)
}

fn remember_newest(ui: &egui::Ui, feed: &Feed, lines: &[Laid<'_>]) {
    ui.data_mut(|data| data.insert_temp(egui::Id::new((feed.id, "newest")), newest(lines)));
}

fn rows_since_last_frame(ui: &egui::Ui, feed: &Feed, lines: &[Laid<'_>]) -> usize {
    let id = egui::Id::new((feed.id, "newest"));
    let known = ui.data(|data| data.get_temp::<u64>(id)).unwrap_or_else(|| newest(lines));
    remember_newest(ui, feed, lines);
    lines.iter().filter(|line| line.serial > known).map(Laid::rows).sum()
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
    feed: &Feed,
    line: &Laid<'_>,
    top: f32,
    region: egui::Rect,
) {
    let scale = frame.plane.scale;
    let text_left = feed.left + SCROLLBAR_WIDTH;
    let source = (text_left, top, line.text.galley.size().x / scale, line.rows() as f32 * LINE_HEIGHT);
    draw_line_background(ui, frame, model, source, feed.line_id);
    let origin = frame.rect(source.0, source.1, source.2, source.3).min;
    ui.painter()
        .with_clip_rect(region)
        .galley(origin, line.text.galley.clone(), Color32::WHITE);
    frame.record(
        line.id.clone(),
        feed.id,
        UiNodeKind::Text,
        source,
        vec![UiPaintTrace::Text {
            value: line.text.galley.job.text.clone(),
            role: line.id.clone(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
    line.text
        .draw_links(ui, frame, world, line.line, (&line.id, feed.id), origin, region);
}

pub(super) fn source_text_width(value: &str) -> f32 {
    value.chars().map(|character| if character.is_ascii() { 6.0 } else { 12.0 }).sum()
}

pub(in crate::screen_ui) fn chat_color(index: u8) -> Color32 {
    let (r, g, b) = ui::chat_color(index);
    Color32::from_rgb(r, g, b)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn text(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    parent: &str,
    value: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: egui::Color32,
) {
    let rect = frame.rect(x, y, width, height);
    ui.painter().with_clip_rect(rect).text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        color,
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Text,
        (x, y, width, height),
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: id.into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod tests;
