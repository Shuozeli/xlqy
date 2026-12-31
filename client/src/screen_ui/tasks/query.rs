//! 任务查询 (Obsidian-Jade & Burnished Gold sheet): every TaskNPC.ini slot in
//! a 20-line scrollable table with crisp gilded headers, selection highlight,
//! shared scrollbar, and burnished-gold 自动寻找 CTA.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Stroke};
use xlqy_testkit::UiNodeKind;

use super::view::{QUERY_WINDOW, TEXT};
use super::widgets::{
    action_capsule, gold_divider, modern_text, quest_compass_glyph, sheet_window,
};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::glass::{self, Capsule};
use crate::screen_ui::{frame::ScreenFrame, source_list_box};
use crate::ui::{TaskQueryView, UiEvent, WindowId, SOURCE_VISIBLE_ROWS};

const PARENT: &str = "window.TaskQuery";
const LIST: (f32, f32, f32, f32) = (412.0, 102.0, 354.0, 290.0);
const LINE: f32 = 14.5;
const COLUMNS: [(&str, f32, f32); 3] = [
    ("npc", 0.0, 104.0),
    ("task", 106.0, 186.0),
    ("level", 294.0, 44.0),
];
const TAKEN: Color32 = theme::GOLD_BRIGHT;

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, data: &TaskQueryView) {
    let s = frame.plane.scale;
    let (wx, wy, ww, _) = QUERY_WINDOW;
    let pad = 12.0;
    let inner_x = wx + pad;
    let inner_w = ww - pad * 2.0;

    sheet_window(ui, frame, PARENT, QUERY_WINDOW);
    glass::header(
        ui,
        frame,
        glass::Header {
            parent: PARENT,
            window: QUERY_WINDOW,
            icon: Some(quest_compass_glyph),
            title: xlqy_core::tr!("任务查询"),
            subtitle: (
                xlqy_core::tr!("选中任务后一键自动寻路 · 金色表示已接取"),
                theme::LABEL_2,
            ),
            close_id: "window.TaskQuery.close",
            close: UiEvent::CloseWindow(WindowId::TaskQuery),
            guide: Some(xlqy_core::guide_links::GuideTopic::Quests),
        },
    );

    // Column Header Well
    let head_src = (inner_x, wy + 50.0, inner_w, 22.0);
    let head_rect = frame.rect(head_src.0, head_src.1, head_src.2, head_src.3);
    ui.painter().rect_filled(
        head_rect,
        CornerRadius::same((7.0 * s) as u8),
        theme::WELL_BG,
    );
    ui.painter().rect_stroke(
        head_rect,
        CornerRadius::same((7.0 * s) as u8),
        Stroke::new(0.8, theme::CARD_EDGE),
        egui::StrokeKind::Inside,
    );
    for (id, x_off, width, label, align) in [
        ("npc", 8.0, 102.0, xlqy_core::tr!("NPC名称"), Align2::LEFT_CENTER),
        ("task", 114.0, 184.0, xlqy_core::tr!("任务名称"), Align2::LEFT_CENTER),
        ("level", 300.0, 46.0, xlqy_core::tr!("等级"), Align2::CENTER_CENTER),
    ] {
        modern_text(
            ui,
            frame,
            &format!("task-query.heading.{id}"),
            PARENT,
            (inner_x + x_off, wy + 50.0, width, 22.0),
            label,
            9.8,
            theme::GOLD_TITLE,
            align,
        );
    }

    // Main List Card
    let card_src = (inner_x, wy + 75.0, inner_w, 322.0);
    let card_rect = frame.rect(card_src.0, card_src.1, card_src.2, card_src.3);
    fx::paint_ios_card(ui.painter(), card_rect, 11.0 * s, false);

    let rows = data.rows.iter().enumerate().skip(data.scroll_start);
    for (visible, (index, row)) in rows.take(SOURCE_VISIBLE_ROWS).enumerate() {
        let y = LIST.1 + visible as f32 * LINE;
        let rect = (LIST.0, y, LIST.2 - 14.0, LINE);
        let screen = frame.rect(rect.0, rect.1, rect.2, rect.3);
        let id = format!("task-query.row.{index}");
        let response = frame.interact(ui, &id, screen);
        if row.selected {
            ui.painter().rect_filled(
                screen,
                CornerRadius::same((4.0 * s) as u8),
                theme::THUMB_BG,
            );
            ui.painter().rect_stroke(
                screen,
                CornerRadius::same((4.0 * s) as u8),
                Stroke::new(0.8, theme::GLASS_EDGE),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            ui.painter().rect_filled(
                screen,
                CornerRadius::same((4.0 * s) as u8),
                theme::HUD_GLASS_HOVER,
            );
        } else if visible % 2 == 1 {
            ui.painter().rect_filled(
                screen,
                CornerRadius::ZERO,
                theme::rgba(255, 255, 255, 5),
            );
        }
        if response.clicked() {
            frame.events.push(UiEvent::SelectQueryRow(index));
        }
        let color = if row.taken { TAKEN } else { TEXT };
        let level = row.level.to_string();
        let npc = xlqy_core::i18n::display_name(&row.npc);
        let task = xlqy_core::i18n::display_name(&row.task);
        for ((column, x, width), value) in COLUMNS.into_iter().zip([&npc, &task, &level]) {
            let align = if column == "level" {
                Align2::CENTER_CENTER
            } else {
                Align2::LEFT_CENTER
            };
            let cell = (LIST.0 + x + 2.0, y, width - 4.0, LINE);
            modern_text(
                ui,
                frame,
                &format!("{id}.{column}"),
                &id,
                cell,
                value,
                9.2,
                color,
                align,
            );
        }
        frame.record(
            &id,
            PARENT,
            UiNodeKind::Button,
            rect,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }

    let list = source_list_box::SourceListBox {
        id: "task-query.list",
        parent: PARENT,
        rect: LIST,
        line_height: LINE,
        line_index: data.scroll_start,
        item_count: data.rows.len(),
    };
    if let Some(line) = source_list_box::scrollbar(ui, frame, list) {
        frame.events.push(UiEvent::ScrollTaskQuery(line));
    }

    // Bottom Gold CTA Bar
    gold_divider(ui, frame, inner_x, wy + 402.0, inner_w);
    let auto_find = (wx + (ww - 140.0) * 0.5, wy + 409.0, 140.0, 25.0);
    action_capsule(
        ui,
        frame,
        "task-query.auto-find",
        PARENT,
        auto_find,
        xlqy_core::tr!("自动寻找"),
        Capsule::Primary,
        Some(UiEvent::AutoFindTask),
    );
}
