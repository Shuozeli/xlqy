//! Chat and system log chrome: the source scrollbar (track, thumb drag and
//! arrows) and the optional 聊天背景 line backing.
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::ui;

use super::super::{assets, HudFrame};

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_scrollbar(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    parent: &str,
    left: f32,
    top: f32,
    bottom: f32,
    line_count: usize,
    page_size: usize,
    line_index: usize,
    event: fn(usize) -> ui::UiEvent,
) {
    let middle_len = (bottom - top - 22.0).max(0.0);
    let middle_pos = if line_count == 0 {
        0.0
    } else {
        middle_len * line_index.min(line_count) as f32 / line_count as f32
    };
    let thumb_id = egui::Id::new(format!("{parent}.scroll.thumb"));
    let max_scroll = line_count.saturating_sub(page_size);
    // Preserve the original scrollbar artwork, but let the outer strip resize the HUD.
    let grip = super::handles::LEFT_GRIP;
    let track_rect = frame.rect(left + grip, top + 11.0, 11.0 - grip, middle_len.max(1.0));
    frame.interactive_rects.push(track_rect);
    let track_response = ui.interact(
        track_rect,
        egui::Id::new(format!("{parent}.scroll.track")),
        egui::Sense::click(),
    );
    if track_response.clicked() {
        if let Some(pointer) = track_response.interact_pointer_pos() {
            let source_y = (pointer.y - frame.plane.origin.y) / frame.plane.scale;
            let thumb_y = bottom - middle_pos - 11.0;
            let target = if source_y < thumb_y {
                (line_index + page_size).min(max_scroll)
            } else {
                line_index.saturating_sub(page_size)
            };
            frame.events.push(event(target));
        }
    }
    for (id, asset, y) in [
        ("up", "chat-scroll-up", top),
        ("thumb", "chat-scroll-thumb", bottom - middle_pos - 11.0),
        ("down", "chat-scroll-down", bottom),
    ] {
        let semantic = format!("{parent}.scroll.{id}");
        let source = (left, y, 11.0, 11.0);
        let artwork = frame.rect(source.0, source.1, source.2, source.3);
        let rect = frame.rect(left + grip, y, 11.0 - grip, 11.0);
        let response = if id == "thumb" {
            frame.interactive_rects.push(rect);
            ui.interact(rect, thumb_id, egui::Sense::click_and_drag())
        } else {
            frame.interact(ui, &semantic, rect)
        };
        let uri = assets::frame_uri(asset, 0);
        let state = assets::paint(ui, uri.clone(), artwork);
        if id == "thumb" && response.dragged() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let source_y = (pointer.y - frame.plane.origin.y) / frame.plane.scale;
                let target = scroll_index_from_thumb_y(source_y, top, bottom, max_scroll);
                if target != line_index {
                    frame.events.push(event(target));
                }
            }
        } else if response.clicked() {
            let target = match id {
                "up" => (line_index + page_size).min(max_scroll),
                "down" => line_index.saturating_sub(page_size),
                _ => line_index,
            };
            frame.events.push(event(target));
        }
        frame.record(
            semantic.clone(),
            parent,
            UiNodeKind::Button,
            source,
            vec![UiPaintTrace::Image {
                asset_id: asset.into(),
                mode: UiImageMode::Exact,
            }],
            Some("typed_ui_event"),
        );
        frame.observe_image(&semantic, uri, state);
        frame.observe_interaction(
            &semantic,
            response.hovered(),
            response.is_pointer_button_down_on(),
        );
    }
}

pub(super) fn draw_line_background(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    model: &ui::UiModel,
    source: (f32, f32, f32, f32),
    parent: &str,
) {
    if !model.system_options[ui::SystemOption::ChatBackground.index()] {
        return;
    }
    let source = (source.0, source.1 - 1.0, source.2, source.3);
    ui.painter().rect_filled(
        frame.rect(source.0, source.1, source.2, source.3),
        0.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 120),
    );
    frame.record(
        format!("{parent}.line-background.{}", source.1),
        parent,
        UiNodeKind::Panel,
        source,
        Vec::new(),
        None,
    );
}

pub(super) fn scroll_index_from_thumb_y(
    source_y: f32,
    top: f32,
    bottom: f32,
    max_scroll: usize,
) -> usize {
    let travel = (bottom - top - 22.0).max(1.0);
    let from_bottom = (bottom - 5.5 - source_y).clamp(0.0, travel);
    ((from_bottom / travel) * max_scroll as f32).round() as usize
}
