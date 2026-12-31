//! XLQY 3.0 墨玉描金 Vending Messages Board (`WindowId::VendingMessages`).

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::{UiEvent, VendingMessagesView, WindowId};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, glass, root::SourcePlane};

use super::chrome::{
    paint_close_button, paint_obsidian_panel, paint_styled_button, ButtonVariant, BRONZE_EDGE,
    BRONZE_SOFT, FAINT_JADE, GOLD_BRIGHT, GOLD_DIM, IVORY_INK, WELL_BG,
};

const WINDOW: (f32, f32, f32, f32) = (482.0, 22.0, 310.0, 496.0);
const CLOSE: (f32, f32, f32, f32) = (WINDOW.0 + WINDOW.2 - 28.0, WINDOW.1 + 9.0, 20.0, 20.0);
const LIST: (f32, f32, f32, f32) = (WINDOW.0 + 12.0, WINDOW.1 + 48.0, WINDOW.2 - 24.0, 376.0);
const INPUT: (f32, f32, f32, f32) = (WINDOW.0 + 12.0, WINDOW.1 + 440.0, 204.0, 28.0);
const POST: (f32, f32, f32, f32) = (WINDOW.0 + 222.0, WINDOW.1 + 440.0, 76.0, 28.0);
const ROW_HEIGHT: f32 = 17.5;
const VISIBLE_ROWS: usize = 21;

