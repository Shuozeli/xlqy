//! The item hint window.

use super::*;

/// `W = 11 * FONT_WIDTH` (KmItem.cpp:331, 341): the least width of the card.
const ITEM_HINT_WIDTH: f32 = 132.0;

/// Width and height of the card. Whoever places it needs the drawn size: a
/// card over the thing it describes takes the clicks meant for that thing.
pub(crate) fn item_tooltip_size(tooltip: &xlqy_core::ItemTooltip) -> (f32, f32) {
    let lines = xlqy_core::item_hint::hint_lines(tooltip);
    let width = lines
        .iter()
        .map(|line| source_text::width(&line.text) + 12.0)
        .fold(ITEM_HINT_WIDTH, f32::max)
        .min(310.0);
    (width, (lines.len() as f32 * 12.0 + 6.0).max(18.0))
}

pub(crate) fn item_tooltip(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    anchor: (f32, f32, f32, f32),
    tooltip: &xlqy_core::ItemTooltip,
    domain: &str,
    parent: &str,
) {
    let right = anchor.0 + anchor.2;
    let width = item_tooltip_size(tooltip).0;
    let x = if right + width > 794.0 {
        anchor.0 - width
    } else {
        right
    };
    item_tooltip_at(ui, frame, (x, anchor.1), tooltip, domain, parent);
}

pub(crate) fn item_tooltip_at(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (x, y): (f32, f32),
    tooltip: &xlqy_core::ItemTooltip,
    domain: &str,
    parent: &str,
) {
    let lines = xlqy_core::item_hint::hint_lines(tooltip)
        .into_iter()
        .map(|line| (line.text, hint_color(line.tone)))
        .collect::<Vec<_>>();

    let (width, height) = item_tooltip_size(tooltip);
    let clamped_x = x.clamp(6.0, (794.0 - width).max(6.0));
    let clamped_y = y.clamp(6.0, (592.0 - height).max(6.0));
    let source = (clamped_x, clamped_y, width, height);
    let rect = frame.rect(clamped_x, clamped_y, width, height);
    let s = frame.plane.scale;
    let tooltip_id = format!("{domain}.tooltip");
    frame.record(
        &tooltip_id,
        parent,
        UiNodeKind::Panel,
        source,
        Vec::new(),
        None,
    );
    frame.resolve_geometry(&tooltip_id, Some(source), None);
    let mut painted_sizes: Vec<(usize, egui::Vec2)> = Vec::with_capacity(lines.len());
    egui::Area::new(egui::Id::new(("xlqy.item_tooltip", domain)))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fade_in(false)
        // egui's large default size would cover the item for one frame.
        .default_size(rect.size())
        .fixed_pos(rect.min)
        .show(ui.ctx(), |tip_ui| {
            tip_ui.set_min_size(rect.size());
            fx::paint_drop_shadow(tip_ui.painter(), rect, 5.0 * s, 5.0 * s);
            tip_ui.painter().rect_filled(
                rect,
                4.0 * s,
                Color32::from_rgba_premultiplied(10, 18, 22, 246),
            );
            tip_ui.painter().rect_stroke(
                rect,
                4.0 * s,
                Stroke::new(1.0 * s, BRONZE_EDGE),
                StrokeKind::Inside,
            );
            for (index, (value, color)) in lines.iter().enumerate() {
                let line = (
                    clamped_x + 5.0,
                    clamped_y + 3.0 + index as f32 * 12.0,
                    width - 10.0,
                    12.0,
                );
                let size = source_text::paint(
                    tip_ui,
                    frame.plane,
                    frame.rect(line.0, line.1, line.2, line.3).min,
                    &[(value.as_str(), *color)],
                );
                painted_sizes.push((index, size));
            }
        });
    for (index, size) in painted_sizes {
        let (ref value, color) = lines[index];
        let line = (
            clamped_x + 5.0,
            clamped_y + 3.0 + index as f32 * 12.0,
            width - 10.0,
            12.0,
        );
        let id = format!("{tooltip_id}.line.{index}");
        frame.record(
            &id,
            &tooltip_id,
            UiNodeKind::Text,
            line,
            vec![UiPaintTrace::Text {
                value: value.clone(),
                role: tooltip_id.clone(),
                font_size_centi: 1200,
                color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
            }],
            None,
        );
        frame.observe_text(&id, value, 12.0, size);
    }
}

pub(super) fn hint_color(tone: xlqy_core::item_hint::HintTone) -> Color32 {
    use xlqy_core::item_hint::HintTone;
    const CLASS_COLORS: [Color32; 7] = [
        Color32::WHITE,
        Color32::from_rgb(50, 255, 50),
        Color32::from_rgb(0, 150, 255),
        Color32::from_rgb(200, 0, 200),
        Color32::from_rgb(255, 200, 0),
        Color32::from_rgb(250, 250, 0),
        Color32::from_rgb(255, 77, 0),
    ];
    match tone {
        HintTone::White => Color32::WHITE,
        HintTone::Red => Color32::from_rgb(255, 0, 0),
        HintTone::Yellow => Color32::from_rgb(255, 255, 0),
        HintTone::Cyan => Color32::from_rgb(0, 255, 255),
        HintTone::Blue => Color32::from_rgb(0, 150, 255),
        HintTone::Green => Color32::from_rgb(50, 255, 50),
        HintTone::Purple => Color32::from_rgb(200, 0, 200),
        HintTone::Class(index) => CLASS_COLORS[usize::from(index).min(6)],
        HintTone::Description => Color32::from_rgb(128, 255, 128),
    }
}
