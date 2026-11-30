use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_list_box};
use crate::ui::{NpcSearchView, UiEvent, WindowId};

use super::layout;
use super::paint::{image, paint_uri, text};

const TEXT: egui::Color32 = egui::Color32::from_rgb(0, 255, 0);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    data: &NpcSearchView,
) {
    frame.record(
        "window.NpcSearch",
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    let window = frame.rect(
        layout::WINDOW.0,
        layout::WINDOW.1,
        layout::WINDOW.2,
        layout::WINDOW.3,
    );
    frame.claim_surface(ui, "window.NpcSearch", window);
    image(
        ui,
        frame,
        assets.image("task_query_panel"),
        "npc-search.panel",
        "window.NpcSearch",
        "task_query_panel",
        layout::WINDOW,
    );
    close(ui, frame, assets);
    for (id, rect, label) in [
        ("name", (522.0, 58.0, 108.0, 12.0), xlqy_core::tr!("NPC名称")),
        ("x", (630.0, 58.0, 60.0, 12.0), xlqy_core::tr!("X坐标")),
        ("y", (690.0, 58.0, 60.0, 12.0), xlqy_core::tr!("Y坐标")),
    ] {
        text(
            ui,
            frame,
            &format!("npc-search.heading.{id}"),
            "window.NpcSearch",
            rect,
            label,
            egui::Color32::YELLOW,
        );
    }

    for (visible, row) in data
        .rows
        .iter()
        .skip(data.scroll_start)
        .take(crate::ui::SOURCE_VISIBLE_ROWS)
        .enumerate()
    {
        let index = data.scroll_start + visible;
        let row_rect = (520.0, 74.0 + visible as f32 * 14.0, 241.0, 14.0);
        let response = frame.interact(
            ui,
            &format!("npc-search.row.{index}"),
            frame.rect(row_rect.0, row_rect.1, row_rect.2, row_rect.3),
        );
        if row.selected {
            ui.painter().rect_filled(
                frame.rect(row_rect.0, row_rect.1, row_rect.2, row_rect.3),
                0.0,
                egui::Color32::from_rgba_unmultiplied(51, 140, 191, 89),
            );
        }
        if response.clicked() {
            frame.events.push(UiEvent::SelectNpcSearchRow(index));
        }
        for (column, rect, value) in [
            ("name", (520.0, row_rect.1, 120.0, 14.0), row.name.clone()),
            (
                "x",
                (640.0, row_rect.1, 60.0, 14.0),
                row.source_x.to_string(),
            ),
            (
                "y",
                (700.0, row_rect.1, 60.0, 14.0),
                row.source_y.to_string(),
            ),
        ] {
            text(
                ui,
                frame,
                &format!("npc-search.row.{index}.{column}"),
                &format!("npc-search.row.{index}"),
                rect,
                &value,
                TEXT,
            );
        }
        frame.record(
            format!("npc-search.row.{index}"),
            "window.NpcSearch",
            UiNodeKind::Button,
            row_rect,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }
    if let Some(line) = source_list_box::scrollbar(
        ui,
        frame,
        source_list_box::SourceListBox {
            id: "npc-search.list",
            parent: "window.NpcSearch",
            rect: layout::LIST,
            line_height: 14.0,
            line_index: data.scroll_start,
            item_count: data.rows.len(),
        },
    ) {
        frame.events.push(UiEvent::ScrollNpcSearch(line));
    }

    let response = frame.interact(
        ui,
        "npc-search.auto-find",
        frame.rect(
            layout::ACTION.0,
            layout::ACTION.1,
            layout::ACTION.2,
            layout::ACTION.3,
        ),
    );
    if let Some(uri) = assets.image_frame(
        "query_action_button",
        usize::from(response.is_pointer_button_down_on()),
    ) {
        paint_uri(ui, frame, uri, layout::ACTION);
    }
    text(
        ui,
        frame,
        "npc-search.auto-find.label",
        "npc-search.auto-find",
        (613.0, 367.0, 60.0, 12.0),
        xlqy_core::tr!("自动寻找"),
        egui::Color32::from_rgb(229, 221, 188),
    );
    if response.clicked() {
        if let Some(row) = data.rows.get(data.selected) {
            frame.events.push(UiEvent::AutoFindNpc {
                name: row.name.clone(),
                x: row.x,
                y: row.y,
            });
        }
    }
    frame.record(
        "npc-search.auto-find",
        "window.NpcSearch",
        UiNodeKind::Button,
        layout::ACTION,
        Vec::new(),
        Some("typed_ui_event"),
    );
}

fn close(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, assets: &ScreenAssets) {
    let response = frame.interact(
        ui,
        "window.NpcSearch.close",
        frame.rect(
            layout::CLOSE.0,
            layout::CLOSE.1,
            layout::CLOSE.2,
            layout::CLOSE.3,
        ),
    );
    if let Some(uri) = assets.image("close_button") {
        paint_uri(ui, frame, uri, layout::CLOSE);
    }
    if response.clicked() {
        frame.events.push(UiEvent::CloseWindow(WindowId::NpcSearch));
    }
    frame.record(
        "window.NpcSearch.close",
        "window.NpcSearch",
        UiNodeKind::Button,
        layout::CLOSE,
        Vec::new(),
        Some("typed_ui_event"),
    );
}
