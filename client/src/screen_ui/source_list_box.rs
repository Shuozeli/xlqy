//! Shared egui adapter for the original `KmUiListBox` scrollbar.
//!
//! The Windows control always reserves a twelve-pixel strip containing an up
//! arrow, a draggable thumb, a track and a down arrow. Domain views retain
//! their typed line index; this module only paints and returns the requested
//! next line.

use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use super::frame::ScreenFrame;

const BUTTON: f32 = 12.0;
const UP_URI: &str = "assets/ui/tasks/scroll_up_f000.png";
const DOWN_URI: &str = "assets/ui/tasks/scroll_down_f000.png";
const THUMB_URI: &str = "assets/ui/tasks/scroll_thumb_f000.png";

#[derive(Clone, Copy)]
pub struct SourceListBox<'a> {
    pub id: &'a str,
    pub parent: &'a str,
    pub rect: (f32, f32, f32, f32),
    pub line_height: f32,
    pub line_index: usize,
    pub item_count: usize,
}

impl SourceListBox<'_> {
    pub fn visible_lines(self) -> usize {
        (self.rect.3 / self.line_height).floor().max(1.0) as usize
    }

    pub fn max_line(self) -> usize {
        self.item_count.saturating_sub(self.visible_lines())
    }
}

/// Paint the source scrollbar and return a new first-visible row when the
/// arrows, page track, thumb drag or mouse wheel requests one.
pub fn scrollbar(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    list: SourceListBox<'_>,
) -> Option<usize> {
    let (x, y, width, height) = list.rect;
    let scroll_x = x + width - BUTTON;
    let current = list.line_index.min(list.max_line());
    let mut next = current;

    let list_rect = frame.rect(x, y, width, height);
    let pointer_is_over_list = ui.input(|input| {
        input
            .pointer
            .hover_pos()
            .is_some_and(|pointer| list_rect.contains(pointer))
    });
    if pointer_is_over_list {
        // Browser wheel events arrive as raw deltas.  `smooth_scroll_delta`
        // carries inertial values into later logical ticks and
        // `Ui::rect_contains_pointer` additionally depends on the current
        // layer hit-test, which drops wheel input for source-coordinate Areas
        // positioned away from the origin.  The original list box consumes
        // the wheel whenever the pointer is inside its own rectangle.
        let wheel = ui.input(|input| {
            input
                .raw
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                    _ => None,
                })
                .sum::<f32>()
        });
        if wheel > 0.0 {
            next = next.saturating_sub(1);
        } else if wheel < 0.0 {
            next = next.saturating_add(1).min(list.max_line());
        }
    }

    if image_button(
        ui,
        frame,
        &format!("{}.scroll.up", list.id),
        list.parent,
        (scroll_x, y, BUTTON, BUTTON),
        UP_URI,
    ) {
        next = next.saturating_sub(1);
    }
    if image_button(
        ui,
        frame,
        &format!("{}.scroll.down", list.id),
        list.parent,
        (scroll_x, y + height - BUTTON, BUTTON, BUTTON),
        DOWN_URI,
    ) {
        next = next.saturating_add(1).min(list.max_line());
    }

    let track = (scroll_x, y + BUTTON, BUTTON, height - BUTTON * 2.0);
    let track_rect = frame.rect(track.0, track.1, track.2, track.3);
    ui.painter()
        .rect_filled(track_rect, 0.0, egui::Color32::from_rgb(8, 24, 25));
    let track_response = frame.interact(ui, &format!("{}.scroll.track", list.id), track_rect);
    frame.record(
        format!("{}.scroll.track", list.id),
        list.parent,
        UiNodeKind::Button,
        track,
        Vec::new(),
        Some("typed_ui_event"),
    );

    let travel = (track.3 - BUTTON).max(0.0);
    let thumb_offset = if list.max_line() == 0 {
        0.0
    } else {
        travel * current as f32 / list.max_line() as f32
    };
    let thumb = (scroll_x, track.1 + thumb_offset, BUTTON, BUTTON);
    let thumb_rect = frame.rect(thumb.0, thumb.1, thumb.2, thumb.3);
    frame.interactive_rects.push(thumb_rect);
    let thumb_response = ui.interact(
        thumb_rect,
        egui::Id::new(format!("{}.scroll.thumb", list.id)),
        egui::Sense::click_and_drag(),
    );
    paint_image(ui, frame, thumb_rect, THUMB_URI);
    frame.record(
        format!("{}.scroll.thumb", list.id),
        list.parent,
        UiNodeKind::Button,
        thumb,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.observe_image(
        &format!("{}.scroll.thumb", list.id),
        crate::static_asset_url(THUMB_URI),
        "loaded",
    );

    if thumb_response.dragged() && list.max_line() > 0 {
        if let Some(pointer) = thumb_response.interact_pointer_pos() {
            let logical_y = (pointer.y - frame.plane.origin.y) / frame.plane.scale;
            let offset = (logical_y - track.1 - BUTTON * 0.5).clamp(0.0, travel);
            next = ((offset / travel) * list.max_line() as f32).round() as usize;
        }
    } else if track_response.clicked() && !thumb_response.hovered() {
        if let Some(pointer) = track_response.interact_pointer_pos() {
            next = if pointer.y < thumb_rect.top() {
                current.saturating_sub(list.visible_lines())
            } else {
                current
                    .saturating_add(list.visible_lines())
                    .min(list.max_line())
            };
        }
    }

    (next != current).then_some(next)
}

fn image_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    source: (f32, f32, f32, f32),
    uri: &str,
) -> bool {
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    paint_image(ui, frame, rect, uri);
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.observe_image(id, crate::static_asset_url(uri), "loaded");
    response.clicked()
}

fn paint_image(ui: &egui::Ui, _frame: &ScreenFrame<'_>, rect: egui::Rect, uri: &str) {
    egui::Image::from_uri(crate::static_asset_url(uri))
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combined_source_list_exposes_eleven_rows_and_ten_scroll_steps() {
        let list = SourceListBox {
            id: "combined",
            parent: "window.LifeSkill",
            rect: (16.0, 214.0, 63.0, 141.0),
            line_height: 12.0,
            line_index: 0,
            item_count: 21,
        };
        assert_eq!(list.visible_lines(), 11);
        assert_eq!(list.max_line(), 10);
    }
}
