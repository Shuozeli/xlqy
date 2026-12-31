use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{
    assistant::window::{WindowCommand, WindowEvent},
    AssistantModel, AssistantTab, UiEvent,
};
use xlqy_testkit::UiRenderTree;

mod waits;

fn render_with_server(
    context: &egui::Context,
    position: [i32; 2],
    input: Vec<egui::Event>,
    server: &crate::assistant::AssistantServerStatus,
) -> (UiRenderTree, Vec<UiEvent>) {
    render_tab(context, position, input, server, AssistantTab::Items)
}

fn render_tab(
    context: &egui::Context,
    position: [i32; 2],
    input: Vec<egui::Event>,
    server: &crate::assistant::AssistantServerStatus,
    tab: AssistantTab,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut model = AssistantModel::default();
    model.window.position = position;
    model.runtime.selected_tab = tab;
    let data = xlqy_core::project_assistant(&model);
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |_| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(
                SourcePlane::from_viewport(bounds),
                &mut interactive,
                &mut events,
                &mut trace,
            );
            super::draw(context, &mut frame, &Default::default(), &data, server);
            context.move_to_top(crate::screen_ui::root::window_layer_id(
                xlqy_core::WindowId::Assistant,
            ));
        },
    );
    (trace, events)
}

fn render(
    context: &egui::Context,
    position: [i32; 2],
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = true;
    render_with_server(context, position, input, &server)
}

#[test]
fn source_client_size_and_item_buttons_translate_with_window() {
    for position in [[182, 117], [3, 22], [362, 231]] {
        // Arrange
        let context = egui::Context::default();
        // Act
        let (trace, _) = render(&context, position, Vec::new());
        // Assert
        let client = trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.client")
            .unwrap()
            .rect
            .as_ref()
            .unwrap();
        assert_eq!((client.width, client.height), (43500, 36600));
        let apply = trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.save")
            .unwrap()
            .rect
            .as_ref()
            .unwrap();
        assert_eq!(
            (apply.x, apply.y, apply.width, apply.height),
            (
                (position[0] + 270) * 100,
                (position[1] + 336) * 100,
                7500,
                2500,
            )
        );
        let close = trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.close")
            .unwrap()
            .rect
            .as_ref()
            .unwrap();
        assert_eq!(
            (close.x, close.y, close.width, close.height),
            (
                (position[0] + 350) * 100,
                (position[1] + 336) * 100,
                7500,
                2500,
            )
        );
        let start = trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.start")
            .unwrap()
            .rect
            .as_ref()
            .unwrap();
        assert_eq!(
            (start.x, start.y, start.width, start.height),
            (
                (position[0] + 8) * 100,
                (position[1] + 340) * 100,
                22500,
                1700,
            )
        );
        let ranking = trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.items.open-ranking")
            .unwrap()
            .rect
            .as_ref()
            .unwrap();
        assert_eq!(
            (ranking.x, ranking.y),
            ((position[0] + 4 + 56) * 100, (position[1] + 24 + 272) * 100)
        );
    }
}

#[test]
fn apply_settings_is_a_typed_intent_not_an_immediate_close() {
    // Arrange
    let context = egui::Context::default();
    let pos = [182, 117];
    let point = egui::pos2(490.0, 465.0);
    render(&context, pos, Vec::new());
    render(&context, pos, Vec::new());
    render(&context, pos, vec![egui::Event::PointerMoved(point)]);
    // Act
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render(
                &context,
                pos,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            )
            .1,
        );
    }
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::AssistantWindow(WindowEvent::Command(
            WindowCommand::Apply
        ))]
    ));
}

#[test]
fn conflicted_settings_replace_apply_with_a_real_reload_pointer_target() {
    // Arrange
    let context = egui::Context::default();
    let position = [182, 117];
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = true;
    server.config_editor.conflict = true;
    let (trace, _) = render_with_server(&context, position, Vec::new(), &server);
    let reload = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.reload")
        .and_then(|node| node.rect.as_ref())
        .expect("conflict reload control");
    assert!(!trace.nodes.iter().any(|node| node.id == "assistant.save"));
    let point = egui::pos2(
        (reload.x + reload.width / 2) as f32 / 100.0,
        (reload.y + reload.height / 2) as f32 / 100.0,
    );
    render_with_server(&context, position, Vec::new(), &server);
    render_with_server(
        &context,
        position,
        vec![egui::Event::PointerMoved(point)],
        &server,
    );

    // Act
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render_with_server(
                &context,
                position,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                &server,
            )
            .1,
        );
    }

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::AssistantWindow(WindowEvent::Command(
            WindowCommand::Reload
        ))]
    ));
}

