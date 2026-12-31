//! 玩法介绍 tab: a list of short player guides on the left (新手入门 first)
//! and the selected guide's headed sections on the right, wrapped to the
//! pane width. A guide taller than the page card is split into pages at line
//! boundaries (a section continued on the next page repeats its heading),
//! with 上一页 / 下一页 buttons and an `n/m` counter at the bottom of the
//! card. The text itself lives in `xlqy_core::activity_hub::guide`.

use bevy_egui::egui::{self, Align2};
use xlqy_core::activity_hub::{guide_entries, ActivityHubEvent, ActivityHubView};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::fx;
use super::guide_layout::{layout_rows, paginate, Placed};
use super::theme::{IOS_BLUE, IOS_BLUE_SOFT, LABEL, LABEL_2, LABEL_3};
use crate::screen_ui::frame::ScreenFrame;

const PARENT: &str = "activity-hub.guide";
/// Width of the entry list on the left.
const LIST_W: f32 = 120.0;
const ENTRY_H: f32 = 34.0;
const ENTRY_GAP: f32 = 3.0;
const GAP: f32 = 8.0;
/// Inner padding of the page card.
const PAD: f32 = 10.0;
/// Height of the pager row at the bottom of a multi-page card.
const PAGER_H: f32 = 18.0;
const PAGER_BUTTON_W: f32 = 56.0;

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ActivityHubView,
    origin: (f32, f32, f32, f32),
) {
    let (ox, oy, ow, oh) = origin;
    let s = frame.plane.scale;
    let font_title = crate::screen_ui::fonts::modern((11.0 * s).max(10.0));
    let font_body = crate::screen_ui::fonts::modern((9.2 * s).max(8.5));
    let entries = guide_entries();
    let selected = data.guide_entry.min(entries.len().saturating_sub(1));

    // 1. Entry list
    for (index, entry) in entries.iter().enumerate() {
        let src = (ox, oy + index as f32 * (ENTRY_H + ENTRY_GAP), LIST_W, ENTRY_H);
        let rect = frame.rect(src.0, src.1, src.2, src.3);
        let id = format!("{PARENT}.entry.{}", entry.id);
        let response = frame.interact(ui, &id, rect);
        let active = index == selected;
        if active {
            fx::paint_glass_surface(
                ui.painter(),
                rect,
                10.0 * s,
                super::theme::IOS_ORANGE_SOFT,
                super::theme::GLASS_EDGE,
                super::theme::GLASS_SPECULAR,
                1.0,
            );
        } else {
            fx::paint_ios_card(ui.painter(), rect, 10.0 * s, response.hovered());
        }
        ui.painter().text(
            frame.rect(src.0 + 10.0, src.1 + 4.0, LIST_W - 20.0, 14.0).left_center(),
            Align2::LEFT_CENTER,
            entry.title,
            font_title.clone(),
            if active { super::theme::GOLD_BRIGHT } else { LABEL },
        );
        ui.painter().text(
            frame.rect(src.0 + 10.0, src.1 + 19.0, LIST_W - 20.0, 12.0).left_center(),
            Align2::LEFT_CENTER,
            entry.summary,
            font_body.clone(),
            LABEL_2,
        );
        if response.clicked() && !active {
            frame.events.push(UiEvent::ActivityHub(ActivityHubEvent::SelectGuideEntry(
                u8::try_from(index).unwrap_or(u8::MAX),
            )));
        }
        frame.record(
            &id,
            PARENT,
            UiNodeKind::Button,
            src,
            vec![UiPaintTrace::Text {
                value: entry.title.to_owned(),
                role: "activity-hub.guide.entry".into(),
                font_size_centi: 1100,
                color: if active { "accent" } else { "text" }.into(),
            }],
            Some("typed_ui_event"),
        );
    }

    // 2. Page card of the selected entry
    let Some(entry) = entries.get(selected) else {
        return;
    };
    let page_src = (ox + LIST_W + GAP, oy, ow - LIST_W - GAP, oh);
    let page_rect = frame.rect(page_src.0, page_src.1, page_src.2, page_src.3);
    fx::paint_ios_card(ui.painter(), page_rect, 12.0 * s, false);
    frame.record(
        format!("{PARENT}.page"),
        PARENT,
        UiNodeKind::Panel,
        page_src,
        vec![UiPaintTrace::Text {
            value: entry.title.to_owned(),
            role: "activity-hub.guide.page".into(),
            font_size_centi: 1100,
            color: "text".into(),
        }],
        None,
    );

    let wrap_w = page_src.2 - PAD * 2.0;
    let rows = layout_rows(ui, entry, wrap_w, s);
    let full_h = page_src.3 - PAD * 2.0;
    let mut pages = paginate(&rows, full_h);
    if pages.len() > 1 {
        pages = paginate(&rows, full_h - PAGER_H - PAD * 0.5);
    }
    let page_index = data.guide_page.min(pages.len().saturating_sub(1));
    draw_page(ui, frame, &pages[page_index], (page_src.0 + PAD, page_src.1 + PAD, wrap_w));
    if pages.len() > 1 {
        let pager_y = page_src.1 + page_src.3 - PAD - PAGER_H;
        draw_pager(ui, frame, (page_src.0 + PAD, pager_y, wrap_w), page_index, pages.len());
    }
}

