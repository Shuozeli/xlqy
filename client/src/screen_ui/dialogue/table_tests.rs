use super::table::{source_columns, title_lines};
use super::*;
use xlqy_core::{Convo, DialogueChoice, DialogueNodeKind};

fn menu(text: &str, rows: usize) -> Convo {
    Convo {
        interaction_id: "ambassador-1".into(),
        node_id: "ambassador/main".into(),
        kind: DialogueNodeKind::ChoiceTable,
        text: text.into(),
        choices: (0..rows)
            .map(|index| DialogueChoice {
                id: format!("row-{index}"),
                label: format!("选项{index}"),
                source_ordinal: index as i32 + 1,
                ..Default::default()
            })
            .collect(),
        requires_response: true,
        allow_cancel: true,
        ..Default::default()
    }
}

fn frame(convo: &Convo, state: &mut DialogueState, events: Vec<egui::Event>) -> UiRenderTree {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut trace = UiRenderTree::default();
    let mut interactive = Vec::new();
    let mut ui_events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events,
            ..Default::default()
        },
        |ui| {
            draw(
                ui.ctx(),
                plane,
                convo,
                state,
                &mut interactive,
                &mut ui_events,
                &mut trace,
            );
        },
    );
    trace
}

fn row_y(trace: &UiRenderTree, index: usize) -> Option<i32> {
    let id = format!("dialogue.table.row.{index}");
    trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .and_then(|node| node.rect)
        .map(|rect| rect.y)
}

const MAIN: &str =
    "我是活动大使，每天的日常、每周的活动和福利都可以找我。你今天的活跃度是0/100，本月已签到0天。";

#[test]
fn a_short_source_title_stays_one_line() {
    // Arrange / Act
    let lines = title_lines("请选择目的地", 243.0);

    // Assert
    assert_eq!(lines, ["请选择目的地"]);
}

#[test]
fn a_long_title_wraps_at_the_width_and_at_br() {
    // Arrange / Act
    let lines = title_lines(
        "通天塔共三十层，每周一零点重置，按本周最高层发奖励。<BR>本周最高第3层。",
        243.0,
    );

    // Assert
    assert_eq!(
        lines,
        [
            "通天塔共三十层，每周一零点重置，按本周最",
            "高层发奖励。",
            "本周最高第3层。"
        ]
    );
    assert!(lines
        .iter()
        .all(|line| crate::screen_ui::source_text::width(line) <= 243.0));
}

#[test]
fn a_one_line_title_keeps_eleven_rows_without_a_scrollbar() {
    // Arrange
    let convo = menu("请选择您想接的任务", 11);
    let mut state = DialogueState::default();

    // Act
    let trace = frame(&convo, &mut state, Vec::new());

    // Assert
    assert_eq!(row_y(&trace, 0), Some(20_200));
    assert_eq!(row_y(&trace, 10), Some(20_200 + 10 * 1_400));
    assert!(!trace
        .nodes
        .iter()
        .any(|node| node.id.starts_with("dialogue.table.list.scroll")));
}

#[test]
fn a_wrapped_title_moves_the_rows_down_and_scrolls_the_rest() {
    // Arrange: the 活动大使 main menu, three title lines and ten options.
    let convo = menu(MAIN, 10);
    let mut state = DialogueState::default();

    // Act
    let trace = frame(&convo, &mut state, Vec::new());

    // Assert
    let lines = title_lines(MAIN, 243.0).len();
    assert_eq!(lines, 3);
    assert_eq!(row_y(&trace, 0), Some(20_200 + 2 * 1_400));
    assert!(row_y(&trace, 8).is_some());
    assert!(row_y(&trace, 9).is_none());
    assert!(trace
        .nodes
        .iter()
        .any(|node| node.id == "dialogue.table.list.scroll.down"));
}

#[test]
fn the_wheel_over_the_list_reveals_the_last_option() {
    // Arrange
    let convo = menu(MAIN, 10);
    let mut state = DialogueState::default();
    frame(&convo, &mut state, Vec::new());
    let over_list = egui::pos2(300.0, 260.0);

    // Act
    frame(
        &convo,
        &mut state,
        vec![
            egui::Event::PointerMoved(over_list),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -1.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            },
        ],
    );
    let trace = frame(&convo, &mut state, Vec::new());

    // Assert
    assert_eq!(state.scroll, 1);
    assert!(row_y(&trace, 0).is_none());
    assert_eq!(row_y(&trace, 9), Some(20_200 + 10 * 1_400));
}

const LONG_ENGLISH_ROW: &str = "2. Exchange Reputation for Lv80 Divine Gear Level 80 Required";

#[test]
fn a_chinese_row_that_fits_stays_one_line() {
    // Arrange / Act
    let lines = super::table::row_lines("2. 新手任务", 245.0);

    // Assert
    assert_eq!(lines, ["2. 新手任务"]);
}

#[test]
fn a_wide_english_row_wraps_at_words_within_the_list_width() {
    // Arrange / Act
    let lines = super::table::row_lines(LONG_ENGLISH_ROW, 245.0);

    // Assert
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines.join(" "), LONG_ENGLISH_ROW);
    assert!(lines
        .iter()
        .all(|line| crate::screen_ui::source_text::width(line) <= 245.0));
}

#[test]
fn a_wrapped_row_takes_two_lines_and_moves_the_next_row_down() {
    // Arrange
    let mut convo = menu("请选择您想接的任务", 3);
    convo.choices[0].label = LONG_ENGLISH_ROW.into();
    let mut state = DialogueState::default();

    // Act
    let trace = frame(&convo, &mut state, Vec::new());

    // Assert
    assert_eq!(row_y(&trace, 0), Some(20_200));
    assert!(trace
        .nodes
        .iter()
        .any(|node| node.id == "dialogue.table.row.0.1"));
    assert_eq!(row_y(&trace, 1), Some(20_200 + 2 * 1_400));
}

#[test]
fn chinese_add_choice_columns_keep_the_source_column_layout() {
    // Arrange: Choice.cpp:49-52 lists three columns of 100/63/82 px.
    let columns = vec!["金创药".to_string(), "10".to_string(), "100两".to_string()];

    // Act
    let layout = source_columns(&columns);

    // Assert
    assert_eq!(layout, Some(columns.as_slice()));
}

#[test]
fn a_column_wider_than_its_source_slot_falls_back_to_one_wrapped_row() {
    // Arrange: an English first column is wider than the 100 px slot.
    let columns = vec!["Golden Wound Powder".to_string(), "10".to_string()];

    // Act
    let layout = source_columns(&columns);

    // Assert
    assert_eq!(layout, None);
}
