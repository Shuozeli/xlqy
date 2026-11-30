use super::*;
use crate::ui::UiEvent;
use xlqy_core::{Convo, DialogueChoice, DialogueNodeKind};
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

#[test]
fn compact_choice_rows_publish_the_text_that_the_renderer_paints() {
    // Arrange
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let convo = Convo {
        interaction_id: "land-scroll".into(),
        node_id: "region".into(),
        kind: DialogueNodeKind::Choice,
        speaker: "主角".into(),
        portrait: "主角".into(),
        choices: vec![
            DialogueChoice {
                id: "east".into(),
                label: "我要去华东".into(),
                source_ordinal: 1,
                ..Default::default()
            },
            DialogueChoice {
                id: "central".into(),
                label: "我要去华中".into(),
                source_ordinal: 2,
                ..Default::default()
            },
        ],
        requires_response: true,
        ..Default::default()
    };
    let mut state = DialogueState::default();
    let mut trace = UiRenderTree::default();
    let mut interactive = Vec::new();
    let mut events = Vec::new();

    // Act
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            draw(
                ui.ctx(),
                plane,
                &convo,
                &mut state,
                &mut interactive,
                &mut events,
                &mut trace,
            );
        },
    );

    // Assert
    for (index, expected) in ["我要去华东", "我要去华中"].into_iter().enumerate() {
        let node = trace
            .nodes
            .iter()
            .find(|node| node.id == format!("dialogue.choice.{index}"))
            .expect("compact choice semantic node");
        assert!(node.paint.iter().any(|paint| matches!(
            paint,
            UiPaintTrace::Text { value, role, .. }
                if value == expected && role == "dialogue.choice"
        )));
        assert_eq!(node.components.text_value.as_deref(), Some(expected));
        assert!(node.components.text_present);
        assert_eq!(node.components.resolved_paint_rect, node.rect);
        assert_eq!(node.components.resolved_hit_rect, node.rect);
    }
}

#[test]
fn compact_continue_publishes_its_real_pointer_geometry() {
    // Arrange
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let convo = Convo {
        interaction_id: "daily-loop".into(),
        node_id: "offer".into(),
        kind: DialogueNodeKind::Line,
        text: "少侠需要新的任务么?".into(),
        requires_response: true,
        ..Default::default()
    };
    let mut state = DialogueState::default();
    let mut trace = UiRenderTree::default();
    let mut interactive = Vec::new();
    let mut events = Vec::new();

    // Act
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            draw(
                ui.ctx(),
                plane,
                &convo,
                &mut state,
                &mut interactive,
                &mut events,
                &mut trace,
            );
        },
    );

    // Assert
    let node = trace
        .nodes
        .iter()
        .find(|node| node.id == "dialogue.continue")
        .expect("continue semantic node");
    assert!(node.components.button_present);
    assert_eq!(node.components.interaction_state.as_deref(), Some("None"));
    assert_eq!(node.components.resolved_paint_rect, node.rect);
    assert_eq!(node.components.resolved_hit_rect, node.rect);
    assert!(!state.response_pending());
}

#[test]
fn choice_table_rows_and_actions_publish_real_pointer_geometry() {
    // Arrange
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let convo = Convo {
        interaction_id: "daily-loop".into(),
        node_id: "source-table".into(),
        kind: DialogueNodeKind::ChoiceTable,
        text: "请选择您想接的任务".into(),
        choices: vec![DialogueChoice {
            id: "flower-demons".into(),
            label: "清除花妖 大于4 仙霞岭".into(),
            source_ordinal: 2,
            ..Default::default()
        }],
        requires_response: true,
        allow_cancel: true,
        ..Default::default()
    };
    let mut state = DialogueState::default();
    let mut trace = UiRenderTree::default();
    let mut interactive = Vec::new();
    let mut events = Vec::new();

    // Act
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            draw(
                ui.ctx(),
                plane,
                &convo,
                &mut state,
                &mut interactive,
                &mut events,
                &mut trace,
            );
        },
    );

    // Assert
    for id in [
        "dialogue.table.row.0",
        "dialogue.table.confirm",
        "dialogue.table.cancel",
    ] {
        let node = trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap_or_else(|| panic!("missing {id}"));
        assert!(node.components.button_present, "{id}");
        assert_eq!(node.components.interaction_state.as_deref(), Some("None"));
        assert_eq!(node.components.resolved_paint_rect, node.rect, "{id}");
        assert_eq!(node.components.resolved_hit_rect, node.rect, "{id}");
    }
}

fn two_row_table() -> Convo {
    Convo {
        interaction_id: "land-scroll".into(),
        node_id: "destinations".into(),
        kind: DialogueNodeKind::ChoiceTable,
        text: "请选择目的地".into(),
        choices: vec![
            DialogueChoice {
                id: "hangzhou".into(),
                label: "杭州城".into(),
                source_ordinal: 1,
                ..Default::default()
            },
            DialogueChoice {
                id: "suzhou".into(),
                label: "苏州城".into(),
                source_ordinal: 2,
                ..Default::default()
            },
        ],
        requires_response: true,
        allow_cancel: true,
        ..Default::default()
    }
}

fn run_table_frame(
    context: &egui::Context,
    convo: &Convo,
    state: &mut DialogueState,
    pointer_events: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut trace = UiRenderTree::default();
    let mut interactive = Vec::new();
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: pointer_events,
            ..Default::default()
        },
        |ui| {
            draw(
                ui.ctx(),
                plane,
                convo,
                state,
                &mut interactive,
                &mut events,
                &mut trace,
            );
        },
    );
    (trace, events)
}

