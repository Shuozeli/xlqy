//! KmMessageBox (GameClient MessageBox.cpp), the `GpGame->ShowMessage`
//! popup: `face/消息提示.img` (317x157) at (240, 180), a three-line message
//! label at window (40, 50) 240 px wide with 14 px lines, and 确定 at
//! (60, 122) / 取消 at (186, 122), 74x20 `face/button/按钮.img` buttons.
//! Both buttons always show. A confirm runs its OK event on 确定; a plain
//! notice (`ShowMessage(Text)` without an event) only closes on either.
//! This is a different window from the KmInputBox quantity/name prompt.
use crate::{
    screen_ui::{frame::ScreenFrame, hud::assets, source_text},
    ui,
};
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

/// Window rect (MessageBox.cpp:11-14).
pub const RECT: (f32, f32, f32, f32) = (240.0, 180.0, 317.0, 157.0);
/// m_Message: `Init(40, 50, 240, 12)`, `m_LineHeight = 14`, `m_LineNum = 3`.
pub const MESSAGE: (f32, f32, f32, f32) = (280.0, 230.0, 240.0, 42.0);
const LINE: f32 = 14.0;
const LINES: usize = 3;
/// m_Ok / m_Cancel: `Init(60, 122, 74, 20)` and `Init(186, 122, 74, 20)`.
pub const OK: (f32, f32, f32, f32) = (300.0, 302.0, 74.0, 20.0);
pub const CANCEL: (f32, f32, f32, f32) = (426.0, 302.0, 74.0, 20.0);
/// KmUiNode's default `m_Color = 0xffff`.
const TEXT: egui::Color32 = egui::Color32::WHITE;
const MULTI_WIDTH: f32 = 396.0;
const MULTI_TEXT_WIDTH: f32 = 344.0;
const MULTI_LINE: f32 = 16.0;
const MULTI_MAX_LINES: usize = 16;
const MULTI_TITLE_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 224, 120);
const MULTI_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(12, 22, 24, 244);
const MULTI_BORDER: egui::Color32 = egui::Color32::from_rgb(198, 162, 92);

/// Panel rectangle for `message`: classic `KmMessageBox` for single-paragraph
/// messages, or an expanded centered modal when `message` contains explicit `\n`.
pub fn panel_rect(message: &str) -> (f32, f32, f32, f32) {
    if !message.contains('\n') {
        return RECT;
    }
    let count = multiline_plain(message).len().max(1) as f32;
    let h = (26.0 + count * MULTI_LINE + 16.0 + 20.0 + 18.0).clamp(RECT.3, 460.0);
    let x = (800.0 - MULTI_WIDTH) * 0.5;
    let y = ((600.0 - h) * 0.5).max(40.0);
    (x, y, MULTI_WIDTH, h)
}

