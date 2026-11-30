//! 任务查询 (source `KmSearchTask`): every TaskNPC.ini slot in a 20-line,
//! 14-pixel `KmUiListBox` at (30, 56, 253, 280) with columns 80/130/30 and
//! the shared source scrollbar, so all rows past the first page stay reachable.

use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use super::view::{QUERY_WINDOW, TEXT};
use super::widgets::{action, close, image, text, window};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_list_box};
use crate::ui::{TaskQueryView, UiEvent, WindowId, SOURCE_VISIBLE_ROWS};

const PARENT: &str = "window.TaskQuery";
const LIST: (f32, f32, f32, f32) = (520.0, 74.0, 253.0, 280.0);
const LINE: f32 = 14.0;
/// Source `AddCol(80)`, `AddCol(130)`, `AddCol(30)`; text is drawn at X + 2.
const COLUMNS: [(&str, f32, f32); 3] = [
    ("npc", 0.0, 80.0),
    ("task", 80.0, 130.0),
    ("level", 210.0, 30.0),
];
/// RGB565 0xfff0: the source colours a row whose task already has a task-log
/// entry (`m_IniFile` has its 完成 key); other rows are drawn normally.
const TAKEN: egui::Color32 = egui::Color32::from_rgb(255, 255, 132);

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    data: &TaskQueryView,
) {
    window(frame, PARENT, QUERY_WINDOW);
    let panel = assets.image("task_query_panel");
    image(
        ui,
        frame,
        panel,
        "task-query.panel",
        PARENT,
        "task_query_panel",
        QUERY_WINDOW,
    );
    let close_rect = (779.0, 28.0, 15.0, 15.0);
    close(ui, frame, assets, PARENT, close_rect, WindowId::TaskQuery);
    for (id, rect, label) in [
        ("npc", (522.0, 58.0, 60.0, 12.0), xlqy_core::tr!("NPC名称")),
        ("task", (610.0, 58.0, 120.0, 12.0), xlqy_core::tr!("任务名称")),
        ("level", (730.0, 58.0, 60.0, 12.0), xlqy_core::tr!("等级")),
    ] {
        let id = format!("task-query.heading.{id}");
        text(ui, frame, &id, PARENT, rect, label, egui::Color32::YELLOW);
    }
    let rows = data.rows.iter().enumerate().skip(data.scroll_start);
    for (visible, (index, row)) in rows.take(SOURCE_VISIBLE_ROWS).enumerate() {
        let y = LIST.1 + visible as f32 * LINE;
        let rect = (LIST.0, y, LIST.2 - 12.0, LINE);
        let id = format!("task-query.row.{index}");
        let response = frame.interact(ui, &id, frame.rect(rect.0, rect.1, rect.2, rect.3));
        if row.selected {
            ui.painter().rect_filled(
                frame.rect(rect.0, rect.1, 240.0, rect.3),
                0.0,
                egui::Color32::from_rgba_unmultiplied(51, 140, 191, 89),
            );
        }
        if response.clicked() {
            frame.events.push(UiEvent::SelectQueryRow(index));
        }
        let color = if row.taken { TAKEN } else { TEXT };
        let level = row.level.to_string();
        // NPC and task names are identities; show them through the login
        // name table (unchanged for Chinese sessions).
        let npc = xlqy_core::i18n::display_name(&row.npc);
        let task = xlqy_core::i18n::display_name(&row.task);
        for ((column, x, width), value) in COLUMNS.into_iter().zip([&npc, &task, &level]) {
            let cell = (LIST.0 + x + 2.0, y + 1.0, width - 2.0, 12.0);
            text(
                ui,
                frame,
                &format!("{id}.{column}"),
                &id,
                cell,
                value,
                color,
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
    let auto_find = (590.0, 363.0, 98.0, 20.0);
    let button = assets.image("query_action_button");
    let event = Some(UiEvent::AutoFindTask);
    action(
        ui,
        frame,
        button,
        "task-query.auto-find",
        PARENT,
        auto_find,
        xlqy_core::tr!("自动寻找"),
        event,
    );
}
