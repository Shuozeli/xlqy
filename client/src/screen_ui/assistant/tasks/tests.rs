use super::*;
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{
    assistant::tasks::{TaskPageEvent, TaskPageView, TaskRowView},
    UiEvent,
};
use xlqy_testkit::UiRenderTree;

fn render(
    ctx: &egui::Context,
    view: &TaskPageView,
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |_| {
            egui::Area::new("tasks-test".into())
                .fixed_pos(egui::Pos2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_size(egui::vec2(427.0, 301.0));
                    let mut frame = ScreenFrame::new(
                        SourcePlane::from_viewport(bounds),
                        &mut interactive,
                        &mut events,
                        &mut trace,
                    );
                    draw(ui, &mut frame, view);
                });
        },
    );
    (trace, events)
}
fn click(view: &TaskPageView, id: &str) -> Vec<UiEvent> {
    let ctx = egui::Context::default();
    render(&ctx, view, Vec::new());
    let (trace, _) = render(&ctx, view, Vec::new());
    let node = trace.nodes.iter().find(|n| n.id == id).unwrap();
    assert!(node.visible);
    let r = node.rect.as_ref().unwrap();
    let pos = egui::pos2(
        (r.x as f32 + r.width as f32 / 2.0) / 100.0,
        (r.y as f32 + r.height as f32 / 2.0) / 100.0,
    );
    render(&ctx, view, vec![egui::Event::PointerMoved(pos)]);
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render(
                &ctx,
                view,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            )
            .1,
        );
    }
    events
}
fn fixture() -> TaskPageView {
    TaskPageView {
        listed_map: "杭州城".into(),
        npc_names: vec!["山鸡".into(), "刘香".into()],
        can_refresh: true,
        rows: vec![TaskRowView {
            name: "任务".into(),
            level: 80,
            npc: "刘香".into(),
            completed: Some(7),
        }],
        ..Default::default()
    }
}
#[test]
fn npc_click_emits_selection_not_navigation() {
    // Arrange
    let view = fixture();
    // Act
    let events = click(&view, "assistant.tasks.npc.0");
    // Assert
    assert!(
        matches!(events.as_slice(),[UiEvent::AssistantTasks(TaskPageEvent::Select{map,name})] if map=="杭州城" && name=="山鸡")
    );
}
#[test]
fn navigate_without_selection_is_disabled() {
    // Arrange
    let view = fixture();
    // Act
    let events = click(&view, "assistant.tasks.navigate");
    // Assert
    assert!(events.is_empty());
}
#[test]
fn navigate_emits_captured_map_and_selected_name_only() {
    // Arrange
    let mut view = fixture();
    view.selected = Some("山鸡".into());
    // Act
    let events = click(&view, "assistant.tasks.navigate");
    // Assert
    assert!(
        matches!(events.as_slice(),[UiEvent::AssistantTasks(TaskPageEvent::Navigate{map,name})] if map=="杭州城" && name=="山鸡")
    );
}
#[test]
fn refresh_emits_own_event() {
    // Arrange
    let view = fixture();
    // Act
    let events = click(&view, "assistant.tasks.refresh");
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::AssistantTasks(TaskPageEvent::Refresh)]
    ));
}
#[test]
fn long_lists_clip_without_moving_source_buttons() {
    // Arrange
    let mut view = fixture();
    view.npc_names = (0..100).map(|i| format!("NPC{i}")).collect();
    view.rows = vec![view.rows[0].clone(); 100];
    let ctx = egui::Context::default();
    render(&ctx, &view, Vec::new());
    // Act
    let (trace, _) = render(&ctx, &view, Vec::new());
    // Assert
    let button = trace
        .nodes
        .iter()
        .find(|n| n.id == "assistant.tasks.navigate")
        .unwrap();
    assert!(button.visible);
    assert_eq!(button.rect.as_ref().unwrap().y, 25600);
    assert!(
        !trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.tasks.npc.99")
            .unwrap()
            .visible
    );
    assert!(
        !trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.tasks.row.99.0")
            .unwrap()
            .visible
    );
}

#[test]
fn npc_wheel_reveals_later_rows_without_scrolling_task_table() {
    // Arrange: long contents alone only prove clipping, not scrolling.
    let mut view = fixture();
    view.npc_names = (0..100).map(|i| format!("NPC{i}")).collect();
    view.rows = vec![view.rows[0].clone(); 100];
    let ctx = egui::Context::default();
    for _ in 0..3 {
        render(&ctx, &view, Vec::new());
    }
    let point = egui::pos2(325.0, 140.0);
    render(&ctx, &view, vec![egui::Event::PointerMoved(point)]);
    // Act
    render(
        &ctx,
        &view,
        vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -600.0),
            phase: egui::TouchPhase::Move,
            modifiers: Default::default(),
        }],
    );
    for _ in 0..20 {
        render(&ctx, &view, Vec::new());
    }
    let (trace, _) = render(&ctx, &view, Vec::new());
    // Assert
    assert!(
        !trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.tasks.npc.0")
            .unwrap()
            .visible
    );
    assert!(trace
        .nodes
        .iter()
        .filter(|n| n.visible && n.id.starts_with("assistant.tasks.npc."))
        .any(|n| n.id.rsplit('.').next().unwrap().parse::<usize>().unwrap() > 15));
    assert!(
        trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.tasks.row.0.0")
            .unwrap()
            .visible
    );
    assert!(
        trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.tasks.navigate")
            .unwrap()
            .visible
    );
}

#[test]
fn full_source_window_at_nonzero_origin_accepts_npc_wheel() {
    // Arrange: exercise the actual Assistant Area, not an origin-zero stand-in.
    let ctx = egui::Context::default();
    let world = xlqy_core::WorldSnapshot::default();
    let mut data = xlqy_core::project_assistant(&xlqy_core::AssistantModel::default());
    data.selected_tab = xlqy_core::AssistantTab::Tasks;
    data.tasks = fixture();
    data.tasks.npc_names = (0..100).map(|i| format!("NPC{i}")).collect();
    let run = |input: Vec<egui::Event>| {
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let mut interactive = Vec::new();
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: input,
                ..Default::default()
            },
            |_| {
                let mut frame = ScreenFrame::new(
                    SourcePlane::from_viewport(bounds),
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
                super::super::window::draw(&ctx, &mut frame, &world, &data, &Default::default());
                ctx.move_to_top(egui::LayerId::new(
                    egui::Order::Foreground,
                    "xlqy.screen.assistant".into(),
                ));
            },
        );
        trace
    };
    for _ in 0..3 {
        run(Vec::new());
    }
    let trace = run(Vec::new());
    let rect = trace
        .nodes
        .iter()
        .find(|n| n.id == "assistant.tasks.npc.0")
        .unwrap()
        .clip_rect
        .as_ref()
        .unwrap();
    let point = egui::pos2(
        (rect.x + rect.width / 2) as f32 / 100.0,
        (rect.y + rect.height / 2) as f32 / 100.0,
    );
    run(vec![egui::Event::PointerMoved(point)]);
    // Act
    run(vec![egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -600.0),
        phase: egui::TouchPhase::Move,
        modifiers: Default::default(),
    }]);
    for _ in 0..20 {
        run(Vec::new());
    }
    let trace = run(Vec::new());
    // Assert
    assert!(
        !trace
            .nodes
            .iter()
            .find(|n| n.id == "assistant.tasks.npc.0")
            .unwrap()
            .visible
    );
}

