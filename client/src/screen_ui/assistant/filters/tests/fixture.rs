use crate::screen_ui::{frame::ScreenFrame, hud, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{AssistantModel, AssistantTab, UiEvent, UiModel, WindowId};
use xlqy_testkit::UiRenderTree;

pub(super) struct Fixture {
    pub ctx: egui::Context,
    pub model: UiModel,
    pub server: crate::assistant::AssistantServerStatus,
    pub trace: UiRenderTree,
    pub rects: Vec<egui::Rect>,
}

impl Fixture {
    pub fn new() -> Self {
        let mut fixture = Self {
            ctx: Default::default(),
            model: Default::default(),
            server: Default::default(),
            trace: Default::default(),
            rects: vec![],
        };
        fixture.server.config_editor.apply_server(
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            31,
            Default::default(),
        );
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "xlqy-cjk".into(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/fonts/cjk.ttf"
            )))),
        );
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .get_mut(&family)
                .unwrap()
                .insert(0, "xlqy-cjk".into());
        }
        fixture.ctx.set_fonts(fonts);
        fixture.frame(vec![]);
        fixture.frame(vec![]);
        fixture
    }

    pub fn frame(&mut self, input: Vec<egui::Event>) -> Vec<UiEvent> {
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        let mut assistant = AssistantModel::default();
        assistant.window.position = [182, 117];
        assistant.runtime.selected_tab = AssistantTab::Filters;
        let data = xlqy_core::project_assistant(&assistant);
        let mut events = vec![];
        self.trace = Default::default();
        self.rects.clear();
        let modifiers = input
            .iter()
            .find_map(|event| {
                if let egui::Event::Key { modifiers, .. } = event {
                    Some(*modifiers)
                } else {
                    None
                }
            })
            .unwrap_or_default();
        let _ = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: input,
                modifiers,
                ..Default::default()
            },
            |_| {
                hud::draw(
                    &self.ctx,
                    plane,
                    &Default::default(),
                    &self.model,
                    &Default::default(),
                    0.0,
                    &Default::default(),
                    &hud::location::HudLocation {
                        map: String::new(),
                        position: (0.0, 0.0),
                        search: None,
                    },
                    &Default::default(),
                    &mut self.rects,
                    &mut events,
                    &mut self.trace,
                );
                let mut frame =
                    ScreenFrame::new(plane, &mut self.rects, &mut events, &mut self.trace);
                super::super::super::window::draw(
                    &self.ctx,
                    &mut frame,
                    &Default::default(),
                    &data,
                    &self.server,
                );
                self.ctx
                    .move_to_top(crate::screen_ui::root::window_layer_id(WindowId::Assistant));
            },
        );
        for event in events.iter().cloned() {
            match event {
                UiEvent::AssistantFilters(command) => {
                    self.server.config_editor.edit_filters(command)
                }
                other => {
                    xlqy_core::reduce(&mut self.model, other);
                }
            }
        }
        events
    }

    pub fn rect(&self, id: &str) -> egui::Rect {
        let r = self
            .trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .rect
            .as_ref()
            .unwrap();
        egui::Rect::from_min_size(
            egui::pos2(r.x as f32 / 100.0, r.y as f32 / 100.0),
            egui::vec2(r.width as f32 / 100.0, r.height as f32 / 100.0),
        )
    }
    pub fn click(&mut self, id: &str) -> Vec<UiEvent> {
        let pos = self.rect(id).center();
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        let mut events = vec![];
        for pressed in [true, false] {
            events.extend(self.frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }]));
        }
        events
    }
}

pub(super) fn key(key: egui::Key, pressed: bool) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: Default::default(),
    }
}