fn wrap_paragraph(paragraph: &str, max_width: f32) -> Vec<String> {
    if paragraph.is_empty() {
        return vec![String::new()];
    }
    if xlqy_core::i18n::text::contains_cjk(paragraph) {
        let mut out = Vec::new();
        let mut line = String::new();
        for character in paragraph.chars() {
            let mut next = line.clone();
            next.push(character);
            if source_text::width(&next) > max_width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
                line.push(character);
            } else {
                line = next;
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
        out
    } else {
        crate::screen_ui::image_locale::wrap(paragraph, (max_width / 6.0) as usize)
    }
}

fn multiline_plain(message: &str) -> Vec<String> {
    let mut out = Vec::new();
    for para in message.split('\n') {
        out.extend(wrap_paragraph(para, MULTI_TEXT_WIDTH));
    }
    out.truncate(MULTI_MAX_LINES);
    out
}

/// One painted run of a message line.
pub type Run = (String, egui::Color32);

/// `<color=r,g,b>..</color>` runs, as KmDotFont::DrawText parses them
/// (blade/src/KmDotFont.cpp:158-190); text outside a tag is white.
pub fn runs(message: &str) -> Vec<(char, egui::Color32)> {
    let mut out = Vec::new();
    let mut color = TEXT;
    let mut rest = message;
    while !rest.is_empty() {
        if let Some(tag) = rest.strip_prefix("<color=") {
            if let Some(end) = tag.find('>') {
                let rgb: Vec<u8> = tag[..end].split(',').filter_map(|v| v.trim().parse().ok()).collect();
                if let [r, g, b] = rgb[..] {
                    color = egui::Color32::from_rgb(r, g, b);
                }
                rest = &tag[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("</color>") {
            color = TEXT;
            rest = after;
            continue;
        }
        let Some(character) = rest.chars().next() else {
            break;
        };
        out.push((character, color));
        rest = &rest[character.len_utf8()..];
    }
    out
}

/// The message split the way GpDotFont `SetLines(240, 14, 3)` lays it out,
/// each line as coloured runs.
pub fn colored_lines(message: &str) -> Vec<Vec<Run>> {
    let chars = runs(message);
    let plain: String = chars.iter().map(|(character, _)| *character).collect();
    let mut cursor = chars.iter().peekable();
    lines(&plain)
        .into_iter()
        .map(|line| {
            let mut line_runs: Vec<Run> = Vec::new();
            for wanted in line.chars() {
                // Word wrapping drops the break spaces; skip to the next match.
                while cursor.peek().is_some_and(|(character, _)| *character != wanted) {
                    cursor.next();
                }
                let Some((character, color)) = cursor.next() else { break };
                match line_runs.last_mut() {
                    Some((text, last)) if last == color => text.push(*character),
                    _ => line_runs.push((character.to_string(), *color)),
                }
            }
            line_runs
        })
        .collect()
}

/// The plain message split the way GpDotFont `SetLines(240, 14, 3)` lays it
/// out: Chinese breaks at the 240 px edge, translated text at word boundaries.
pub fn lines(message: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if xlqy_core::i18n::text::contains_cjk(message) {
        let mut line = String::new();
        for character in message.chars() {
            let mut next = line.clone();
            next.push(character);
            if source_text::width(&next) > MESSAGE.2 && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line.push(character);
            } else {
                line = next;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
    } else {
        lines = crate::screen_ui::image_locale::wrap(message, (MESSAGE.2 / 6.0) as usize);
    }
    lines.truncate(LINES);
    lines
}

/// Paint the box for `message`; returns which of 确定/取消 was clicked.
pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, message: &str) -> (bool, bool) {
    if message.contains('\n') {
        return draw_multiline(ui, frame, message);
    }
    let panel = frame.rect(RECT.0, RECT.1, RECT.2, RECT.3);
    let uri = assets::frame_uri("chat-message-box-panel", 0);
    let state = assets::paint(ui, uri.clone(), panel);
    frame
        .interactive_rects
        .push(frame.plane.rect);
    frame.record(
        "modal",
        "ui.screen-tree",
        UiNodeKind::Window,
        RECT,
        vec![UiPaintTrace::Image {
            asset_id: "chat-message-box-panel".into(),
            mode: UiImageMode::Exact,
        }],
        Some("screen_input_capture"),
    );
    frame.observe_image("modal", uri, state);
    frame.observe_image_size("modal", [317, 157]);
    frame.resolve_geometry("modal", Some(RECT), Some(RECT));
    for (index, line_runs) in colored_lines(message).iter().enumerate() {
        let line: String = line_runs.iter().map(|run| run.0.as_str()).collect();
        let segments: Vec<(&str, egui::Color32)> =
            line_runs.iter().map(|run| (run.0.as_str(), run.1)).collect();
        let rect = (MESSAGE.0, MESSAGE.1 + index as f32 * LINE, MESSAGE.2, 12.0);
        let id = if index == 0 {
            "modal.prompt".to_owned()
        } else {
            format!("modal.prompt.{index}")
        };
        let size = source_text::paint(
            ui,
            frame.plane,
            frame.rect(rect.0, rect.1, 1.0, 1.0).min,
            &segments,
        );
        frame.record(
            &id,
            "modal",
            UiNodeKind::Text,
            rect,
            vec![UiPaintTrace::Text {
                value: line.clone(),
                role: "modal.prompt".into(),
                font_size_centi: 1200,
                color: "#ffffff".into(),
            }],
            None,
        );
        frame.observe_text(&id, &line, 12.0, size);
        frame.resolve_geometry(&id, Some(rect), None);
    }
    let ok = button(ui, frame, "modal.confirm", OK, xlqy_core::tr!("确定"));
    let cancel = button(ui, frame, "modal.cancel", CANCEL, xlqy_core::tr!("取消"));
    (ok, cancel)
}

fn draw_multiline(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, message: &str) -> (bool, bool) {
    let box_rect = panel_rect(message);
    let panel = frame.rect(box_rect.0, box_rect.1, box_rect.2, box_rect.3);
    frame.interactive_rects.push(frame.plane.rect);
    ui.painter().rect_filled(panel, 4.0, MULTI_BG);
    ui.painter().rect_stroke(
        panel,
        4.0,
        egui::Stroke::new(1.5, MULTI_BORDER),
        egui::StrokeKind::Inside,
    );
    frame.record("modal", "ui.screen-tree", UiNodeKind::Window, box_rect, Vec::new(), Some("screen_input_capture"));
    frame.resolve_geometry("modal", Some(box_rect), Some(box_rect));
    let text_x = box_rect.0 + 26.0;
    let text_y = box_rect.1 + 24.0;
    for (index, line) in multiline_plain(message).iter().enumerate() {
        let color = if index == 0 { MULTI_TITLE_COLOR } else { TEXT };
        let rect = (text_x, text_y + index as f32 * MULTI_LINE, MULTI_TEXT_WIDTH, 12.0);
        let id = if index == 0 { "modal.prompt".to_owned() } else { format!("modal.prompt.{index}") };
        if !line.is_empty() {
            let size = source_text::paint(ui, frame.plane, frame.rect(rect.0, rect.1, 1.0, 1.0).min, &[(line.as_str(), color)]);
            frame.record(
                &id,
                "modal",
                UiNodeKind::Text,
                rect,
                vec![UiPaintTrace::Text { value: line.clone(), role: "modal.prompt".into(), font_size_centi: 1200, color: "#ffffff".into() }],
                None,
            );
            frame.observe_text(&id, line, 12.0, size);
            frame.resolve_geometry(&id, Some(rect), None);
        }
    }
    let btn_y = box_rect.1 + box_rect.3 - 38.0;
    let ok_rect = (box_rect.0 + 76.0, btn_y, 74.0, 20.0);
    let cancel_rect = (box_rect.0 + box_rect.2 - 76.0 - 74.0, btn_y, 74.0, 20.0);
    let ok = button(ui, frame, "modal.confirm", ok_rect, xlqy_core::tr!("确定"));
    let cancel = button(ui, frame, "modal.cancel", cancel_rect, xlqy_core::tr!("取消"));
    (ok, cancel)
}

/// Draw `modal` (a confirm or notice) and turn the clicks into its events.
pub fn draw_modal(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, message: &str) {
    let (ok, cancel) = draw(ui, frame, message);
    // KmMessageBox::OnKeyDown: Return runs 确定 (Escape is the global cancel).
    let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
    if ok || enter {
        frame.events.push(ui::UiEvent::ModalConfirm);
    } else if cancel {
        frame.events.push(ui::UiEvent::ModalCancel);
    }
}

fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
) -> bool {
    let hit = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = frame.interact(ui, id, hit);
    let pressed = response.is_pointer_button_down_on();
    let uri = assets::frame_uri("chat-message-box-button", usize::from(pressed));
    let paint = (rect.0, rect.1, 72.0, 19.0);
    let state = assets::paint(ui, uri.clone(), frame.rect(paint.0, paint.1, paint.2, paint.3));
    // KmUiButton::Draw centres `strlen * 6` and drops (20 - 12) / 2.
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    let text_size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, rect.1 + 4.0, 1.0, 1.0).min,
        &[(label, TEXT)],
    );
    frame.record(
        id,
        "modal",
        UiNodeKind::Button,
        rect,
        vec![
            UiPaintTrace::Image {
                asset_id: "chat-message-box-button".into(),
                mode: UiImageMode::Exact,
            },
            UiPaintTrace::Text {
                value: label.into(),
                role: id.into(),
                font_size_centi: 1200,
                color: "#ffffff".into(),
            },
        ],
        Some("typed_ui_event"),
    );
    frame.observe_image(id, uri, state);
    frame.observe_image_size(id, [72, 19]);
    frame.observe_interaction(id, response.hovered(), pressed);
    frame.observe_text(id, label, 12.0, text_size);
    frame.resolve_geometry(id, Some(paint), Some(rect));
    response.clicked()
}
