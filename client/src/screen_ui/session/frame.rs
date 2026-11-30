use bevy_egui::egui;
use xlqy_testkit::{
    LogicalRect, UiComponentObservation, UiImageMode, UiNodeKind, UiPaintTrace, UiRenderNode,
    UiRenderTree,
};

use crate::screen_ui::root::SourcePlane;

pub struct SessionFrame<'a> {
    pub plane: SourcePlane,
    pub interactive: &'a mut Vec<egui::Rect>,
    pub events: &'a mut Vec<xlqy_app::SessionEvent>,
    pub trace: &'a mut UiRenderTree,
    order: u32,
}

impl<'a> SessionFrame<'a> {
    pub fn new(
        plane: SourcePlane,
        interactive: &'a mut Vec<egui::Rect>,
        events: &'a mut Vec<xlqy_app::SessionEvent>,
        trace: &'a mut UiRenderTree,
    ) -> Self {
        Self {
            plane,
            interactive,
            events,
            trace,
            order: 0,
        }
    }

    pub fn rect(&self, rect: (f32, f32, f32, f32)) -> egui::Rect {
        self.plane.rect(rect.0, rect.1, rect.2, rect.3)
    }

    pub fn record(
        &mut self,
        id: &str,
        parent: &str,
        kind: UiNodeKind,
        rect: (f32, f32, f32, f32),
        paint: Vec<UiPaintTrace>,
        interaction: Option<&str>,
    ) {
        self.order += 1;
        self.trace.nodes.push(UiRenderNode {
            id: id.into(),
            parent_id: Some(parent.into()),
            kind,
            rect: Some(LogicalRect::from_f32(rect.0, rect.1, rect.2, rect.3)),
            clip_rect: None,
            declared_z: Some(200),
            computed_order: Some(self.order),
            trace_metadata_present: true,
            visible: true,
            paint,
            interaction: interaction.map(str::to_owned),
            components: UiComponentObservation::default(),
        });
    }

    pub fn image(
        &mut self,
        ui: &egui::Ui,
        id: &str,
        parent: &str,
        asset_id: &str,
        uri: String,
        rect: (f32, f32, f32, f32),
    ) {
        let state = super::assets::paint(ui, uri.clone(), self.rect(rect));
        self.record(
            id,
            parent,
            UiNodeKind::Image,
            rect,
            vec![UiPaintTrace::Image {
                asset_id: asset_id.into(),
                mode: UiImageMode::Exact,
            }],
            None,
        );
        if let Some(node) = self.trace.nodes.last_mut() {
            node.components.image_present = true;
            node.components.image_path = Some(uri);
            node.components.image_asset_state = Some(state.into());
            node.components.image_mode = Some(UiImageMode::Exact);
        }
    }

    pub fn button(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        parent: &str,
        rect: (f32, f32, f32, f32),
        label: &str,
        enabled: bool,
        selected: bool,
        event: xlqy_app::SessionEvent,
    ) -> egui::Response {
        let screen_rect = self.rect(rect);
        self.interactive.push(screen_rect);
        let response = ui.interact(screen_rect, egui::Id::new(id), egui::Sense::click());
        let fill = if selected {
            egui::Color32::from_rgba_unmultiplied(153, 116, 37, 185)
        } else if response.hovered() && enabled {
            egui::Color32::from_rgba_unmultiplied(53, 83, 70, 220)
        } else {
            egui::Color32::from_rgba_unmultiplied(9, 24, 23, 190)
        };
        ui.painter().rect_filled(screen_rect, 1.0, fill);
        ui.painter().rect_stroke(
            screen_rect,
            1.0,
            egui::Stroke::new(
                self.plane.scale,
                if selected {
                    egui::Color32::GOLD
                } else {
                    egui::Color32::from_rgb(197, 203, 164)
                },
            ),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            screen_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            crate::screen_ui::fonts::source(self.plane.scale),
            if enabled {
                egui::Color32::WHITE
            } else {
                egui::Color32::GRAY
            },
        );
        if response.clicked() && enabled {
            self.events.push(event);
        }
        self.record(
            id,
            parent,
            UiNodeKind::Button,
            rect,
            vec![UiPaintTrace::Text {
                value: label.into(),
                role: "session.button".into(),
                font_size_centi: 1200,
                color: if enabled { "ui.text" } else { "ui.disabled" }.into(),
            }],
            enabled.then_some("click"),
        );
        if let Some(node) = self.trace.nodes.last_mut() {
            node.components.button_present = true;
            node.components.interaction_disabled = !enabled;
            node.components.interaction_state = Some(
                if response.is_pointer_button_down_on() {
                    "Pressed"
                } else if response.hovered() {
                    "Hovered"
                } else {
                    "None"
                }
                .into(),
            );
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_records_its_declared_session_parent() {
        // Arrange
        let context = egui::Context::default();
        let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        ));
        let mut interactions = Vec::new();
        let mut events = Vec::new();
        let mut trace = UiRenderTree::default();

        // Act
        let _ = context.run_ui(Default::default(), |ui| {
            let mut frame = SessionFrame::new(plane, &mut interactions, &mut events, &mut trace);
            frame.button(
                ui,
                "session.login.submit",
                "session.login.panel",
                (10.0, 10.0, 80.0, 20.0),
                "登录",
                true,
                false,
                xlqy_app::SessionEvent::SubmitLogin,
            );
        });

        // Assert
        let button = trace
            .nodes
            .iter()
            .find(|node| node.id == "session.login.submit")
            .expect("button observation");
        assert_eq!(button.parent_id.as_deref(), Some("session.login.panel"));
    }
}
