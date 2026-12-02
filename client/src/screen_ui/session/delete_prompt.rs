//! The 删除角色 InputBox on the character-select screen (source
//! CharSelect.cpp:39-43): 「输入删除角色名称：」, an 18-byte edit box, 确定 and
//! 取消. It is modal: while it is up, clicks and Enter go to the box only.

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::{assets, frame::SessionFrame};

/// KmInputBox source rects, the same box the in-game prompts use
/// (`screen_ui/guild/layout.rs` MODAL*).
const PANEL: (f32, f32, f32, f32) = (300.0, 250.0, 201.0, 109.0);
const PROMPT: (f32, f32, f32, f32) = (315.0, 262.0, 172.0, 12.0);
const INPUT: (f32, f32, f32, f32) = (343.0, 284.0, 108.0, 13.0);
const CONFIRM: (f32, f32, f32, f32) = (325.0, 317.0, 74.0, 20.0);
const CANCEL: (f32, f32, f32, f32) = (402.0, 317.0, 74.0, 20.0);
const TEXT: egui::Color32 = egui::Color32::WHITE;

pub fn draw(ui: &mut egui::Ui, frame: &mut SessionFrame<'_>, draft: &str) {
    // A full-plane catcher above the screen keeps clicks off the rows and
    // buttons underneath.
    let plane_rect = frame.plane.rect;
    frame.interactive.push(plane_rect);
    let _ = ui.interact(
        plane_rect,
        egui::Id::new("session.character-select.delete.blocker"),
        egui::Sense::click(),
    );
    frame.image(
        ui,
        "session.character-select.delete",
        "session.character-select",
        "panel-input",
        assets::uri("dialogue/images/panel-input_f000.png"),
        PANEL,
    );
    let prompt = xlqy_core::tr!("输入删除角色名称：");
    ui.painter().text(
        frame.rect(PROMPT).left_center(),
        egui::Align2::LEFT_CENTER,
        prompt,
        crate::screen_ui::fonts::source(frame.plane.scale),
        TEXT,
    );
    frame.record(
        "session.character-select.delete.prompt",
        "session.character-select.delete",
        UiNodeKind::Text,
        PROMPT,
        vec![UiPaintTrace::Text {
            value: prompt.into(),
            role: "modal.prompt".into(),
            font_size_centi: 1200,
            color: "#ffffff".into(),
        }],
        None,
    );

    let input_rect = frame.rect(INPUT);
    frame.interactive.push(input_rect);
    let mut value = draft.to_owned();
    let response = ui.put(
        input_rect,
        egui::TextEdit::singleline(&mut value)
            .font(crate::screen_ui::fonts::source(frame.plane.scale))
            .text_color(TEXT)
            .frame(egui::Frame::NONE)
            .desired_width(input_rect.width()),
    );
    // KmInputBox keeps its edit box focused for as long as it is up.
    if !response.has_focus() {
        response.request_focus();
    }
    if response.changed() {
        frame
            .events
            .push(xlqy_app::SessionEvent::EditDeleteCharacterName(value));
    }
    frame.record(
        "session.character-select.delete.input",
        "session.character-select.delete",
        UiNodeKind::Container,
        INPUT,
        Vec::new(),
        Some("edit_delete_character_name"),
    );

    let submitted = ui.input(|input| input.key_pressed(egui::Key::Enter));
    let confirm = frame.button(
        ui,
        "session.character-select.delete.confirm",
        "session.character-select.delete",
        CONFIRM,
        xlqy_core::tr!("确定"),
        true,
        false,
        xlqy_app::SessionEvent::SubmitCharacterDelete,
    );
    if submitted && !confirm.clicked() {
        frame
            .events
            .push(xlqy_app::SessionEvent::SubmitCharacterDelete);
    }
    frame.button(
        ui,
        "session.character-select.delete.cancel",
        "session.character-select.delete",
        CANCEL,
        xlqy_core::tr!("取消"),
        true,
        false,
        xlqy_app::SessionEvent::CancelCharacterDelete,
    );
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        frame
            .events
            .push(xlqy_app::SessionEvent::CancelCharacterDelete);
    }
}
