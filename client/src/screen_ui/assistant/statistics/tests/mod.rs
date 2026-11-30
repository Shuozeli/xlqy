use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{
    assistant::statistics::{Action, NamedCount, Snapshot},
    AssistantModel, AssistantTab, UiEvent,
};
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

fn render(
    context: &egui::Context,
    input: Vec<egui::Event>,
    ready: bool,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut model = AssistantModel::default();
    model.runtime.selected_tab = AssistantTab::Statistics;
    let data = xlqy_core::project_assistant(&model);
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.synchronized = ready;
    server.statistics_ready = ready;
    server.statistics.0 = Snapshot {
        sequence: 5,
        running_ms: 61000,
        experience: -7,
        numen: 8,
        pickup_attempts: 1,
        named_items: vec![NamedCount {
            name: "铁矿".into(),
            amount: 2,
        }],
        named_kills: vec![NamedCount {
            name: "山贼".into(),
            amount: 3,
        }],
        named_uses: vec![NamedCount {
            name: "药品".into(),
            amount: 4,
        }],
        ..Default::default()
    };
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
            super::super::window::draw(context, &mut frame, &Default::default(), &data, &server);
            context.move_to_top(crate::screen_ui::root::window_layer_id(
                xlqy_core::WindowId::Assistant,
            ));
        },
    );
    (trace, events)
}

fn center(trace: &UiRenderTree, id: &str) -> egui::Pos2 {
    let r = trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .rect
        .as_ref()
        .unwrap();
    egui::pos2(
        (r.x + r.width / 2) as f32 / 100.0,
        (r.y + r.height / 2) as f32 / 100.0,
    )
}

fn click(context: &egui::Context, id: &str, ready: bool) -> Vec<UiEvent> {
    render(context, Vec::new(), ready);
    let trace = render(context, Vec::new(), ready).0;
    let pos = center(&trace, id);
    render(context, vec![egui::Event::PointerMoved(pos)], ready);
    let mut outgoing = Vec::new();
    for pressed in [true, false] {
        outgoing.extend(
            render(
                context,
                vec![egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                }],
                ready,
            )
            .1,
        );
    }
    outgoing
}

#[test]
fn source_page_renders_real_memo_lines_and_keeps_controls_outside_scroll_region() {
    // Arrange
    let context = egui::Context::default();
    // Act
    let trace = render(&context, Vec::new(), true).0;
    // Assert
    for (id, text) in [
        ("running", "运行时间：0小时1分1秒"),
        ("experience", "获得经验：-7"),
        ("numen", "获得元神：8"),
        ("pickup", "拾取数量：1"),
        ("items.0", "铁矿：2个"),
        ("named_kills.0", "山贼：3个"),
        ("uses.0", "药品：4个"),
    ] {
        let node = trace
            .nodes
            .iter()
            .find(|node| node.id == format!("assistant.statistics.{id}"))
            .unwrap();
        assert!(node
            .paint
            .iter()
            .any(|paint| matches!(paint, UiPaintTrace::Text {value,..} if value == text)));
        assert!(node.clip_rect.is_some());
    }
    let memo = trace
        .nodes
        .iter()
        .find(|n| n.id == "assistant.statistics.memo")
        .unwrap()
        .rect
        .as_ref()
        .unwrap();
    let page = trace
        .nodes
        .iter()
        .find(|n| n.id == "assistant.page")
        .unwrap()
        .rect
        .as_ref()
        .unwrap();
    assert_eq!((memo.width, memo.height), (37700, 22500));
    let autosave = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.statistics.autosave")
        .unwrap()
        .rect
        .as_ref()
        .unwrap();
    assert_eq!((autosave.width, autosave.height), (13700, 1700));
    for id in ["refresh", "clear"] {
        let node = trace
            .nodes
            .iter()
            .find(|n| n.id == format!("assistant.statistics.{id}"))
            .unwrap();
        let r = node.rect.as_ref().unwrap();
        assert!(r.y >= memo.y + memo.height && r.y + r.height <= page.y + page.height);
        assert!(r.x + r.width <= page.x + page.width);
    }
}

#[test]
fn each_source_statistics_button_emits_its_distinct_actual_pointer_intent() {
    for (id, expected) in [("refresh", Action::Refresh), ("clear", Action::Clear)] {
        // Arrange
        let context = egui::Context::default();
        // Act
        let events = click(&context, &format!("assistant.statistics.{id}"), true);
        // Assert
        assert!(
            matches!(events.as_slice(), [UiEvent::AssistantStatistics(actual)] if *actual == expected)
        );
    }
}

#[test]
fn uninitialized_controls_and_unbound_source_autosave_do_not_emit_commands() {
    for id in ["refresh", "clear", "autosave"] {
        // Arrange
        let context = egui::Context::default();
        // Act
        let events = click(&context, &format!("assistant.statistics.{id}"), false);
        // Assert
        assert!(events.is_empty());
    }
    assert!(click(
        &egui::Context::default(),
        "assistant.statistics.autosave",
        true
    )
    .is_empty());
}

#[test]
fn source_autosave_checkbox_toggles_like_an_ordinary_control() {
    // Arrange: Assistant.dfm:1805-1812 CheckBox39 is enabled.
    let context = egui::Context::default();

    // Act
    let events = click(&context, "assistant.statistics.autosave", true);

    // Assert
    assert!(events.is_empty());
    let checked = context.data(|data| {
        data.get_temp::<bool>(egui::Id::new("assistant.statistics.autosave.checked"))
    });
    assert_eq!(checked, Some(true));
}

#[test]
fn memo_real_wheel_reveals_named_use_list_without_moving_refresh_button() {
    // Arrange
    let context = egui::Context::default();
    render(&context, Vec::new(), true);
    let before = render(&context, Vec::new(), true).0;
    let pos = center(&before, "assistant.statistics.memo");
    render(&context, vec![egui::Event::PointerMoved(pos)], true);
    // Act
    render(
        &context,
        vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            phase: egui::TouchPhase::Move,
            delta: egui::vec2(0.0, -600.0),
            modifiers: Default::default(),
        }],
        true,
    );
    for _ in 0..20 {
        render(&context, Vec::new(), true);
    }
    let after = render(&context, Vec::new(), true).0;
    // Assert
    assert!(
        after
            .nodes
            .iter()
            .find(|n| n.id == "assistant.statistics.uses.0")
            .unwrap()
            .visible
    );
    assert_eq!(
        center(&before, "assistant.statistics.refresh"),
        center(&after, "assistant.statistics.refresh")
    );
}
