use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{assistant::chat::Edit, AssistantModel, AssistantTab, UiEvent};
use xlqy_testkit::UiRenderTree;

fn render(
    ctx: &egui::Context,
    tab: AssistantTab,
    enabled: bool,
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut model = AssistantModel::default();
    model.window.position = [182, 117];
    model.runtime.selected_tab = tab;
    let data = xlqy_core::project_assistant(&model);
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = enabled;
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = ctx.run_ui(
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
            super::super::window::draw(ctx, &mut frame, &Default::default(), &data, &server);
            ctx.move_to_top(crate::screen_ui::root::window_layer_id(
                xlqy_core::WindowId::Assistant,
            ));
        },
    );
    (trace, events)
}
fn point(trace: &UiRenderTree, id: &str) -> egui::Pos2 {
    let r = trace
        .nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .rect
        .as_ref()
        .unwrap();
    egui::pos2(
        (r.x + r.width / 2) as f32 / 100.0,
        (r.y + r.height / 2) as f32 / 100.0,
    )
}
fn click(ctx: &egui::Context, tab: AssistantTab, enabled: bool, pos: egui::Pos2) -> Vec<UiEvent> {
    render(ctx, tab, enabled, vec![egui::Event::PointerMoved(pos)]);
    [true, false]
        .into_iter()
        .flat_map(|pressed| {
            render(
                ctx,
                tab,
                enabled,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            )
            .1
        })
        .collect()
}

#[test]
fn full_window_channel_picker_emits_each_of_five_source_channels() {
    for channel in 0..5 {
        // Arrange
        let ctx = egui::Context::default();
        render(&ctx, AssistantTab::Chat, true, vec![]);
        let (trace, _) = render(&ctx, AssistantTab::Chat, true, vec![]);
        click(
            &ctx,
            AssistantTab::Chat,
            true,
            point(&trace, "assistant.chat.channel"),
        );
        let (popup, _) = render(&ctx, AssistantTab::Chat, true, vec![]);
        // Act
        let events = click(
            &ctx,
            AssistantTab::Chat,
            true,
            point(&popup, &format!("assistant.chat.channel.{channel}")),
        );
        // Assert
        assert!(events
            .iter()
            .any(|e| matches!(e,UiEvent::AssistantChat(Edit::Channel(c)) if *c==channel)));
        assert!(!popup
            .nodes
            .iter()
            .any(|n| n.id == "assistant.chat.channel.5"));
    }
}

#[test]
fn memo_keyboard_input_emits_typed_lines_without_sending_chat() {
    // Arrange
    let ctx = egui::Context::default();
    render(&ctx, AssistantTab::Chat, true, vec![]);
    let (trace, _) = render(&ctx, AssistantTab::Chat, true, vec![]);
    click(
        &ctx,
        AssistantTab::Chat,
        true,
        point(&trace, "assistant.chat.lines"),
    );
    // Act
    let (_, events) = render(
        &ctx,
        AssistantTab::Chat,
        true,
        vec![egui::Event::Text("甲\n\n乙".into())],
    );
    // Assert
    assert!(events
        .iter()
        .any(|e| matches!(e,UiEvent::AssistantChat(Edit::Lines(text)) if text=="甲\n\n乙")));
}

#[test]
fn basic_master_toggle_is_disabled_until_server_config_is_loaded() {
    for enabled in [false, true] {
        // Arrange
        let ctx = egui::Context::default();
        render(&ctx, AssistantTab::Basic, enabled, vec![]);
        let (trace, _) = render(&ctx, AssistantTab::Basic, enabled, vec![]);
        // Act
        let events = click(
            &ctx,
            AssistantTab::Basic,
            enabled,
            point(&trace, "assistant.chat.master"),
        );
        // Assert
        assert_eq!(
            events
                .iter()
                .any(|e| matches!(e, UiEvent::AssistantChat(Edit::Enabled(false)))),
            enabled
        );
    }
}

#[test]
fn source_chat_channel_keeps_the_dfm_81_by_20_hit_region() {
    // Arrange
    let ctx = egui::Context::default();

    // Act
    let (trace, _) = render(&ctx, AssistantTab::Chat, true, vec![]);

    // Assert: Assistant.dfm ComboBox05 is exactly 81x20.
    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.chat.channel")
        .unwrap()
        .rect
        .as_ref()
        .unwrap();
    assert_eq!((rect.width, rect.height), (8_100, 2_000));
}
