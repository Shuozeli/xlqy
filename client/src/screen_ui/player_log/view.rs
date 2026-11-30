use bevy_egui::egui;
use xlqy_core::{
    player_log::{LogCategory, PlayerLogEvent, PlayerLogView},
    UiEvent, WindowId,
};
use xlqy_testkit::UiNodeKind;

use super::{layout, paint};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_list_box};

const HEADING: egui::Color32 = egui::Color32::YELLOW;
const ROW: egui::Color32 = egui::Color32::WHITE;
const TIME: egui::Color32 = egui::Color32::from_rgb(0, 255, 0);

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    data: &PlayerLogView,
) {
    let (x, y, w, h) = layout::WINDOW;
    frame.claim_surface(ui, layout::PARENT, frame.rect(x, y, w, h));
    frame.record(
        layout::PARENT,
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry(layout::PARENT, None, Some(layout::WINDOW));
    chrome(ui, frame, assets);
    categories(ui, frame, data.filter);
    for (id, source, label) in [
        ("category", (194.0, layout::HEADING_Y, 60.0, 12.0), xlqy_core::tr!("分类")),
        (
            "time",
            (layout::TIME_X, layout::HEADING_Y, 60.0, 12.0),
            xlqy_core::tr!("时间"),
        ),
        (
            "text",
            (layout::TEXT_X, layout::HEADING_Y, 60.0, 12.0),
            xlqy_core::tr!("事件"),
        ),
    ] {
        let id = format!("player-log.heading.{id}");
        paint::text(ui, frame, &id, source, label, HEADING);
    }
    if data.loading {
        let source = (560.0, layout::HEADING_Y, 60.0, 12.0);
        paint::text(ui, frame, "player-log.loading", source, xlqy_core::tr!("读取中…"), TIME);
    }
    entries(ui, frame, data);
}

fn chrome(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, assets: &ScreenAssets) {
    let panel = assets.image("panel-top-ten");
    paint::image(
        ui,
        frame,
        "player-log.panel",
        "panel-top-ten",
        panel,
        layout::WINDOW,
        None,
    );
    // The source panel's title band, without the TopTen title glyphs.
    let (u, v, uw, vh) = layout::TITLE_BAND_UV;
    let (pw, ph) = layout::PANEL_SIZE;
    let uv = egui::Rect::from_min_max(
        egui::pos2(u / pw, v / ph),
        egui::pos2((u + uw) / pw, (v + vh) / ph),
    );
    let title = "player-log.title.band";
    paint::image(
        ui,
        frame,
        title,
        "panel-top-ten",
        panel,
        layout::TITLE,
        Some(uv),
    );
    let (r, g, b) = layout::TITLE_COLOR;
    let color = egui::Color32::from_rgb(r, g, b);
    paint::text(
        ui,
        frame,
        "player-log.title",
        layout::TITLE_TEXT,
        xlqy_core::tr!("日志"),
        color,
    );
    let close = assets.image("button-close");
    paint::image(
        ui,
        frame,
        "player-log.close.image",
        "button-close",
        close,
        layout::CLOSE,
        None,
    );
    let event = UiEvent::CloseWindow(WindowId::PlayerLog);
    paint::button(
        ui,
        frame,
        "window.PlayerLog.close",
        layout::CLOSE,
        false,
        event,
    );
}

fn categories(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, filter: LogCategory) {
    for (index, category) in LogCategory::FILTERS.into_iter().enumerate() {
        let x = layout::CATEGORY_X[index / 6];
        let y = layout::ROW_Y + (index % 6) as f32 * layout::ROW_HEIGHT;
        let source = (x, y, layout::CATEGORY_WIDTH, layout::ROW_HEIGHT);
        let id = format!("player-log.category.{index}");
        let event = UiEvent::PlayerLog(PlayerLogEvent::SelectFilter(category));
        paint::button(ui, frame, &id, source, category == filter, event);
        let text = (x + 2.0, y, layout::CATEGORY_WIDTH - 2.0, 12.0);
        paint::text(
            ui,
            frame,
            &format!("{id}.text"),
            text,
            category.label(),
            ROW,
        );
    }
}

fn entries(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, data: &PlayerLogView) {
    if data.rows.is_empty() && !data.loading {
        let source = (layout::TEXT_X, layout::ROW_Y, layout::TEXT_WIDTH, 12.0);
        paint::text(ui, frame, "player-log.empty", source, xlqy_core::tr!("暂无记录"), ROW);
    }
    for (visible, row) in data.rows.iter().enumerate() {
        let index = data.scroll + visible;
        let y = layout::ROW_Y + visible as f32 * layout::ROW_HEIGHT;
        let id = format!("player-log.row.{index}");
        let time = (layout::TIME_X, y, layout::TIME_WIDTH, 12.0);
        paint::text(ui, frame, &format!("{id}.time"), time, &row.time, TIME);
        let text = (layout::TEXT_X, y, layout::TEXT_WIDTH, 12.0);
        paint::text(ui, frame, &format!("{id}.text"), text, &row.text, ROW);
    }
    let list = source_list_box::SourceListBox {
        id: "player-log.list",
        parent: layout::PARENT,
        rect: layout::LIST,
        line_height: layout::ROW_HEIGHT,
        line_index: data.scroll,
        item_count: data.total,
    };
    if let Some(line) = source_list_box::scrollbar(ui, frame, list) {
        frame
            .events
            .push(UiEvent::PlayerLog(PlayerLogEvent::Scroll(line)));
    }
}
