use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::items::{AssistantShop, ItemListEvent},
    UiEvent,
};

pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, selected: AssistantShop) {
    ui.spacing_mut().interact_size.y = 20.0 * frame.plane.scale;
    let parent_layer = ui.layer_id();
    let selector = egui::ComboBox::from_id_salt("assistant.items.shop")
        .selected_text(selected.title())
        .width(113.0 * frame.plane.scale)
        .show_ui(ui, |ui| {
            // egui only nests layers of the same order (debug assert otherwise).
            if parent_layer.order == ui.layer_id().order {
                ui.ctx().set_sublayer(parent_layer, ui.layer_id());
            }
            for (index, shop) in AssistantShop::ALL.into_iter().enumerate() {
                let response = ui.selectable_label(shop == selected, shop.title());
                super::view::observe(
                    ui,
                    frame,
                    &format!("assistant.items.shop.{index}"),
                    &response,
                    shop.title(),
                    true,
                );
                if response.clicked() {
                    frame
                        .events
                        .push(UiEvent::AssistantItems(ItemListEvent::SelectShop(shop)));
                }
            }
        });
    super::view::observe(
        ui,
        frame,
        "assistant.items.shop",
        &selector.response,
        selected.title(),
        true,
    );
}
