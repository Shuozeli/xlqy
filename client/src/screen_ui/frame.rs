use bevy_egui::egui;
use xlqy_testkit::{
    LogicalRect, UiComponentObservation, UiNodeKind, UiPaintTrace, UiPlacement, UiRenderNode,
    UiRenderTree,
};

use super::root::SourcePlane;

/// Shared renderer-neutral observation and input adapter for one egui frame.
/// Screen domains own their render plans; this type only owns common plumbing.
pub struct ScreenFrame<'a> {
    pub plane: SourcePlane,
    pub interactive_rects: &'a mut Vec<egui::Rect>,
    pub events: &'a mut Vec<crate::ui::UiEvent>,
    pub trace: &'a mut UiRenderTree,
    paint_order: u32,
}

impl<'a> ScreenFrame<'a> {
    pub fn new(
        plane: SourcePlane,
        interactive_rects: &'a mut Vec<egui::Rect>,
        events: &'a mut Vec<crate::ui::UiEvent>,
        trace: &'a mut UiRenderTree,
    ) -> Self {
        // A screen domain owns its own adapter, but paint order belongs to the
        // complete egui frame. Resetting this counter for every domain made
        // cross-window occlusion impossible to assert and allowed a wrong
        // hard-coded renderer order to look valid in the semantic trace.
        let paint_order = trace
            .nodes
            .iter()
            .filter_map(|node| node.computed_order)
            .max()
            .unwrap_or_default();
        Self {
            plane,
            interactive_rects,
            events,
            trace,
            paint_order,
        }
    }

    pub fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> egui::Rect {
        self.plane.rect(x, y, width, height)
    }

    /// Draw `body` on `plane` (a 界面缩放 placement of part of this view),
    /// then return to the current plane.
    pub fn with_plane<R>(&mut self, plane: SourcePlane, body: impl FnOnce(&mut Self) -> R) -> R {
        let previous = std::mem::replace(&mut self.plane, plane);
        let result = body(self);
        self.plane = previous;
        result
    }

    /// The trace observation of the current placement.
    fn placement(&self) -> Option<UiPlacement> {
        self.plane
            .placement()
            .map(|(factor, (x, y))| UiPlacement::from_f32(factor, x, y))
    }

    pub fn record(
        &mut self,
        id: impl Into<String>,
        parent: impl Into<String>,
        kind: UiNodeKind,
        source_rect: (f32, f32, f32, f32),
        paint: Vec<UiPaintTrace>,
        interaction: Option<&str>,
    ) {
        self.paint_order += 1;
        // The trace reports where the node is drawn on the 800x600 plane;
        // `components.placement` maps it back to the source layout.
        let source_rect = self.plane.to_base(source_rect);
        let placement = self.placement();
        self.trace.nodes.push(UiRenderNode {
            id: id.into(),
            parent_id: Some(parent.into()),
            kind,
            rect: Some(LogicalRect::from_f32(
                source_rect.0,
                source_rect.1,
                source_rect.2,
                source_rect.3,
            )),
            clip_rect: None,
            declared_z: Some(100),
            computed_order: Some(self.paint_order),
            trace_metadata_present: true,
            visible: true,
            paint,
            interaction: interaction.map(str::to_owned),
            components: UiComponentObservation {
                placement,
                ..UiComponentObservation::default()
            },
        });
    }

    pub fn interact(
        &mut self,
        ui: &mut egui::Ui,
        semantic_id: &str,
        rect: egui::Rect,
    ) -> egui::Response {
        self.interactive_rects.push(rect);
        ui.interact(rect, egui::Id::new(semantic_id), egui::Sense::click())
    }

    /// Claim a window's opaque input surface without assigning a product
    /// action to its background. Screen Areas themselves are click-through so
    /// two non-overlapping source windows remain independently interactive;
    /// this surface still prevents a top window's empty pixels from activating
    /// controls in a lower overlapping window.
    pub fn claim_surface(&mut self, ui: &mut egui::Ui, semantic_id: &str, rect: egui::Rect) {
        self.interactive_rects.push(rect);
        let _ = ui.interact(
            rect,
            egui::Id::new(format!("{semantic_id}.surface")),
            egui::Sense::click(),
        );
    }

    pub fn observe_image(&mut self, id: &str, uri: String, state: &str) {
        let Some(node) = self.trace.nodes.iter_mut().rev().find(|node| node.id == id) else {
            // Diagnostics only: never take the game down in release.
            debug_assert!(false, "image observation follows its semantic node: {}", id);
            return;
        };
        node.components.image_present = true;
        node.components.image_path = Some(uri);
        node.components.image_asset_state = Some(state.to_owned());
        node.components.image_mode = Some(xlqy_testkit::UiImageMode::Exact);
    }

    pub fn observe_image_size(&mut self, id: &str, size: [u32; 2]) {
        let Some(node) = self.trace.nodes.iter_mut().rev().find(|node| node.id == id) else {
            // Diagnostics only: never take the game down in release.
            debug_assert!(
                false,
                "image size observation follows its semantic node: {}",
                id
            );
            return;
        };
        node.components.image_decoded_size = Some(size);
    }