fn draw_page(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    page: &[Placed<'_>],
    (text_x, text_y, wrap_w): (f32, f32, f32),
) {
    let mut start = 0;
    while start < page.len() {
        let section = page[start].row.section;
        let end = page[start..]
            .iter()
            .position(|placed| placed.row.section != section)
            .map_or(page.len(), |offset| start + offset);
        let mut paint = Vec::new();
        for placed in &page[start..end] {
            let color = if placed.row.heading { super::theme::GOLD_TITLE } else { LABEL };
            let at = frame.rect(text_x, text_y + placed.y, 1.0, 1.0).min;
            ui.painter().galley(at, placed.row.galley.clone(), color);
            paint.push(UiPaintTrace::Text {
                value: placed.row.text.to_owned(),
                role: if placed.row.heading {
                    "activity-hub.guide.heading"
                } else {
                    "activity-hub.guide.line"
                }
                .into(),
                font_size_centi: if placed.row.heading { 1050 } else { 920 },
                color: if placed.row.heading { "accent" } else { "text" }.into(),
            });
        }
        let top = page[start].y;
        let bottom = page[end - 1].y + page[end - 1].row.height;
        frame.record(
            format!("{PARENT}.section.{section}"),
            format!("{PARENT}.page"),
            UiNodeKind::Text,
            (text_x, text_y + top, wrap_w, bottom - top),
            paint,
            None,
        );
        start = end;
    }
}

fn draw_pager(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (x, y, w): (f32, f32, f32),
    page: usize,
    count: usize,
) {
    let s = frame.plane.scale;
    let font = crate::screen_ui::fonts::modern((9.6 * s).max(8.8));
    let counter = format!("{}/{}", page + 1, count);
    let counter_src = (x + PAGER_BUTTON_W, y, w - PAGER_BUTTON_W * 2.0, PAGER_H);
    let counter_rect = frame.rect(counter_src.0, counter_src.1, counter_src.2, counter_src.3);
    ui.painter()
        .text(counter_rect.center(), Align2::CENTER_CENTER, &counter, font.clone(), LABEL_2);
    frame.record(
        format!("{PARENT}.pager"),
        format!("{PARENT}.page"),
        UiNodeKind::Text,
        counter_src,
        vec![UiPaintTrace::Text {
            value: counter.clone(),
            role: "activity-hub.guide.pager".into(),
            font_size_centi: 960,
            color: "secondary".into(),
        }],
        None,
    );
    let buttons = [
        ("prev", xlqy_core::tr!("上一页"), x, page.checked_sub(1)),
        (
            "next",
            xlqy_core::tr!("下一页"),
            x + w - PAGER_BUTTON_W,
            (page + 1 < count).then_some(page + 1),
        ),
    ];
    for (key, label, bx, target) in buttons {
        let src = (bx, y, PAGER_BUTTON_W, PAGER_H);
        let rect = frame.rect(src.0, src.1, src.2, src.3);
        let id = format!("{PARENT}.page-{key}");
        let response = frame.interact(ui, &id, rect);
        let enabled = target.is_some();
        fx::paint_glass_surface(
            ui.painter(),
            rect,
            rect.height() * 0.5,
            if enabled { IOS_BLUE_SOFT } else { super::theme::PILL_NEUTRAL },
            if enabled && response.hovered() { IOS_BLUE } else { super::theme::GLASS_EDGE },
            super::theme::CARD_SPECULAR,
            0.8,
        );
        let color = if enabled { IOS_BLUE } else { LABEL_3 };
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font.clone(), color);
        if let Some(target) = target.filter(|_| response.clicked()) {
            frame.events.push(UiEvent::ActivityHub(ActivityHubEvent::SelectGuidePage(
                u8::try_from(target).unwrap_or(u8::MAX),
            )));
        }
        frame.record(
            &id,
            format!("{PARENT}.page"),
            UiNodeKind::Button,
            src,
            vec![UiPaintTrace::Text {
                value: label.to_owned(),
                role: "activity-hub.guide.pager-button".into(),
                font_size_centi: 960,
                color: if enabled { "accent" } else { "disabled" }.into(),
            }],
            enabled.then_some("typed_ui_event"),
        );
    }
}
