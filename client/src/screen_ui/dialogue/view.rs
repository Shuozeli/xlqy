use super::{assets, glyph, keys, state::DialogueState};
use crate::screen_ui::{frame::ScreenFrame, ime, source_text};
use crate::ui::{Convo, DialogueNodeKind, UiEvent};
use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

const TEXT: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    convo: &Convo,
    state: &mut DialogueState,
) {
    state.sync(convo);
    match convo.kind {
        DialogueNodeKind::Input => input(ui, frame, convo, state),
        DialogueNodeKind::ChoiceTable => super::table::draw(ui, frame, convo, state),
        DialogueNodeKind::Line | DialogueNodeKind::Choice | DialogueNodeKind::Unspecified => {
            compact(ui, frame, convo, state)
        }
        DialogueNodeKind::End | DialogueNodeKind::Error => {}
    }
}

fn compact(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    convo: &Convo,
    state: &mut DialogueState,
) {
    let panel = (175.0, 300.0, 450.0, 119.0);
    surface(frame, "dialogue", panel);
    panel_image(ui, frame, assets::uri(assets::PANEL), panel);
    let portrait = convo
        .presentation
        .portrait_loaded
        .then(|| assets::portrait(&convo.presentation.resolved_portrait))
        .flatten();
    if let Some(uri) = portrait {
        paint(ui, &uri, frame.rect(175.0, 252.0, 128.0, 160.0));
    }
    let (text_x, width) = if convo.presentation.portrait_loaded {
        (303.0, 310.0)
    } else {
        (191.0, 422.0)
    };
    let speaker = if convo.presentation.speaker_text.is_empty() {
        format!("{}：", convo.speaker.trim_end_matches('：'))
    } else {
        convo.presentation.speaker_text.clone()
    };
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(text_x, 312.0, width, 12.0).min,
        &[(&speaker, TEXT)],
    );
    let next_page_key = keys::next_page_pressed(ui);
    if convo.kind == DialogueNodeKind::Choice {
        for (index, choice) in convo.choices.iter().take(3).enumerate() {
            let rect = (text_x, 332.0 + index as f32 * 20.0, width, 20.0);
            let id = format!("dialogue.choice.{index}");
            let display_text = choice.display_text();
            let response = frame.interact(ui, &id, frame.rect(rect.0, rect.1, rect.2, rect.3));
            // Dialog.cpp:162-176 SelectItem resets m_ItemSel to 0 whenever
            // the pointer is off the rows, so only a hovered row highlights.
            if response.hovered() {
                ui.painter().rect_filled(
                    frame.rect(rect.0, rect.1, rect.2, 12.0),
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(255, 255, 0, 80),
                );
            }
            let size = source_text::paint(
                ui,
                frame.plane,
                frame.rect(rect.0, rect.1, width, 12.0).min,
                &[(&display_text, TEXT)],
            );
            if response.hovered() {
                state.selected = index;
            }
            // NextPage() with m_ItemSel set closes on the hovered item, for a
            // click and for Space/Escape alike; with no hovered row it waits.
            let keyed = next_page_key && response.hovered();
            if (pressed(ui, &response) || keyed) && state.claim_response(convo) {
                frame.events.push(UiEvent::DialogueChoose(index as u32));
            }
            frame.record(
                &id,
                "dialogue",
                UiNodeKind::Button,
                rect,
                vec![UiPaintTrace::Text {
                    value: display_text.clone(),
                    role: "dialogue.choice".into(),
                    font_size_centi: 1200,
                    color: "#ffffff".into(),
                }],
                Some("typed_ui_event"),
            );
            frame.observe_text(&id, &display_text, 12.0, size);
            frame.observe_interaction(
                &id,
                response.hovered(),
                response.is_pointer_button_down_on(),
            );
            frame.resolve_geometry(&id, Some(rect), Some(rect));
        }
    } else if let Some(page) = convo
        .presentation
        .pages
        .get(state.page)
        .or_else(|| convo.presentation.pages.last())
    {
        glyph::paint(ui, frame.plane, (text_x, 332.0), &page.glyphs);
    } else {
        source_text::paint(
            ui,
            frame.plane,
            frame.rect(text_x, 332.0, width, 60.0).min,
            &[(&convo.text, TEXT)],
        );
    }
    // Choice rows own their pointer regions. A full-panel continue target
    // created after them would sit above every option and turn a real click
    // on choice 1/2 into the default choice 0 server action.
    if convo.kind != DialogueNodeKind::Choice {
        let response = frame.interact(
            ui,
            "dialogue.continue",
            frame.rect(panel.0, panel.1, panel.2, panel.3),
        );
        if pressed(ui, &response) || next_page_key {
            if state.advance(convo) && state.claim_response(convo) {
                frame.events.push(UiEvent::DialogueContinue);
            }
        }
        frame.record(
            "dialogue.continue",
            "dialogue",
            UiNodeKind::Button,
            panel,
            Vec::new(),
            Some("typed_ui_event"),
        );
        frame.observe_interaction(
            "dialogue.continue",
            response.hovered(),
            response.is_pointer_button_down_on(),
        );
        frame.resolve_geometry("dialogue.continue", Some(panel), Some(panel));
    }
}

