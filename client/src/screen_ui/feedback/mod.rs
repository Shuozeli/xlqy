//! 问题反馈 window (`WindowId::Feedback`, `docs/feedback.md`) in the 活动中心
//! glass style: a text of several lines, what is sent along with it, 发送 and
//! the server's answer.

#[cfg(test)]
mod tests;

use bevy_egui::egui::{self, Align2, CornerRadius};
use xlqy_core::feedback::{FeedbackAnswer, FeedbackEvent, FeedbackView, MAX_CHARS};
use xlqy_core::{UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::glass::{self, Capsule, Place, SourceRect};
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

const PARENT: &str = "feedback";
/// The sheet in the 800x600 source plane.
pub(crate) const SHEET: SourceRect = (190.0, 110.0, 420.0, 330.0);
const X: f32 = SHEET.0 + 16.0;
const WIDTH: f32 = SHEET.2 - 32.0;
const HINT: SourceRect = (X, SHEET.1 + 52.0, WIDTH, 30.0);
const TEXT: SourceRect = (X, SHEET.1 + 86.0, WIDTH, 130.0);
const DETAILS: SourceRect = (X, SHEET.1 + 222.0, WIDTH, 40.0);
const NOTICE: SourceRect = (X, SHEET.1 + 264.0, WIDTH, 20.0);
const FOOTER_Y: f32 = SHEET.1 + SHEET.3 - 40.0;

/// `details` is what the client says about itself; it is shown before it is
/// sent.
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    (view, details): (Option<&FeedbackView>, &str),
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let Some(view) = view else {
        return;
    };
    let plane = plane.place_window(SHEET);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let sheet = frame.rect(SHEET.0, SHEET.1, SHEET.2, SHEET.3);
    egui::Area::new("xlqy.screen.feedback".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(sheet.min)
        .default_size(sheet.size())
        .show(context, |ui| {
            ui.set_min_size(sheet.size());
            draw_inside(ui, &mut frame, view, details, sheet);
        });
}

fn draw_inside(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &FeedbackView, details: &str, sheet: egui::Rect) {
    frame.claim_surface(ui, PARENT, sheet);
    frame.record(PARENT, "ui.screen-tree", UiNodeKind::Window, SHEET, Vec::new(), Some("screen_input_capture"));
    glass::paint_sheet(ui, frame, SHEET);
    let header = glass::Header {
        parent: PARENT,
        window: SHEET,
        icon: None,
        title: xlqy_core::tr!("问题反馈"),
        subtitle: (xlqy_core::tr!("遇到问题，写给我们"), theme::LABEL_2),
        close_id: "feedback.close",
        close: UiEvent::CloseWindow(WindowId::Feedback),
        guide: None,
    };
    glass::header(ui, frame, header);
    let hint = xlqy_core::tr!("请写下你在做什么、看到了什么。角色名、等级、所在位置和下面这行信息会一起发送，请不要写密码。");
    note(ui, frame, "feedback.hint", HINT, (hint, 9.5, theme::LABEL_2));
    text_box(ui, frame, view);
    note(ui, frame, "feedback.details", DETAILS, (details, 8.5, theme::LABEL_3));
    notice(ui, frame, view);

    let count = format!("{}/{MAX_CHARS}", view.chars);
    glass::label(ui, frame, (X, FOOTER_Y, 100.0, 26.0), &count, 10.0, theme::LABEL_2);
    let place = Place { parent: PARENT, id: "feedback.send", src: (X + WIDTH - 120.0, FOOTER_Y, 120.0, 26.0) };
    let label = if view.sending { xlqy_core::tr!("正在发送…") } else { xlqy_core::tr!("发送") };
    let send = UiEvent::Feedback(FeedbackEvent::Send { details: details.to_owned() });
    glass::capsule_button(ui, frame, place, (label, "feedback.action", Capsule::Primary), view.can_send, send);
}

/// Small wrapped text, traced as `id`.
fn note(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, id: &str, src: SourceRect, (text, size, color): (&str, f32, egui::Color32)) {
    glass::paragraph(ui, frame, src, (text, size, color));
    let paint = vec![glass::text_trace(text, id, size, color)];
    frame.record(id, PARENT, UiNodeKind::Text, src, paint, None);
}

fn text_box(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &FeedbackView) {
    let s = frame.plane.scale;
    let well = frame.rect(TEXT.0, TEXT.1, TEXT.2, TEXT.3);
    ui.painter().rect_filled(well, CornerRadius::same((7.0 * s) as u8), theme::WELL_BG);
    let inside = well.shrink(8.0 * s);
    let font = glass::font(frame, 11.0);
    let mut text = view.draft.clone();
    ui.scope_builder(egui::UiBuilder::new().max_rect(inside), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("feedback.scroll")
            .max_height(inside.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let hint = egui::RichText::new(xlqy_core::tr!("在这里写…")).color(theme::LABEL_3);
                // Its own `min_size` counts for the width alone.
                let response = ui.add_sized(
                    inside.size(),
                    egui::TextEdit::multiline(&mut text)
                        .id(egui::Id::new("feedback.text"))
                        .font(font)
                        .text_color(theme::LABEL)
                        .frame(egui::Frame::NONE)
                        .hint_text(hint)
                        .char_limit(MAX_CHARS)
                        .interactive(!view.sending)
                        .desired_width(inside.width()),
                );
                if response.changed() {
                    frame.events.push(UiEvent::Feedback(FeedbackEvent::Edit(text)));
                }
            });
    });
    frame.interactive_rects.push(well);
    let paint = vec![glass::text_trace(&view.draft, "feedback.text", 11.0, theme::LABEL)];
    frame.record("feedback.text", PARENT, UiNodeKind::Container, TEXT, paint, Some("text_input"));
}

/// What became of the last text.
fn notice(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, view: &FeedbackView) {
    let Some(answer) = view.answer else {
        return;
    };
    let ink = if answer == FeedbackAnswer::Stored { theme::IOS_GREEN } else { theme::IOS_ORANGE };
    glass::text(ui, frame, NOTICE, (answer.message(), 10.0, ink), Align2::LEFT_CENTER);
    let paint = vec![glass::text_trace(answer.message(), "feedback.notice", 10.0, ink)];
    frame.record("feedback.notice", PARENT, UiNodeKind::Text, NOTICE, paint, None);
}