#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    _assets: &ScreenAssets,
    view: &VendingMessagesView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let plane = plane.place_window(WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    egui::Area::new("xlqy.screen.vending.messages".into())
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(plane.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3).min)
        .show(context, |ui| {
            ui.set_min_size(plane.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3).size());
            let s = frame.plane.scale;
            let window = frame.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);
            frame.claim_surface(ui, "window.VendingMessages", window);
            frame.record(
                "window.VendingMessages",
                "ui.screen-tree",
                UiNodeKind::Window,
                WINDOW,
                Vec::new(),
                Some("screen_input_capture"),
            );

            paint_obsidian_panel(ui, &frame, WINDOW);
            glass::text(
                ui,
                &frame,
                (WINDOW.0 + 14.0, WINDOW.1 + 8.0, 200.0, 22.0),
                (xlqy_core::tr!("摆摊留言板"), 11.2, GOLD_BRIGHT),
                Align2::LEFT_CENTER,
            );
            if paint_close_button(
                ui,
                &mut frame,
                "vending.messages.close",
                "window.VendingMessages",
                CLOSE,
            ) {
                frame
                    .events
                    .push(UiEvent::CloseWindow(WindowId::VendingMessages));
            }

            let list_rect = frame.rect(LIST.0, LIST.1, LIST.2, LIST.3);
            ui.painter()
                .rect_filled(list_rect, CornerRadius::same((4.0 * s) as u8), WELL_BG);
            ui.painter().rect_stroke(
                list_rect,
                CornerRadius::same((4.0 * s) as u8),
                Stroke::new(0.8 * s, BRONZE_SOFT),
                StrokeKind::Inside,
            );

            let scroll_id = egui::Id::new("vending.messages.scroll");
            let max_scroll = view.words.len().saturating_sub(VISIBLE_ROWS);
            let mut scroll = ui
                .ctx()
                .data_mut(|d| d.get_temp::<usize>(scroll_id).unwrap_or(0))
                .min(max_scroll);
            let wheel = ui.input(|i| {
                i.pointer
                    .hover_pos()
                    .filter(|p| list_rect.contains(*p))
                    .map(|_| i.smooth_scroll_delta.y)
                    .unwrap_or(0.0)
            });
            if wheel > 0.0 {
                scroll = scroll.saturating_sub(1);
            } else if wheel < 0.0 {
                scroll = (scroll + 1).min(max_scroll);
            }
            ui.ctx().data_mut(|d| d.insert_temp(scroll_id, scroll));

            if view.words.is_empty() {
                glass::text(
                    ui,
                    &frame,
                    LIST,
                    (xlqy_core::tr!("暂无摊位留言，可在下方发送询价或砍价留言"), 8.8, FAINT_JADE),
                    Align2::CENTER_CENTER,
                );
            } else {
                for (visible_idx, (index, word)) in view
                    .words
                    .iter()
                    .enumerate()
                    .skip(scroll)
                    .take(VISIBLE_ROWS)
                    .enumerate()
                {
                    let row = (
                        LIST.0 + 4.0,
                        LIST.1 + 4.0 + visible_idx as f32 * ROW_HEIGHT,
                        LIST.2 - 8.0,
                        ROW_HEIGHT,
                    );
                    let rect = frame.rect(row.0, row.1, row.2, row.3);
                    let response =
                        frame.interact(ui, &format!("vending.messages.row.{index}"), rect);
                    if index == view.selected {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same((3.0 * s) as u8),
                            Color32::from_rgba_unmultiplied(184, 142, 68, 52),
                        );
                    }
                    let color = if word.author == view.seller_name {
                        GOLD_BRIGHT
                    } else if word.author == view.viewer_name {
                        IVORY_INK
                    } else {
                        Color32::from_rgb(122, 214, 232)
                    };
                    let value = format!("{}：{}", word.author, word.word);
                    glass::text(ui, &frame, row, (&value, 9.2, color), Align2::LEFT_CENTER);
                    if response.clicked() {
                        frame.events.push(UiEvent::VendingWordSelected {
                            index,
                            author: word.author.clone(),
                        });
                    }
                    frame.record(
                        format!("vending.messages.row.{index}"),
                        "window.VendingMessages",
                        UiNodeKind::Button,
                        row,
                        vec![glass::text_trace(&value, "vending-word", 9.2, color)],
                        Some("typed_ui_event"),
                    );
                }
            }

            let input_rect = frame.rect(INPUT.0, INPUT.1, INPUT.2, INPUT.3);
            frame.interactive_rects.push(input_rect);
            ui.painter()
                .rect_filled(input_rect, CornerRadius::same((4.0 * s) as u8), WELL_BG);
            ui.painter().rect_stroke(
                input_rect,
                CornerRadius::same((4.0 * s) as u8),
                Stroke::new(0.9 * s, BRONZE_EDGE),
                StrokeKind::Inside,
            );
            let mut draft = limit_chars(&view.draft, 28);
            let inner = egui::Rect::from_min_max(
                Pos2::new(input_rect.left() + 6.0 * s, input_rect.top() + 3.0 * s),
                Pos2::new(input_rect.right() - 6.0 * s, input_rect.bottom() - 3.0 * s),
            );
            let mut enter = false;
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut draft)
                        .id_source("vending.messages.input")
                        .frame(egui::Frame::NONE)
                        .font(glass::font(&frame, 9.5))
                        .text_color(IVORY_INK)
                        .hint_text(xlqy_core::tr!("输入留言（最多14字）..."))
                        .desired_width(inner.width()),
                );
                if response.changed() {
                    frame
                        .events
                        .push(UiEvent::VendingWordDraftChanged(limit_chars(&draft, 28)));
                }
                enter =
                    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            });
            frame.record(
                "vending.messages.input",
                "window.VendingMessages",
                UiNodeKind::Container,
                INPUT,
                Vec::new(),
                Some("typed_ui_event"),
            );

            let clicked = paint_styled_button(
                ui,
                &mut frame,
                "vending.messages.post",
                "window.VendingMessages",
                POST,
                xlqy_core::tr!("留言"),
                ButtonVariant::PrimaryGold,
            );
            if let Some(post) = ui.ctx().read_response(egui::Id::new("vending.messages.post")) {
                post.on_hover_text(xlqy_core::tr!("按DEL键删除选中留言"));
            }
            if enter || clicked {
                frame.events.push(UiEvent::VendingWordPostRequested {
                    seller_id: view.seller_id.clone(),
                });
            }
            if view.owner
                && !view.words.is_empty()
                && context.input(|input| input.key_pressed(egui::Key::Delete))
            {
                frame.events.push(UiEvent::VendingWordDeleteRequested {
                    seller_id: view.seller_id.clone(),
                    index: view.selected.min(view.words.len() - 1) as u8,
                });
            }

            // Subtle owner delete hint at bottom
            if view.owner {
                glass::text(
                    ui,
                    &frame,
                    (WINDOW.0 + 12.0, WINDOW.1 + 472.0, WINDOW.2 - 24.0, 14.0),
                    (xlqy_core::tr!("摊主提示：选中留言后按 Delete 键可删除"), 7.8, GOLD_DIM),
                    Align2::LEFT_CENTER,
                );
            }
        });
}

/// LeaveWordLog.cpp:61 `m_WordBox.m_MaxLength = 28` counts GBK bytes.
fn limit_chars(value: &str, maximum: usize) -> String {
    let value: String = value.chars().filter(|value| !value.is_control()).collect();
    xlqy_core::truncate_source_bytes(&value, maximum).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_word_limit_counts_gbk_bytes() {
        let value = format!("{}\n", "仙".repeat(31));
        let limited = limit_chars(&value, 28);
        assert_eq!(limited.chars().count(), 14);
        assert!(!limited.contains('\n'));
        assert!(limited.is_char_boundary(limited.len()));
    }
}