/// `KmDialog::OnMouseDown` (Dialog.cpp:38-42) runs `NextPage` on the press,
/// on whichever row `SelectItem` marks hovered. egui's `clicked()` instead
/// needs the release on the same widget within 6 points and 0.8 s, so a
/// drifting or slow click, or a press whose release lands after the server
/// replaced the node, was silently dropped.
fn pressed(ui: &egui::Ui, response: &egui::Response) -> bool {
    response.hovered() && ui.input(|input| input.pointer.button_pressed(egui::PointerButton::Primary))
}

fn input(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, convo: &Convo, state: &mut DialogueState) {
    let panel = (300.0, 250.0, 201.0, 109.0);
    frame
        .interactive_rects
        .push(frame.plane.rect);
    surface(frame, "dialogue.input", panel);
    panel_image(ui, frame, assets::uri(assets::INPUT_PANEL), panel);
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(315.0, 262.0, 170.0, 12.0).min,
        &[(&convo.text, TEXT)],
    );
    // InputBox.cpp:118,130 GmOpenIME: typed, IME-committed and pasted text
    // all append, counted in GBK bytes like KmUiEditBox::m_MaxLength.
    let maximum = usize::from(convo.input_max_bytes);
    let mut enter_pressed = false;
    let mut esc_pressed = false;
    for event in ui.ctx().input(|input| input.events.clone()) {
        if let Some(value) = ime::inserted_text(&event) {
            let candidate = format!("{}{}", state.input, value);
            state.input = xlqy_core::truncate_source_bytes(&candidate, maximum).to_owned();
        } else if let egui::Event::Key {
            key,
            pressed: true,
            ..
        } = event
        {
            match key {
                egui::Key::Backspace => {
                    state.input.pop();
                }
                egui::Key::Enter => enter_pressed = true,
                egui::Key::Escape => esc_pressed = true,
                _ => {}
            }
        }
    }
    let caret = frame.rect(343.0, 284.0, 108.0, 12.0);
    ime::open_for_pass(ui.ctx(), caret, caret);
    let visible = if convo.password_input {
        "*".repeat(xlqy_core::source_byte_len(&state.input))
    } else {
        state.input.clone()
    };
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(343.0, 284.0, 108.0, 12.0).min,
        &[(&visible, TEXT)],
    );
    let confirm_clicked = action(
        ui,
        frame,
        "dialogue.input.confirm",
        (325.0, 317.0, 74.0, 20.0),
        xlqy_core::tr!("确定"),
    );
    if (confirm_clicked || enter_pressed) && state.claim_response(convo) {
        frame
            .events
            .push(UiEvent::DialogueSubmit(state.input.clone()));
    }
    let cancel_clicked = action(
        ui,
        frame,
        "dialogue.input.cancel",
        (402.0, 317.0, 74.0, 20.0),
        xlqy_core::tr!("取消"),
    );
    if (cancel_clicked || esc_pressed) && state.claim_response(convo) {
        frame.events.push(UiEvent::DialogueCancel);
    }
}

pub(super) fn surface(frame: &mut ScreenFrame<'_>, id: &str, rect: (f32, f32, f32, f32)) {
    frame.record(
        id,
        "ui.screen-tree",
        UiNodeKind::Window,
        rect,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame
        .interactive_rects
        .push(frame.rect(rect.0, rect.1, rect.2, rect.3));
}
/// Extra opacity under the translucent source dialogue panels.
///
/// The source panel art is only ~40–45% opaque (alpha 102–150), so dialogue
/// text over bright map art is hard to read. A black backdrop of this alpha
/// under the panel raises the combined opacity to roughly 70% without
/// changing the shipped art. User request 2026-11-23: 「对话框的界面色彩可以调的暗一点」.
pub(super) const PANEL_BACKDROP_ALPHA: u8 = 120;

/// Paint a dialogue panel over its darkening backdrop.
pub(super) fn panel_image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: String,
    rect: (f32, f32, f32, f32),
) {
    ui.painter().rect_filled(
        frame.rect(rect.0, rect.1, rect.2, rect.3),
        0.0,
        egui::Color32::from_black_alpha(PANEL_BACKDROP_ALPHA),
    );
    image(ui, frame, uri, rect);
}
pub(super) fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: String,
    rect: (f32, f32, f32, f32),
) {
    paint(ui, &uri, frame.rect(rect.0, rect.1, rect.2, rect.3));
}
fn paint(ui: &egui::Ui, uri: &str, rect: egui::Rect) {
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}
pub(super) fn action(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
) -> bool {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    paint(
        ui,
        &assets::uri(assets::BUTTON[usize::from(response.is_pointer_button_down_on())]),
        frame.rect(rect.0, rect.1, rect.2, rect.3),
    );
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, rect.1 + 4.0, rect.2, 12.0).min,
        &[(label, TEXT)],
    );
    frame.record(
        id,
        "dialogue",
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.observe_interaction(id, response.hovered(), response.is_pointer_button_down_on());
    frame.resolve_geometry(id, Some(rect), Some(rect));
    response.clicked()
}
