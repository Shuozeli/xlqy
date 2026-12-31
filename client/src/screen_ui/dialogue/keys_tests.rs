use super::*;
use crate::ui::UiEvent;
use xlqy_core::{Convo, DialogueChoice, DialogueNodeKind};
use xlqy_testkit::UiRenderTree;

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}

fn run(
    context: &egui::Context,
    convo: &Convo,
    state: &mut DialogueState,
    input: Vec<egui::Event>,
) -> Vec<UiEvent> {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |ui| {
            draw(
                ui.ctx(),
                SourcePlane::from_viewport(bounds),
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

fn paged_line() -> Convo {
    let mut convo = Convo {
        interaction_id: "elder".into(),
        node_id: "story".into(),
        kind: DialogueNodeKind::Line,
        text: "很久很久以前".into(),
        requires_response: true,
        ..Default::default()
    };
    convo.presentation.pages = vec![Default::default(), Default::default()];
    convo
}

#[test]
fn space_and_escape_turn_the_page_then_continue_like_a_click() {
    for pressed in [egui::Key::Space, egui::Key::Escape] {
        // Arrange
        let context = egui::Context::default();
        let convo = paged_line();
        let mut state = DialogueState::default();
        run(&context, &convo, &mut state, vec![]);

        // Act
        let first = run(&context, &convo, &mut state, vec![key(pressed)]);
        let last = run(&context, &convo, &mut state, vec![key(pressed)]);

        // Assert: Dialog.cpp NextPage pages locally, then ends the node.
        assert!(first.is_empty());
        assert_eq!(state.page, 1);
        assert!(matches!(last.as_slice(), [UiEvent::DialogueContinue]));
    }
}

#[test]
fn focused_editor_keeps_space_out_of_the_dialogue() {
    // Arrange
    let context = egui::Context::default();
    let convo = paged_line();
    let mut state = DialogueState::default();
    run(&context, &convo, &mut state, vec![]);
    context.memory_mut(|memory| memory.request_focus(egui::Id::new("hud.chat.input")));

    // Act
    let events = run(&context, &convo, &mut state, vec![key(egui::Key::Space)]);

    // Assert
    assert!(events.is_empty());
    assert_eq!(state.page, 0);
}

#[test]
fn choice_keys_select_only_the_hovered_source_item() {
    // Arrange
    let convo = Convo {
        interaction_id: "scroll".into(),
        node_id: "region".into(),
        kind: DialogueNodeKind::Choice,
        choices: vec![
            DialogueChoice {
                id: "east".into(),
                label: "华东".into(),
                ..Default::default()
            },
            DialogueChoice {
                id: "central".into(),
                label: "华中".into(),
                ..Default::default()
            },
        ],
        requires_response: true,
        ..Default::default()
    };
    let unhovered = egui::Context::default();
    let hovered = egui::Context::default();
    let mut idle_state = DialogueState::default();
    let mut state = DialogueState::default();
    let over_second_row = egui::Event::PointerMoved(egui::pos2(300.0, 360.0));
    run(&unhovered, &convo, &mut idle_state, vec![]);
    run(&hovered, &convo, &mut state, vec![]);
    run(&hovered, &convo, &mut state, vec![over_second_row]);

    // Act
    let idle = run(
        &unhovered,
        &convo,
        &mut idle_state,
        vec![key(egui::Key::Space)],
    );
    let chosen = run(&hovered, &convo, &mut state, vec![key(egui::Key::Space)]);

    // Assert: KmDialog::NextPage closes only when m_ItemSel is set.
    assert!(idle.is_empty());
    assert!(matches!(chosen.as_slice(), [UiEvent::DialogueChoose(1)]));
}

#[test]
fn only_source_kmdialog_nodes_claim_paging_keys() {
    // Arrange
    let kinds = [
        (DialogueNodeKind::Line, true),
        (DialogueNodeKind::Choice, true),
        (DialogueNodeKind::Unspecified, true),
        (DialogueNodeKind::Input, false),
        (DialogueNodeKind::ChoiceTable, false),
        (DialogueNodeKind::End, false),
    ];

    // Act + Assert
    for (kind, claims) in kinds {
        assert_eq!(kind.pages_with_keyboard(), claims);
    }
}
