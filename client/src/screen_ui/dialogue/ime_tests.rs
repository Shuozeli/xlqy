//! Source `KmInputBox` (InputBox.cpp:109-131) opens the IME: composed and
//! pasted Chinese append to the dialogue input, limited in GBK bytes.

use super::*;
use crate::ui::UiEvent;
use xlqy_core::{Convo, DialogueNodeKind};

fn input_convo(max_bytes: u16) -> Convo {
    Convo {
        interaction_id: "input".into(),
        node_id: "name".into(),
        kind: DialogueNodeKind::Input,
        text: "请输入名字".into(),
        input_max_bytes: max_bytes,
        requires_response: true,
        ..Default::default()
    }
}

fn run_input_frame(
    context: &egui::Context,
    convo: &Convo,
    state: &mut DialogueState,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut trace = UiRenderTree::default();
    let mut interactive = Vec::new();
    let mut ui_events: Vec<UiEvent> = Vec::new();
    context.run_ui(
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
    )
}

#[test]
fn ime_commit_appends_chinese_to_the_dialogue_input() {
    // Arrange
    let context = egui::Context::default();
    let convo = input_convo(14);
    let mut state = DialogueState::default();
    run_input_frame(&context, &convo, &mut state, Vec::new());

    // Act
    run_input_frame(
        &context,
        &convo,
        &mut state,
        vec![
            egui::Event::Ime(egui::ImeEvent::Preedit {
                text: "yunyouxia".into(),
                active_range_chars: None,
            }),
            egui::Event::Ime(egui::ImeEvent::Commit("云游侠".into())),
        ],
    );

    // Assert
    assert_eq!(state.input, "云游侠");
}

#[test]
fn dialogue_input_requests_the_ime_while_shown() {
    // Arrange
    let context = egui::Context::default();
    let convo = input_convo(14);
    let mut state = DialogueState::default();

    // Act
    let output = run_input_frame(&context, &convo, &mut state, Vec::new());

    // Assert
    assert!(output.platform_output.ime.is_some());
}

#[test]
fn pasted_chinese_is_truncated_to_the_source_gbk_byte_limit() {
    // Arrange
    let context = egui::Context::default();
    let convo = input_convo(5);
    let mut state = DialogueState::default();
    run_input_frame(&context, &convo, &mut state, Vec::new());

    // Act
    run_input_frame(
        &context,
        &convo,
        &mut state,
        vec![egui::Event::Paste("仙侣奇缘".into())],
    );

    // Assert
    assert_eq!(state.input, "仙侣");
}
