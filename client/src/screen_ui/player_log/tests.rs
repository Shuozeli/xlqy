use super::*;
use xlqy_core::{
    player_log::{LogCategory, PlayerLogEvent, PlayerLogRow},
    WindowId,
};

fn view(rows: usize, scroll: usize, total: usize) -> PlayerLogView {
    PlayerLogView {
        filter: LogCategory::All,
        rows: (0..rows)
            .map(|index| PlayerLogRow {
                seq: (total - scroll - index) as u64,
                time: "11-17 14:03".into(),
                category: "战斗",
                text: format!("击败了野猪，经验+{index}"),
            })
            .collect(),
        scroll,
        total,
        loading: false,
        has_more: true,
    }
}

fn render(
    context: &egui::Context,
    data: Option<&PlayerLogView>,
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |_| {
            draw(
                context,
                SourcePlane::from_viewport(bounds),
                &ScreenAssets::default(),
                data,
                &mut interactive,
                &mut events,
                &mut trace,
            );
            context.move_to_top(crate::screen_ui::root::window_layer_id(WindowId::PlayerLog));
        },
    );
    (trace, events)
}

fn click(context: &egui::Context, data: &PlayerLogView, point: egui::Pos2) -> Vec<UiEvent> {
    render(context, Some(data), Vec::new());
    render(context, Some(data), vec![egui::Event::PointerMoved(point)]);
    let mut events = Vec::new();
    for pressed in [true, false] {
        let button = egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        events.extend(render(context, Some(data), vec![button]).1);
    }
    events
}

fn text_of(trace: &UiRenderTree, id: &str) -> Option<String> {
    let node = trace.nodes.iter().find(|node| node.id == id)?;
    node.components.text_value.clone()
}

#[test]
fn window_reuses_the_top_ten_chrome_with_its_own_title() {
    // Arrange
    let context = egui::Context::default();
    let data = view(0, 0, 0);

    // Act
    let (trace, _) = render(&context, Some(&data), Vec::new());

    // Assert
    let panel = trace
        .nodes
        .iter()
        .find(|node| node.id == "player-log.panel")
        .expect("panel painted");
    let rect = panel.rect.as_ref().unwrap();
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (16000, 16000, 48000, 22400)
    );
    assert!(panel
        .components
        .image_path
        .as_deref()
        .is_some_and(|path| path.ends_with("ui/items/panel-top-ten_f000.png")));
    assert!(trace
        .nodes
        .iter()
        .any(|node| node.id == "player-log.title.band"));
    assert_eq!(text_of(&trace, "player-log.title").as_deref(), Some("日志"));
    assert_eq!(
        text_of(&trace, "player-log.empty").as_deref(),
        Some("暂无记录")
    );
}

#[test]
fn rows_show_time_and_server_line_newest_first() {
    // Arrange
    let context = egui::Context::default();
    let data = view(10, 3, 40);

    // Act
    let (trace, _) = render(&context, Some(&data), Vec::new());

    // Assert
    assert_eq!(
        text_of(&trace, "player-log.row.3.time").as_deref(),
        Some("11-17 14:03")
    );
    assert_eq!(
        text_of(&trace, "player-log.row.3.text").as_deref(),
        Some("击败了野猪，经验+0")
    );
    assert!(text_of(&trace, "player-log.row.12.text").is_some());
    assert!(text_of(&trace, "player-log.row.13.text").is_none());
    assert!(text_of(&trace, "player-log.empty").is_none());
}

#[test]
fn closed_window_paints_nothing() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let (trace, events) = render(&context, None, Vec::new());

    // Assert
    assert!(trace.nodes.is_empty());
    assert!(events.is_empty());
}

#[test]
fn category_buttons_emit_their_filter() {
    for (index, category) in LogCategory::FILTERS.into_iter().enumerate() {
        // Arrange
        let context = egui::Context::default();
        let data = view(0, 0, 0);
        let x = [190.0, 248.0][index / 6];
        let point = egui::pos2(x, 227.0 + (index % 6) as f32 * 14.0);

        // Act
        let events = click(&context, &data, point);

        // Assert
        assert!(
            matches!(
                events.as_slice(),
                [UiEvent::PlayerLog(PlayerLogEvent::SelectFilter(actual))] if *actual == category
            ),
            "category {index}"
        );
    }
}

#[test]
fn close_button_closes_the_window() {
    // Arrange
    let context = egui::Context::default();
    let data = view(0, 0, 0);

    // Act
    let events = click(&context, &data, egui::pos2(630.0, 177.0));

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::CloseWindow(WindowId::PlayerLog)]
    ));
}

#[test]
fn scroll_down_arrow_scrolls_the_entry_list() {
    // Arrange
    let context = egui::Context::default();
    let data = view(10, 0, 30);

    // Act: the down arrow of the 12px source scrollbar (x 613..625).
    let events = click(&context, &data, egui::pos2(619.0, 358.0));

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::PlayerLog(PlayerLogEvent::Scroll(1))]
    ));
}

#[test]
fn a_loading_page_is_shown_in_the_heading_line() {
    // Arrange
    let context = egui::Context::default();
    let data = PlayerLogView {
        loading: true,
        ..view(0, 0, 0)
    };

    // Act
    let (trace, _) = render(&context, Some(&data), Vec::new());

    // Assert
    assert_eq!(
        text_of(&trace, "player-log.loading").as_deref(),
        Some("读取中…")
    );
    assert!(text_of(&trace, "player-log.empty").is_none());
}
