use bevy_egui::egui;
use xlqy_core::{AssistantModel, AssistantTab, ChatFocus, UiEvent, UiModel, WindowId};

use crate::screen_ui::{frame::ScreenFrame, hud, root::SourcePlane};

struct Fixture {
    ctx: egui::Context,
    model: UiModel,
    server: crate::assistant::AssistantServerStatus,
}

impl Fixture {
    fn new() -> Self {
        let mut server = crate::assistant::AssistantServerStatus::default();
        server.config_editor.initialized = true;
        let mut fixture = Self {
            ctx: Default::default(),
            model: Default::default(),
            server,
        };
        // egui default_fonts is disabled in this app. Match root's real font:
        // without glyphs the test galley clamps every ASCII cursor to zero.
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
        // Focus the real assistant Memo; HUD is always drawn first, as in root.
        fixture
            .ctx
            .memory_mut(|m| m.request_focus(egui::Id::new("assistant.chat.lines")));
        fixture.frame(vec![]);
        fixture
    }

    fn frame(&mut self, input: Vec<egui::Event>) -> Vec<UiEvent> {
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        let mut assistant = AssistantModel::default();
        assistant.window.position = [182, 117];
        assistant.runtime.selected_tab = AssistantTab::Chat;
        let data = xlqy_core::project_assistant(&assistant);
        let mut events = Vec::new();
        let modifiers = input
            .iter()
            .find_map(|event| match event {
                egui::Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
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
                let mut rects = Vec::new();
                let mut trace = Default::default();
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
                    &mut rects,
                    &mut events,
                    &mut trace,
                );
                let mut frame = ScreenFrame::new(plane, &mut rects, &mut events, &mut trace);
                super::super::window::draw(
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
            if let UiEvent::AssistantChat(edit) = event {
                self.server.config_editor.edit_chat(edit);
            } else {
                xlqy_core::reduce(&mut self.model, event);
            }
        }
        events
    }
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn real_enter_keeps_assistant_memo_focus_and_blank_lines_with_hud_present() {
    // Arrange: no paste; the second line includes keys used by world shortcuts.
    let mut fixture = Fixture::new();
    fixture.frame(vec![egui::Event::Text("First".into())]);
    // Act: Enter, blank line, then another typed line across separate frames.
    let mut emitted = Vec::new();
    for input in [
        vec![key(egui::Key::Enter, Default::default())],
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: Some(egui::Key::Enter),
            pressed: false,
            repeat: false,
            modifiers: Default::default(),
        }],
        vec![key(egui::Key::Enter, Default::default())],
        vec![egui::Event::Text("Bef".into())],
    ] {
        emitted.extend(fixture.frame(input));
    }
    // Assert: neither HUD submission/focus nor a world-input release is allowed.
    assert_eq!(
        fixture.server.config_editor.draft.chat.lines,
        ["First", "", "Bef"]
    );
    assert_eq!(
        fixture.ctx.memory(|m| m.focused()),
        Some(egui::Id::new("assistant.chat.lines"))
    );
    assert!(fixture.ctx.egui_wants_keyboard_input());
    assert_eq!(fixture.model.chat_focus, ChatFocus::None);
    assert!(!emitted.iter().any(|e| matches!(
        e,
        UiEvent::ChatSubmit(_) | UiEvent::ChatFocus(ChatFocus::Draft)
    )));
}

#[test]
fn another_editor_owns_alt_channel_keys_even_with_stale_hud_focus() {
    // Arrange: a queued HUD focus projection must not override live egui focus.
    let mut fixture = Fixture::new();
    fixture.model.chat_focus = ChatFocus::Draft;
    // Act
    let events = fixture.frame(vec![key(egui::Key::Num3, egui::Modifiers::ALT)]);
    // Assert
    assert!(!events.iter().any(|e| matches!(e, UiEvent::ChatChannel(_))));
    assert_eq!(
        fixture.ctx.memory(|m| m.focused()),
        Some(egui::Id::new("assistant.chat.lines"))
    );
}
