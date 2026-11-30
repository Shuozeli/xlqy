use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::items::{ItemContainer, ItemListEvent, ItemListView, ItemOperation},
    UiEvent, WindowId,
};
use xlqy_testkit::{LogicalRect, UiNodeKind, UiPaintTrace};

pub(super) fn observe(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    response: &egui::Response,
    text: &str,
    enabled: bool,
) {
    let rect = response.rect;
    let size = 12.0 * frame.plane.scale;
    frame.record(
        id,
        "window.Assistant",
        UiNodeKind::Text,
        frame.plane.source_rect(rect),
        vec![UiPaintTrace::Text {
            role: id.into(),
            value: text.into(),
            color: "ui.text".into(),
            font_size_centi: 1200,
        }],
        Some(if enabled {
            "typed_ui_event"
        } else {
            "disabled"
        }),
    );
    frame.observe_text(id, text, size, rect.size());
    let clip = frame.plane.source_rect(ui.clip_rect());
    let node = frame.trace.nodes.last_mut().unwrap();
    node.clip_rect = Some(LogicalRect::from_f32(clip.0, clip.1, clip.2, clip.3));
    node.visible = ui.is_rect_visible(rect);
    if enabled {
        frame.interactive_rects.push(rect.intersect(ui.clip_rect()));
    }
}

pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &ItemListView) {
    let origin = ui.max_rect().min;
    let s = frame.plane.scale;
    let rect =
        |x, y, w, h| egui::Rect::from_min_size(origin + egui::vec2(x, y) * s, egui::vec2(w, h) * s);
    // Assistant.dfm GroupBox8 and its child controls (relative to tab client).
    ui.painter().rect_stroke(
        rect(8.0, 8.0, 409.0, 257.0),
        0.0,
        egui::Stroke::new(s, egui::Color32::GRAY),
        egui::StrokeKind::Inside,
    );
    ui.put(rect(20.0, 2.0, 64.0, 14.0), egui::Label::new(xlqy_core::tr!("物品列表")));
    ui.put(rect(25.0, 30.0, 60.0, 12.0), egui::Label::new(xlqy_core::tr!("打开物品：")));
    ui.put(
        rect(225.0, 30.0, 60.0, 12.0),
        egui::Label::new(xlqy_core::tr!("打开商店：")),
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(rect(88.0, 25.0, 113.0, 20.0)),
        |ui| {
            ui.spacing_mut().interact_size.y = 20.0 * s;
            let parent = ui.layer_id();
            let response = egui::ComboBox::from_id_salt("assistant.items.container")
                .selected_text(view.container.title())
                .width(113.0 * s)
                .show_ui(ui, |ui| {
                    // egui only nests layers of the same order (debug assert otherwise).
                    if parent.order == ui.layer_id().order {
                        ui.ctx().set_sublayer(parent, ui.layer_id());
                    }
                    for (index, container) in ItemContainer::ALL.into_iter().enumerate() {
                        let choice =
                            ui.selectable_label(view.container == container, container.title());
                        observe(
                            ui,
                            frame,
                            &format!("assistant.items.container.{index}"),
                            &choice,
                            container.title(),
                            true,
                        );
                        if choice.clicked() && view.container != container {
                            frame
                                .events
                                .push(UiEvent::AssistantItems(ItemListEvent::Container(container)));
                        }
                    }
                });
            observe(
                ui,
                frame,
                "assistant.items.container",
                &response.response,
                view.container.title(),
                true,
            );
        },
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(rect(288.0, 25.0, 113.0, 20.0)),
        |ui| {
            super::shop_selector::draw(ui, frame, view.selected_shop);
        },
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(rect(24.0, 56.0, 377.0, 193.0)),
        |ui| {
            ui.set_clip_rect(rect(24.0, 56.0, 377.0, 193.0));
            super::list::draw(ui, frame, view);
        },
    );
    for (x, id, label, window) in [
        (56.0, "open-ranking", xlqy_core::tr!("查看排行"), WindowId::TopTen),
        (128.0, "open-shop", xlqy_core::tr!("打开商店"), WindowId::Shop),
        (200.0, "open-store", xlqy_core::tr!("打开仓库"), WindowId::Storage),
    ] {
        let response = ui.put(rect(x, 272.0, 67.0, 25.0), egui::Button::new(label));
        observe(
            ui,
            frame,
            &format!("assistant.items.{id}"),
            &response,
            label,
            true,
        );
        if response.clicked() {
            frame.events.push(UiEvent::OpenWindow(window));
        }
    }
    for (x, operation, id, label) in [
        (272.0, ItemOperation::Use, "use", xlqy_core::tr!("使用物品")),
        (344.0, ItemOperation::Sell, "sell", xlqy_core::tr!("出售物品")),
    ] {
        let enabled = view.container == ItemContainer::Bag && view.selected.is_some();
        let response = ui
            .scope_builder(
                egui::UiBuilder::new().max_rect(rect(x, 272.0, 67.0, 25.0)),
                |ui| {
                    ui.add_enabled(
                        enabled,
                        egui::Button::new(label).min_size(egui::vec2(67.0, 25.0) * s),
                    )
                },
            )
            .inner;
        observe(
            ui,
            frame,
            &format!("assistant.items.{id}"),
            &response,
            label,
            enabled,
        );
        if response.clicked() {
            if let Some(expected) = view.selected.clone() {
                frame
                    .events
                    .push(UiEvent::AssistantItems(ItemListEvent::Activate {
                        operation,
                        expected,
                    }));
            }
        }
        if !view.feedback.is_empty() {
            response.on_hover_text(&view.feedback);
        }
    }
}
