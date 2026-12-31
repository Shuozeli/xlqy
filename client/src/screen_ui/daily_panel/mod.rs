//! 每日日常 panel (`WindowId::DailyPanel`, design `docs/design/daily-panel.md`)
//! in the 活动中心 glass style (`screen_ui::glass`): a 今日 card list with
//! 领取 / 前往, the 每日任务 picks, the 收购 of materials, a 日历 day strip with time slots and the next event,
//! and 说明 pages. The core projection owns every value; this only paints
//! it and emits typed `DailyEvent`s.

mod calendar;
mod explain;
mod purchase;
mod tasks;
mod today;

#[cfg(test)]
mod tests;

use bevy_egui::egui::{self, Align2, CornerRadius};
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_core::daily_panel::{DailyEvent, DailyPanelView, DailyTab};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::glass::{self, Segment, SourceRect};
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

/// The window's semantic id; its controls are `daily-panel.*`.
pub(crate) const PARENT: &str = "daily-panel";
/// The sheet in the 800x600 source plane, left of the HUD's minimap /
/// shortcut column.
pub(crate) const SHEET: SourceRect = (20.0, 50.0, 540.0, 436.0);
/// Left edge and width of the content band.
const X: f32 = SHEET.0 + 14.0;
const W: f32 = SHEET.2 - 28.0;
/// Top of a tab's content (under the header and the tab control).
const TOP: f32 = SHEET.1 + 78.0;
/// Bottom of a tab's content.
const BOTTOM: f32 = SHEET.1 + SHEET.3 - 12.0;

pub(super) fn event(event: DailyEvent) -> UiEvent {
    UiEvent::DailyPanel(event)
}

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    view: &DailyPanelView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(SHEET);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let sheet = frame.rect(SHEET.0, SHEET.1, SHEET.2, SHEET.3);
    egui::Area::new("xlqy.screen.daily-panel".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(sheet.min)
        .default_size(sheet.size())
        .show(context, |ui| {
            ui.set_min_size(sheet.size());
            draw_inside(ui, &mut frame, view, sheet);
        });
}

fn draw_inside(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &DailyPanelView, sheet: egui::Rect) {
    frame.claim_surface(ui, PARENT, sheet);
    frame.record(PARENT, "ui.screen-tree", UiNodeKind::Window, SHEET, Vec::new(), Some("screen_input_capture"));
    glass::paint_sheet(ui, frame, SHEET);
    let s = &view.summary;
    let subtitle = if !view.loaded {
        xlqy_core::tr!("正在读取今日日常…").to_owned()
    } else {
        xlqy_core::tr!("可领取 {} · 可接取 {} · 已完成 {}/{}", s.claimable, s.acceptable, s.done, s.total)
    };
    let tone = if s.claimable > 0 { theme::IOS_ORANGE } else { theme::LABEL_2 };
    glass::header(
        ui,
        frame,
        glass::Header {
            parent: PARENT,
            window: SHEET,
            icon: Some(|p, c, r, ink| theme::paint_shortcut_icon(p, ActivityShortcut::Daily, c, r, ink)),
            title: xlqy_core::tr!("每日日常"),
            subtitle: (&subtitle, tone),
            close_id: "daily-panel.close",
            close: event(DailyEvent::Close),
            guide: Some(xlqy_core::guide_links::topic_of_daily(view.tab)),
        },
    );
    tabs(ui, frame, view);
    match view.tab {
        DailyTab::Today => today::draw(ui, frame, view),
        DailyTab::Tasks => tasks::draw(ui, frame, view),
        DailyTab::Purchase => purchase::draw(ui, frame, view),
        DailyTab::Calendar => calendar::draw(ui, frame, &view.calendar),
        DailyTab::Explain => explain::draw(ui, frame, view),
    }
}

fn tabs(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &DailyPanelView) {
    let width = 72.0 * view.tabs.len() as f32;
    let segments = view
        .tabs
        .iter()
        .map(|&tab| Segment {
            id: format!("daily-panel.tab.{}", tab.id()),
            label: tab.label(),
            selected: tab == view.tab,
            event: event(DailyEvent::SelectTab(tab)),
        })
        .collect();
    glass::segmented(ui, frame, (PARENT, "daily-panel.tab"), (X, SHEET.1 + 46.0, width, 26.0), segments);
}

/// One line of text in `src` traced as `id` under `parent`.
pub(super) fn text_node(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (id, parent): (&str, &str),
    src: SourceRect,
    (text, size, color): (&str, f32, egui::Color32),
    align: Align2,
) {
    glass::text(ui, frame, src, (text, size, color), align);
    let paint = vec![glass::text_trace(text, id, size, color)];
    frame.record(id, parent, UiNodeKind::Text, src, paint, None);
}

/// A small rounded status chip.
pub(super) fn chip(ui: &egui::Ui, frame: &ScreenFrame<'_>, src: SourceRect, text: &str, (fill, ink): (egui::Color32, egui::Color32)) {
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    ui.painter().rect_filled(rect, CornerRadius::same((src.3 * 0.5 * frame.plane.scale) as u8), fill);
    glass::text(ui, frame, src, (text, 9.0, ink), Align2::CENTER_CENTER);
}
