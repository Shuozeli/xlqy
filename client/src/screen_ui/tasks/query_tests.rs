use bevy_egui::egui;
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

use crate::screen_ui::{assets::ScreenAssets, root::SourcePlane};
use crate::ui::{QueryRowView, TaskQueryView, UiEvent, WindowId};

fn view(scroll_start: usize) -> TaskQueryView {
    TaskQueryView {
        rows: (0..181)
            .map(|index| QueryRowView {
                npc: format!("NPC{index}"),
                task: format!("任务{index}"),
                level: index as i64,
                taken: false,
                selected: index == 0,
            })
            .collect(),
        selected: 0,
        scroll_start,
    }
}

fn render(
    ctx: &egui::Context,
    view: &TaskQueryView,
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
            super::draw(
                ctx,
                SourcePlane::from_viewport(bounds),
                &ScreenAssets::default(),
                WindowId::TaskQuery,
                None,
                Some(view),
                xlqy_core::wayfinding::places::Here { map: "", pos: (0.0, 0.0) },
                &mut interactive,
                &mut events,
                &mut trace,
            );
        },
    );
    (trace, events)
}

fn text_of(trace: &UiRenderTree, id: &str) -> Option<String> {
    let node = trace.nodes.iter().find(|node| node.id == id)?;
    node.paint.iter().find_map(|paint| match paint {
        UiPaintTrace::Text { value, .. } => Some(value.clone()),
        _ => None,
    })
}

#[test]
fn last_page_shows_the_final_source_rows_in_three_columns() {
    // Arrange
    let ctx = egui::Context::default();

    // Act
    let (trace, _) = render(&ctx, &view(161), Vec::new());

    // Assert
    let rows = trace
        .nodes
        .iter()
        .filter(|node| node.id.starts_with("task-query.row.") && node.id.matches('.').count() == 2)
        .count();
    assert_eq!(rows, 20);
    assert!(!trace
        .nodes
        .iter()
        .any(|node| node.id == "task-query.row.160"));
    assert_eq!(
        text_of(&trace, "task-query.row.180.npc").as_deref(),
        Some("NPC180")
    );
    assert_eq!(
        text_of(&trace, "task-query.row.180.task").as_deref(),
        Some("任务180")
    );
    assert_eq!(
        text_of(&trace, "task-query.row.180.level").as_deref(),
        Some("180")
    );
}

#[test]
fn scroll_down_arrow_requests_the_next_source_line() {
    // Arrange
    let ctx = egui::Context::default();
    let data = view(0);
    render(&ctx, &data, Vec::new());
    let (trace, _) = render(&ctx, &data, Vec::new());
    let node = trace
        .nodes
        .iter()
        .find(|node| node.id == "task-query.list.scroll.down")
        .expect("scroll down arrow");
    let rect = node.rect.as_ref().unwrap();
    let pos = egui::pos2(
        (rect.x as f32 + rect.width as f32 / 2.0) / 100.0,
        (rect.y as f32 + rect.height as f32 / 2.0) / 100.0,
    );
    render(&ctx, &data, vec![egui::Event::PointerMoved(pos)]);

    // Act
    let mut events = Vec::new();
    for pressed in [true, false] {
        let input = vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }];
        events.extend(render(&ctx, &data, input).1);
    }

    // Assert
    assert!(events
        .iter()
        .any(|event| matches!(event, UiEvent::ScrollTaskQuery(1))));
}
