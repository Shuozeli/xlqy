use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::items::{ItemListEvent, ItemListView, ITEM_COLUMNS},
    UiEvent,
};

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &ItemListView) {
    let s = frame.plane.scale;
    ui.set_min_size(egui::vec2(377.0, 193.0) * s);
    egui::ScrollArea::both()
        .id_salt("assistant.items.list")
        .max_width(377.0 * s)
        .max_height(193.0 * s)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            egui::Grid::new("assistant.items.grid")
                .striped(true)
                .spacing(egui::Vec2::ZERO)
                .show(ui, |ui| {
                    for (column, title) in ITEM_COLUMNS.map(xlqy_core::i18n::tr_ui).into_iter().enumerate() {
                        let width = match column {
                            0 => 80.0,
                            8 => 100.0,
                            _ => 50.0,
                        };
                        let response = ui.add_sized([width * s, 18.0 * s], egui::Label::new(title));
                        super::view::observe(
                            ui,
                            frame,
                            &format!("assistant.items.column.{column}"),
                            &response,
                            title,
                            false,
                        );
                    }
                    ui.end_row();
                    for (index, row) in view.rows.iter().enumerate() {
                        for (column, value) in row.columns.iter().enumerate() {
                            let width = match column {
                                0 => 80.0,
                                8 => 100.0,
                                _ => 50.0,
                            };
                            let response = ui.add_sized(
                                [width * s, 18.0 * s],
                                egui::Button::selectable(row.selected, value).truncate(),
                            );
                            super::view::observe(
                                ui,
                                frame,
                                &format!("assistant.items.row.{index}.column.{column}"),
                                &response,
                                value,
                                true,
                            );
                            if response.clicked() {
                                frame
                                    .events
                                    .push(UiEvent::AssistantItems(ItemListEvent::Select(
                                        row.selection.clone(),
                                    )));
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}
