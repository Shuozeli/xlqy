use super::{layout, paint};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame};
use bevy_egui::egui;
use xlqy_core::{
    ranking::{RankingCategory, RankingEvent, RankingView},
    UiEvent, WindowId,
};
use xlqy_testkit::UiNodeKind;

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    data: &RankingView,
) {
    let (x, y, w, h) = layout::WINDOW;
    frame.claim_surface(ui, "window.TopTen", frame.rect(x, y, w, h));
    frame.record(
        "window.TopTen",
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry("window.TopTen", None, Some(layout::WINDOW));
    paint::image(
        ui,
        frame,
        "ranking.panel",
        "panel-top-ten",
        assets.image("panel-top-ten"),
        layout::WINDOW,
    );
    paint::image(
        ui,
        frame,
        "ranking.close.image",
        "button-close",
        assets.image("button-close"),
        layout::CLOSE,
    );
    paint::button(
        ui,
        frame,
        "window.TopTen.close",
        layout::CLOSE,
        false,
        UiEvent::CloseWindow(WindowId::TopTen),
    );
    paint::text(
        ui,
        frame,
        "ranking.title",
        (194.0, 200.0, 100.0, 12.0),
        "仙侣风云榜",
        egui::Color32::YELLOW,
    );
    for (index, category) in RankingCategory::ALL
        .into_iter()
        .enumerate()
        .skip(data.category_scroll)
    {
        let source = (
            178.0,
            220.0 + (index - data.category_scroll) as f32 * 14.0,
            100.0,
            14.0,
        );
        paint::button(
            ui,
            frame,
            &format!("ranking.category.{index}"),
            source,
            category == data.selected,
            UiEvent::Ranking(RankingEvent::SelectCategory(category)),
        );
        paint::text(
            ui,
            frame,
            &format!("ranking.category.{index}.text"),
            (source.0 + 2.0, source.1, source.2 - 2.0, 12.0),
            category.title(),
            egui::Color32::WHITE,
        );
    }
    for (column, heading) in data.columns.iter().enumerate() {
        paint::text(
            ui,
            frame,
            &format!("ranking.heading.{column}"),
            (layout::HEADER_X[column], 200.0, 60.0, 12.0),
            heading,
            egui::Color32::YELLOW,
        );
    }
    for (index, row) in data.rows.iter().enumerate().skip(data.row_scroll).take(10) {
        let y = 220.0 + (index - data.row_scroll) as f32 * 14.0;
        paint::button(
            ui,
            frame,
            &format!("ranking.row.{index}"),
            (302.0, y, 308.0, 14.0),
            data.selected_row == Some(index),
            UiEvent::Ranking(RankingEvent::SelectRow(index)),
        );
        for (column, value) in row.cells.iter().enumerate() {
            paint::text(
                ui,
                frame,
                &format!("ranking.row.{index}.column.{column}"),
                (
                    layout::CELL_X[column] + 2.0,
                    y,
                    layout::CELL_WIDTH[column] - 2.0,
                    12.0,
                ),
                value,
                egui::Color32::WHITE,
            );
        }
    }
    for (id, rect, count, line, categories) in [
        (
            "ranking.categories",
            (178.0, 220.0, 115.0, 144.0),
            RankingCategory::ALL.len(),
            data.category_scroll,
            true,
        ),
        (
            "ranking.rows",
            (302.0, 220.0, 323.0, 144.0),
            data.rows.len(),
            data.row_scroll,
            false,
        ),
    ] {
        if let Some(next) = super::scrollbar::draw(ui, frame, id, rect, count, line) {
            let event = if categories {
                RankingEvent::ScrollCategories(next)
            } else {
                RankingEvent::ScrollRows(next)
            };
            frame.events.push(UiEvent::Ranking(event));
        }
    }
}
