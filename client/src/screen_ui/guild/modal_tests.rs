//! KmInputBox behaviour of the shared input modal (InputBox.cpp:56-118).
use crate::screen_ui::root::SourcePlane;
use crate::ui;
use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

fn quantity_prompt(draft: &str) -> ui::ModalView {
    ui::ModalView::Input {
        owner: ui::ModalOwner::Shop,
        prompt: "输入购买数量：".into(),
        draft: draft.into(),
        money: false,
    }
}

fn frame(context: &egui::Context, modal: &ui::ModalView, input: Vec<egui::Event>) -> Vec<ui::UiEvent> {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let mut trace = UiRenderTree::default();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |ui| {
            super::draw(
                ui.ctx(),
                plane,
                None,
                None,
                Some(modal),
                &mut interactive,
                &mut events,
                &mut trace,
            );
        },
    );
    events
}

fn enter() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}

#[test]
fn opened_input_box_takes_keyboard_focus_without_a_click() {
    // Arrange
    let context = egui::Context::default();
    let modal = quantity_prompt("");

    // Act: show it, then type with no pointer interaction at all.
    frame(&context, &modal, Vec::new());
    let events = frame(&context, &modal, vec![egui::Event::Text("7".into())]);

    // Assert
    assert!(
        context.memory(|memory| memory.focused().is_some()),
        "the edit box owns the keyboard"
    );
    assert!(matches!(events.as_slice(), [ui::UiEvent::ModalDraftChanged(v)] if v == "7"));
}

#[test]
fn return_submits_the_typed_quantity_once() {
    // Arrange
    let context = egui::Context::default();
    let modal = quantity_prompt("12");
    frame(&context, &modal, Vec::new());
    frame(&context, &modal, Vec::new());

    // Act
    let events = frame(&context, &modal, vec![enter()]);

    // Assert
    assert!(matches!(events.as_slice(), [ui::UiEvent::ModalInput(v)] if v == "12"));
}

#[test]
fn input_box_keeps_focus_after_a_click_outside_the_edit_box() {
    // Arrange
    let context = egui::Context::default();
    let modal = quantity_prompt("");
    frame(&context, &modal, Vec::new());
    let outside = egui::pos2(320.0, 300.0); // on the panel, not the edit box
    for pressed in [true, false] {
        frame(
            &context,
            &modal,
            vec![
                egui::Event::PointerMoved(outside),
                egui::Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }

    // Act
    let events = frame(&context, &modal, vec![egui::Event::Text("3".into())]);

    // Assert
    assert!(matches!(events.as_slice(), [ui::UiEvent::ModalDraftChanged(v)] if v == "3"));
}

#[test]
fn only_a_prompt_for_money_reads_the_number_back() {
    // Arrange
    let readout = |money: bool| {
        let mut modal = quantity_prompt("300000");
        if let ui::ModalView::Input { money: asked, .. } = &mut modal {
            *asked = money;
        }
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let input = egui::RawInput { screen_rect: Some(bounds), ..Default::default() };
        let mut drawn = UiRenderTree::default();
        let _ = egui::Context::default().run_ui(input, |ui| {
            super::draw(
                ui.ctx(),
                SourcePlane::from_viewport(bounds),
                None,
                None,
                Some(&modal),
                &mut Vec::new(),
                &mut Vec::new(),
                &mut drawn,
            );
        });
        drawn.nodes.iter().any(|node| node.id == "modal.price_readout")
    };

    // Act
    let (amount, count) = (readout(true), readout(false));

    // Assert
    assert!(amount);
    assert!(!count);
}
