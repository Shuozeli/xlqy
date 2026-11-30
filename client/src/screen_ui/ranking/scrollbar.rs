//! KmUiListBox permits scrolling to item_count, including a fully empty tail.
//! This intentionally differs from modern list widgets' count-visible clamp.
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    count: usize,
    line: usize,
) -> Option<usize> {
    let (x, y, w, h) = source;
    let sx = x + w - 12.0;
    let travel = h - 36.0;
    let offset = if count == 0 {
        0.0
    } else {
        travel * line as f32 / count as f32
    };
    let mut next = line;
    let track = frame.rect(sx, y + 12.0, 12.0, h - 24.0);
    let response = frame.interact(ui, &format!("{id}.track"), track);
    frame.record(
        format!("{id}.track"),
        "window.TopTen",
        UiNodeKind::Button,
        (sx, y + 12.0, 12.0, h - 24.0),
        Vec::new(),
        Some("typed_ui_event"),
    );
    if response.clicked() {
        if let Some(point) = response.interact_pointer_pos() {
            next = if point.y < frame.rect(sx, y + 12.0 + offset, 12.0, 12.0).top() {
                line.saturating_sub(10)
            } else {
                line.saturating_add(10).min(count)
            };
        }
    }
    for (suffix, py, image, delta) in [
        ("up", y, "scroll_up", -1),
        ("down", y + h - 12.0, "scroll_down", 1),
        ("thumb", y + 12.0 + offset, "scroll_thumb", 0),
    ] {
        let rect = frame.rect(sx, py, 12.0, 12.0);
        let node = format!("{id}.{suffix}");
        let response = ui.interact(rect, egui::Id::new(&node), egui::Sense::click_and_drag());
        frame.interactive_rects.push(rect);
        let uri = crate::static_asset_url(&format!("assets/ui/tasks/{image}_f000.png"));
        super::paint::image(
            ui,
            frame,
            &format!("{node}.image"),
            image,
            Some(&uri),
            (sx, py, 12.0, 12.0),
        );
        frame.record(
            &node,
            "window.TopTen",
            UiNodeKind::Button,
            (sx, py, 12.0, 12.0),
            Vec::new(),
            Some("typed_ui_event"),
        );
        if response.clicked() && delta != 0 {
            next = if delta < 0 {
                line.saturating_sub(1)
            } else {
                line.saturating_add(1).min(count)
            };
        }
        if delta == 0 && response.dragged() {
            // Source uses the thumb's top, retaining the pointer's grab offset.
            next = ((offset + response.drag_delta().y / frame.plane.scale).clamp(0.0, travel)
                * count as f32
                / travel) as usize;
        }
    }
    if ui.input(|i| {
        i.pointer
            .hover_pos()
            .is_some_and(|p| frame.rect(x, y, w, h).contains(p))
    }) {
        let wheel: f32 = ui.input(|i| {
            i.raw
                .events
                .iter()
                .filter_map(|event| {
                    if let egui::Event::MouseWheel { delta, .. } = event {
                        Some(delta.y)
                    } else {
                        None
                    }
                })
                .sum()
        });
        if wheel > 0.0 {
            next = line.saturating_sub(1);
        }
        if wheel < 0.0 {
            next = line.saturating_add(1).min(count);
        }
    }
    (next != line).then_some(next)
}