#[test]
fn suspended_running_checkbox_emits_an_explicit_stop_intent() {
    // Arrange: death suspends an active source assistant without making the
    // stop control unavailable.
    let context = egui::Context::default();
    let position = [182, 117];
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        1,
        Default::default(),
    );
    server.apply_runtime(3, 5, 1, 8, true, 0, String::new(), String::new());
    let (trace, _) = render_with_server(&context, position, Vec::new(), &server);
    let stop = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.stop")
        .and_then(|node| node.rect.as_ref())
        .expect("running assistant stop control");
    let point = egui::pos2(
        (stop.x + stop.width / 2) as f32 / 100.0,
        (stop.y + stop.height / 2) as f32 / 100.0,
    );
    render_with_server(&context, position, Vec::new(), &server);
    render_with_server(
        &context,
        position,
        vec![egui::Event::PointerMoved(point)],
        &server,
    );
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render_with_server(
                &context,
                position,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                &server,
            )
            .1,
        );
    }

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::AssistantWindow(WindowEvent::Command(
            WindowCommand::Run(false)
        ))]
    ));
}

#[test]
fn source_exchange_started_from_idle_keeps_run_checkbox_unchecked() {
    // Arrange: Assistant.cpp Button5Click sets m_Running/emSwapItem without
    // touching RunCheck. It remains unchecked until the user explicitly starts
    // ordinary assistance via that checkbox.
    let context = egui::Context::default();
    let position = [182, 117];
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        1,
        Default::default(),
    );
    server.apply_runtime(3, 5, 1, 12, false, 0, String::new(), String::new());
    let (trace, _) = render_with_server(&context, position, Vec::new(), &server);
    let start = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.start")
        .and_then(|node| node.rect.as_ref())
        .expect("source RunCheck remains unchecked during exchange");
    let point = egui::pos2(
        (start.x + start.width / 2) as f32 / 100.0,
        (start.y + start.height / 2) as f32 / 100.0,
    );
    render_with_server(&context, position, Vec::new(), &server);
    render_with_server(
        &context,
        position,
        vec![egui::Event::PointerMoved(point)],
        &server,
    );

    // Act
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render_with_server(
                &context,
                position,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                &server,
            )
            .1,
        );
    }

    // Assert: source Run() switches emSwapItem to emNormal here, it does not
    // take the unchecked checkbox as a request to stop the whole assistant.
    assert!(matches!(
        events.as_slice(),
        [UiEvent::AssistantWindow(WindowEvent::Command(
            WindowCommand::Run(true)
        ))]
    ));
}

#[test]
fn title_drag_emits_new_position_without_mutating_renderer_owned_state() {
    // Arrange
    let context = egui::Context::default();
    let pos = [182, 117];
    let start = egui::pos2(240.0, 107.0);
    render(&context, pos, Vec::new());
    render(&context, pos, Vec::new());
    render(&context, pos, vec![egui::Event::PointerMoved(start)]);
    render(
        &context,
        pos,
        vec![egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
    );
    // Act
    let (_, events) = render(
        &context,
        pos,
        vec![egui::Event::PointerMoved(start + egui::vec2(30.0, 20.0))],
    );
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::AssistantWindow(WindowEvent::MoveTo {
            x: 212,
            y: 137
        })]
    ));
}

#[test]
fn native_close_decoration_is_two_drawn_strokes_not_a_missing_font_glyph() {
    // Arrange
    let context = egui::Context::default();
    let rect = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(15.0, 14.0));
    // Act
    let output = context.run_ui(Default::default(), |_| {
        super::controls::close_icon(
            &context.layer_painter(egui::LayerId::background()),
            rect,
            1.0,
        );
    });
    // Assert
    let segments: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| {
            if let egui::epaint::Shape::LineSegment { points, .. } = &shape.shape {
                Some(*points)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        segments,
        vec![
            [egui::pos2(24.0, 24.0), egui::pos2(31.0, 30.0)],
            [egui::pos2(31.0, 24.0), egui::pos2(24.0, 30.0)],
        ]
    );
}
