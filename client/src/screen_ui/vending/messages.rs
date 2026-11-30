use bevy_egui::egui;
use xlqy_core::{UiEvent, VendingMessagesView, WindowId};
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane, source_text};

use super::{button, paint_image, TEXT};

const WINDOW: (f32, f32, f32, f32) = (490.0, 18.0, 309.0, 376.0);
const CLOSE: (f32, f32, f32, f32) = (779.0, 28.0, 15.0, 15.0);
const LIST: (f32, f32, f32, f32) = (520.0, 60.0, 253.0, 294.0);
const INPUT: (f32, f32, f32, f32) = (520.0, 366.0, 180.0, 15.0);
const POST: (f32, f32, f32, f32) = (700.0, 363.0, 74.0, 20.0);
const ROW_HEIGHT: f32 = 14.0;
/// LeaveWordLog.cpp:46-49: a 294 px list of 14 px lines shows 21 rows.
const VISIBLE_ROWS: usize = 21;

#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    view: &VendingMessagesView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    egui::Area::new("xlqy.screen.vending.messages".into())
        .order(egui::Order::Foreground)
        .fixed_pos(plane.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3).min)
        .show(context, |ui| {
            ui.set_min_size(plane.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3).size());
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

            // The original `face/摆摊留言.Img` is still missing from the
            // exported asset set. Keep this fallback explicit in the semantic
            // trace so a functional pass cannot be mistaken for visual parity.
            paint_image(
                ui,
                &mut frame,
                assets.image("panel-vending"),
                "vending.messages.panel-fallback",
                "panel-vending",
                WINDOW,
            );
            ui.painter().rect_filled(
                frame.rect(498.0, 45.0, 293.0, 341.0),
                0.0,
                egui::Color32::from_rgba_premultiplied(8, 8, 12, 242),
            );
            source_text::paint(
                ui,
                frame.plane,
                frame.rect(510.0, 30.0, 1.0, 1.0).min,
                &[(xlqy_core::tr!("摆摊留言"), TEXT)],
            );
            if button(
                ui,
                &mut frame,
                assets,
                "vending.messages.close",
                "window.VendingMessages",
                "button-close",
                CLOSE,
                None,
            ) {
                frame
                    .events
                    .push(UiEvent::CloseWindow(WindowId::VendingMessages));
            }

            let scroll_id = egui::Id::new("vending.messages.scroll");
            let max_scroll = view.words.len().saturating_sub(VISIBLE_ROWS);
            let mut scroll = ui
                .ctx()
                .data_mut(|d| d.get_temp::<usize>(scroll_id).unwrap_or(0))
                .min(max_scroll);
            let list_rect = frame.rect(LIST.0, LIST.1, LIST.2, LIST.3);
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
            for (visible_idx, (index, word)) in view
                .words
                .iter()
                .enumerate()
                .skip(scroll)
                .take(VISIBLE_ROWS)
                .enumerate()
            {
                let row = (
                    LIST.0,
                    LIST.1 + visible_idx as f32 * ROW_HEIGHT,
                    LIST.2,
                    ROW_HEIGHT,
                );
                let rect = frame.rect(row.0, row.1, row.2, row.3);
                let response = frame.interact(ui, &format!("vending.messages.row.{index}"), rect);
                if index == view.selected {
                    ui.painter().rect_filled(
                        rect,
                        0.0,
                        egui::Color32::from_rgba_premultiplied(255, 255, 255, 28),
                    );
                }
                let color = if word.author == view.seller_name {
                    egui::Color32::from_rgb(255, 255, 128)
                } else if word.author == view.viewer_name {
                    egui::Color32::WHITE
                } else {
                    egui::Color32::from_rgb(100, 230, 255)
                };
                let value = format!("{}：{}", word.author, word.word);
                let size = source_text::paint(
                    ui,
                    frame.plane,
                    frame.rect(row.0, row.1, 1.0, 1.0).min,
                    &[(&value, color)],
                );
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
                    vec![UiPaintTrace::Text {
                        value: value.clone(),
                        role: "vending-word".into(),
                        font_size_centi: 1200,
                        color: if word.author == view.seller_name {
                            "vending.owner"
                        } else if word.author == view.viewer_name {
                            "vending.self"
                        } else {
                            "vending.other"
                        }
                        .into(),
                    }],
                    Some("typed_ui_event"),
                );
                frame.observe_text(&format!("vending.messages.row.{index}"), &value, 12.0, size);
                frame.resolve_geometry(
                    &format!("vending.messages.row.{index}"),
                    Some(row),
                    Some(row),
                );
            }

            let input_rect = frame.rect(INPUT.0, INPUT.1, INPUT.2, INPUT.3);
            frame.interactive_rects.push(input_rect);
            let mut draft = limit_chars(&view.draft, 28);
            let response = ui.put(
                input_rect,
                egui::TextEdit::singleline(&mut draft)
                    .id_source("vending.messages.input")
                    .frame(egui::Frame::NONE)
                    .font(crate::screen_ui::fonts::source(frame.plane.scale))
                    .text_color(TEXT)
                    .desired_width(input_rect.width()),
            );
            if response.changed() {
                frame
                    .events
                    .push(UiEvent::VendingWordDraftChanged(limit_chars(&draft, 28)));
            }
            let enter =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            frame.record(
                "vending.messages.input",
                "window.VendingMessages",
                UiNodeKind::Container,
                INPUT,
                Vec::new(),
                Some("typed_ui_event"),
            );
            frame.resolve_geometry("vending.messages.input", Some(INPUT), Some(INPUT));

            // LeaveWordLog.cpp:55-57: the 留言 button carries the delete hint
            // for every viewer.
            let clicked = button(
                ui,
                &mut frame,
                assets,
                "vending.messages.post",
                "window.VendingMessages",
                "button-character",
                POST,
                Some(xlqy_core::tr!("留言")),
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
        // Arrange
        let value = format!("{}\n", "仙".repeat(31));

        // Act
        let limited = limit_chars(&value, 28);

        // Assert
        assert_eq!(limited.chars().count(), 14);
        assert!(!limited.contains('\n'));
        assert!(limited.is_char_boundary(limited.len()));
    }
}