    /// Record the renderer's real pointer state for a semantic control.  This
    /// lets browser timelines prove hover and pressed behaviour independently
    /// of the control's click result.
    pub fn observe_interaction(&mut self, id: &str, hovered: bool, pressed: bool) {
        let Some(node) = self.trace.nodes.iter_mut().rev().find(|node| node.id == id) else {
            // Diagnostics only: never take the game down in release.
            debug_assert!(
                false,
                "interaction observation follows its semantic node: {}",
                id
            );
            return;
        };
        node.components.button_present = true;
        node.components.interaction_state = Some(
            if pressed {
                "Pressed"
            } else if hovered {
                "Hovered"
            } else {
                "None"
            }
            .to_owned(),
        );
    }

    pub fn resolve_geometry(
        &mut self,
        id: &str,
        paint_rect: Option<(f32, f32, f32, f32)>,
        hit_rect: Option<(f32, f32, f32, f32)>,
    ) {
        let plane = self.plane;
        let logical = |value: (f32, f32, f32, f32)| {
            let value = plane.to_base(value);
            LogicalRect::from_f32(value.0, value.1, value.2, value.3)
        };
        let Some(node) = self.trace.nodes.iter_mut().rev().find(|node| node.id == id) else {
            // Diagnostics only: never take the game down in release.
            debug_assert!(
                false,
                "geometry resolution follows its semantic node: {}",
                id
            );
            return;
        };
        node.components.resolved_paint_rect = paint_rect.map(logical);
        node.components.resolved_hit_rect = hit_rect.map(logical);
    }

    pub fn observe_text(&mut self, id: &str, value: &str, font_size: f32, size: egui::Vec2) {
        let Some(node) = self.trace.nodes.iter_mut().rev().find(|node| node.id == id) else {
            // Diagnostics only: never take the game down in release.
            debug_assert!(false, "text observation follows its semantic node: {}", id);
            return;
        };
        node.components.text_present = true;
        node.components.text_value = Some(value.to_owned());
        node.components.font_size = Some(format!("{font_size:.2}"));
        node.components.text_layout_size = Some([
            (size.x / self.plane.scale * 100.0).round() as i32,
            (size.y / self.plane.scale * 100.0).round() as i32,
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane() -> SourcePlane {
        SourcePlane::from_viewport(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)))
    }

    #[test]
    fn paint_order_continues_across_domain_adapters() {
        let mut interactive = Vec::new();
        let mut events = Vec::new();
        let mut trace = UiRenderTree::default();
        {
            let mut first = ScreenFrame::new(plane(), &mut interactive, &mut events, &mut trace);
            first.record(
                "window.Team",
                "ui.screen-tree",
                UiNodeKind::Window,
                (0.0, 0.0, 100.0, 100.0),
                Vec::new(),
                None,
            );
        }
        {
            let mut second = ScreenFrame::new(plane(), &mut interactive, &mut events, &mut trace);
            second.record(
                "window.UserData",
                "ui.screen-tree",
                UiNodeKind::Window,
                (10.0, 10.0, 100.0, 100.0),
                Vec::new(),
                None,
            );
        }
        assert_eq!(trace.nodes[0].computed_order, Some(1));
        assert_eq!(trace.nodes[1].computed_order, Some(2));
    }

    #[test]
    fn a_placed_node_traces_its_drawn_rect_and_its_placement() {
        // Arrange: the bottom bar at 80%.
        let mut interactive = Vec::new();
        let mut events = Vec::new();
        let mut trace = UiRenderTree::default();
        let placed = plane().with_ui_scale(0.8).place_bottom_bar();

        // Act
        {
            let mut frame = ScreenFrame::new(placed, &mut interactive, &mut events, &mut trace);
            frame.record("hud", "ui.screen-tree", UiNodeKind::Container, (0.0, 535.0, 800.0, 65.0), Vec::new(), None);
        }

        // Assert: drawn at (80, 548, 640, 52); the layout is still the source.
        assert_eq!(trace.nodes[0].rect, Some(LogicalRect::from_f32(80.0, 548.0, 640.0, 52.0)));
        assert!(trace.nodes[0].components.placement.is_some());
        let layout = trace.source_layout();
        assert_eq!(layout.nodes[0].rect, Some(LogicalRect::from_f32(0.0, 535.0, 800.0, 65.0)));
    }

    #[test]
    fn an_unplaced_node_traces_its_source_rect_without_a_placement() {
        // Arrange
        let mut interactive = Vec::new();
        let mut events = Vec::new();
        let mut trace = UiRenderTree::default();

        // Act
        {
            let mut frame = ScreenFrame::new(plane(), &mut interactive, &mut events, &mut trace);
            frame.record("hud", "ui.screen-tree", UiNodeKind::Container, (0.0, 535.0, 800.0, 65.0), Vec::new(), None);
        }

        // Assert
        assert_eq!(trace.nodes[0].rect, Some(LogicalRect::from_f32(0.0, 535.0, 800.0, 65.0)));
        assert_eq!(trace.nodes[0].components.placement, None);
    }
}