fn row_centre(trace: &UiRenderTree, id: &str) -> egui::Pos2 {
    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .and_then(|node| node.rect)
        .unwrap_or_else(|| panic!("missing {id}"));
    // Trace rects are in hundredths of a logical pixel.
    egui::pos2(
        (rect.x + rect.width / 2) as f32 / 100.0,
        (rect.y + rect.height / 2) as f32 / 100.0,
    )
}

#[test]
fn hovering_a_choice_table_row_does_not_change_the_selection() {
    // Arrange
    let context = egui::Context::default();
    let convo = two_row_table();
    let mut state = DialogueState::default();
    let (trace, _) = run_table_frame(&context, &convo, &mut state, Vec::new());
    let second = row_centre(&trace, "dialogue.table.row.1");

    // Act
    let _ = run_table_frame(
        &context,
        &convo,
        &mut state,
        vec![egui::Event::PointerMoved(second)],
    );
    let _ = run_table_frame(
        &context,
        &convo,
        &mut state,
        vec![egui::Event::PointerMoved(second)],
    );

    // Assert
    assert_eq!(state.selected, 0);
}

#[test]
fn clicking_a_choice_table_row_selects_it_without_confirming() {
    // Arrange
    let context = egui::Context::default();
    let convo = two_row_table();
    let mut state = DialogueState::default();
    let (trace, _) = run_table_frame(&context, &convo, &mut state, Vec::new());
    let second = row_centre(&trace, "dialogue.table.row.1");
    let press = |pressed| egui::Event::PointerButton {
        pos: second,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = run_table_frame(
        &context,
        &convo,
        &mut state,
        vec![egui::Event::PointerMoved(second)],
    );

    // Act
    let _ = run_table_frame(&context, &convo, &mut state, vec![press(true)]);
    let (_, events) = run_table_frame(&context, &convo, &mut state, vec![press(false)]);

    // Assert
    assert_eq!(state.selected, 1);
    assert!(!events
        .iter()
        .any(|event| matches!(event, UiEvent::DialogueChoose(_))));
}

fn two_choice_convo(node_id: &str) -> Convo {
    Convo {
        interaction_id: "ouyezi".into(),
        node_id: node_id.into(),
        kind: DialogueNodeKind::Choice,
        speaker: "主角".into(),
        choices: vec![
            DialogueChoice {
                id: "explain".into(),
                label: "1、我想听强化的具体说明。".into(),
                source_ordinal: 1,
                ..Default::default()
            },
            DialogueChoice {
                id: "enhance".into(),
                label: "2、我想要进行装备强化。".into(),
                source_ordinal: 2,
                ..Default::default()
            },
        ],
        requires_response: true,
        ..Default::default()
    }
}

/// One frame of the real egui pass with the given pointer events.
fn pointer_frame(
    context: &egui::Context,
    convo: &Convo,
    state: &mut DialogueState,
    pointer_events: Vec<egui::Event>,
) -> Vec<UiEvent> {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: pointer_events,
            ..Default::default()
        },
        |ui| {
            draw(
                ui.ctx(),
                plane,
                convo,
                state,
                &mut Vec::new(),
                &mut events,
                &mut UiRenderTree::default(),
            );
        },
    );
    events
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

#[test]
fn a_choice_commits_on_the_press_like_kmdialog_on_mouse_down() {
    // Arrange: Dialog.cpp:38 OnMouseDown -> NextPage closes on the hovered
    // row at once; a hand that drifts before releasing must not lose it.
    let context = egui::Context::default();
    let convo = two_choice_convo("choose");
    let mut state = DialogueState::default();
    let row = egui::pos2(320.0, 358.0);
    // The Area's first pass only sizes it.
    pointer_frame(&context, &convo, &mut state, Vec::new());
    pointer_frame(&context, &convo, &mut state, vec![egui::Event::PointerMoved(row)]);

    // Act
    let pressed = pointer_frame(&context, &convo, &mut state, vec![button(row, true)]);
    let drifted = row + egui::vec2(30.0, 0.0);
    let released = pointer_frame(
        &context,
        &convo,
        &mut state,
        vec![egui::Event::PointerMoved(drifted), button(drifted, false)],
    );

    // Assert
    assert!(matches!(pressed.as_slice(), [UiEvent::DialogueChoose(1)]));
    assert!(released.is_empty(), "the release must not submit again");
}

#[test]
fn a_press_on_a_line_does_not_spill_into_the_choice_node_that_replaces_it() {
    // Arrange: the server's next node can arrive between press and release.
    let context = egui::Context::default();
    let line = Convo {
        interaction_id: "ouyezi".into(),
        node_id: "intro".into(),
        kind: DialogueNodeKind::Line,
        text: "经我潜心研究".into(),
        requires_response: true,
        ..Default::default()
    };
    let choice = two_choice_convo("choose");
    let mut state = DialogueState::default();
    let row = egui::pos2(320.0, 338.0);
    pointer_frame(&context, &line, &mut state, Vec::new());
    pointer_frame(&context, &line, &mut state, vec![egui::Event::PointerMoved(row)]);

    // Act
    let pressed = pointer_frame(&context, &line, &mut state, vec![button(row, true)]);
    let released = pointer_frame(&context, &choice, &mut state, vec![button(row, false)]);
    let chosen = pointer_frame(
        &context,
        &choice,
        &mut state,
        vec![button(row, true), button(row, false)],
    );

    // Assert
    assert!(matches!(pressed.as_slice(), [UiEvent::DialogueContinue]));
    assert!(released.is_empty());
    assert!(matches!(chosen.as_slice(), [UiEvent::DialogueChoose(0)]));
}
