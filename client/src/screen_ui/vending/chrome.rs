//! 墨玉描金 (Obsidian-Jade & Burnished-Gold) chrome primitives shared by
//! `vending/mod.rs` and `vending/messages.rs`.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::{frame::ScreenFrame, glass};

pub(super) const PANEL_BG: Color32 = Color32::from_rgba_premultiplied(11, 17, 22, 246);
pub(super) const HEADER_BG: Color32 = Color32::from_rgba_premultiplied(20, 31, 39, 250);
pub(super) const WELL_BG: Color32 = Color32::from_rgb(16, 25, 31);
pub(super) const WELL_HOVER: Color32 = Color32::from_rgb(24, 38, 46);
pub(super) const GOLD_BRIGHT: Color32 = Color32::from_rgb(242, 206, 128);
pub(super) const GOLD_DIM: Color32 = Color32::from_rgb(198, 166, 102);
pub(super) const BRONZE_EDGE: Color32 = Color32::from_rgb(162, 129, 72);
pub(super) const BRONZE_SOFT: Color32 = Color32::from_rgba_premultiplied(110, 88, 50, 165);
pub(super) const IVORY_INK: Color32 = Color32::from_rgb(238, 229, 204);
pub(super) const MUTED_JADE: Color32 = Color32::from_rgb(154, 174, 170);
pub(super) const FAINT_JADE: Color32 = Color32::from_rgb(112, 134, 132);
pub(super) const EMERALD_ACCENT: Color32 = Color32::from_rgb(104, 214, 152);
pub(super) const CRIMSON_ACCENT: Color32 = Color32::from_rgb(232, 112, 104);
pub(super) const BTN_PRIMARY_BG: Color32 = Color32::from_rgb(184, 142, 68);
pub(super) const BTN_PRIMARY_HOVER: Color32 = Color32::from_rgb(214, 169, 86);
pub(super) const BTN_STOP_BG: Color32 = Color32::from_rgb(142, 54, 52);
pub(super) const BTN_STOP_HOVER: Color32 = Color32::from_rgb(174, 68, 64);
pub(super) const BTN_SECONDARY_BG: Color32 = Color32::from_rgb(24, 38, 44);
pub(super) const BTN_SECONDARY_HOVER: Color32 = Color32::from_rgb(34, 52, 60);
pub(super) const DARK_INK: Color32 = Color32::from_rgb(18, 14, 8);

#[derive(Clone, Copy)]
pub(super) enum ButtonVariant {
    PrimaryGold,
    DangerCrimson,
    SecondaryJade,
}

/// Compact Chinese price tag for inside a 34×34 stall grid cell (`1.5亿`, `50万`, `8千`, `999`).
pub(crate) fn compact_slot_price(amount: u64) -> String {
    if amount >= 100_000_000 {
        let yi = amount / 100_000_000;
        let rem_ten_mil = (amount % 100_000_000) / 10_000_000;
        if rem_ten_mil > 0 && yi < 100 {
            xlqy_core::tr!("{}.{}亿", yi, rem_ten_mil)
        } else {
            xlqy_core::tr!("{}亿", yi)
        }
    } else if amount >= 10_000 {
        let wan = amount / 10_000;
        let rem_k = (amount % 10_000) / 1_000;
        if rem_k > 0 && wan < 10 {
            xlqy_core::tr!("{}.{}万", wan, rem_k)
        } else {
            xlqy_core::tr!("{}万", wan)
        }
    } else if amount >= 1_000 {
        xlqy_core::tr!("{}千", amount / 1_000)
    } else {
        amount.to_string()
    }
}

pub(super) fn paint_obsidian_panel(
    ui: &egui::Ui,
    frame: &ScreenFrame<'_>,
    window_src: (f32, f32, f32, f32),
) {
    let s = frame.plane.scale;
    let rect = frame.rect(window_src.0, window_src.1, window_src.2, window_src.3);
    let r = CornerRadius::same((6.0 * s) as u8);
    ui.painter().rect_filled(
        rect.translate(egui::vec2(0.0, 3.0 * s)).expand(2.0 * s),
        r,
        Color32::from_black_alpha(115),
    );
    ui.painter().rect_filled(rect, r, PANEL_BG);
    let hdr = Rect::from_min_size(rect.min, egui::vec2(rect.width(), 38.0 * s));
    ui.painter().rect_filled(
        hdr,
        CornerRadius {
            nw: (6.0 * s) as u8,
            ne: (6.0 * s) as u8,
            sw: 0,
            se: 0,
        },
        HEADER_BG,
    );
    ui.painter().line_segment(
        [
            Pos2::new(rect.left() + 8.0 * s, hdr.bottom()),
            Pos2::new(rect.right() - 8.0 * s, hdr.bottom()),
        ],
        Stroke::new(1.0 * s, BRONZE_EDGE),
    );
    ui.painter()
        .rect_stroke(rect, r, Stroke::new(1.35 * s, BRONZE_EDGE), StrokeKind::Inside);
    ui.painter().rect_stroke(
        rect.shrink(3.0 * s),
        CornerRadius::same((4.0 * s) as u8),
        Stroke::new(0.7 * s, BRONZE_SOFT),
        StrokeKind::Inside,
    );
    let c = 10.0 * s;
    let inset = 4.5 * s;
    let stroke = Stroke::new(1.4 * s, GOLD_BRIGHT);
    for (p0, p1, p2) in [
        (
            Pos2::new(rect.left() + inset, rect.top() + inset + c),
            Pos2::new(rect.left() + inset, rect.top() + inset),
            Pos2::new(rect.left() + inset + c, rect.top() + inset),
        ),
        (
            Pos2::new(rect.right() - inset - c, rect.top() + inset),
            Pos2::new(rect.right() - inset, rect.top() + inset),
            Pos2::new(rect.right() - inset, rect.top() + inset + c),
        ),
        (
            Pos2::new(rect.left() + inset, rect.bottom() - inset - c),
            Pos2::new(rect.left() + inset, rect.bottom() - inset),
            Pos2::new(rect.left() + inset + c, rect.bottom() - inset),
        ),
        (
            Pos2::new(rect.right() - inset - c, rect.bottom() - inset),
            Pos2::new(rect.right() - inset, rect.bottom() - inset),
            Pos2::new(rect.right() - inset, rect.bottom() - inset - c),
        ),
    ] {
        ui.painter().line_segment([p0, p1], stroke);
        ui.painter().line_segment([p1, p2], stroke);
    }
}

pub(super) fn paint_close_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    src: (f32, f32, f32, f32),
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let hovered = resp.hovered();
    let cr = CornerRadius::same((10.0 * s) as u8);
    ui.painter().rect_filled(
        rect,
        cr,
        if hovered { BTN_SECONDARY_HOVER } else { WELL_BG },
    );
    ui.painter().rect_stroke(
        rect,
        cr,
        Stroke::new(1.0 * s, if hovered { GOLD_BRIGHT } else { BRONZE_EDGE }),
        StrokeKind::Inside,
    );
    let c = rect.center();
    let d = 3.8 * s;
    let x_stroke = Stroke::new(1.4 * s, if hovered { GOLD_BRIGHT } else { GOLD_DIM });
    ui.painter().line_segment(
        [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
        x_stroke,
    );
    ui.painter().line_segment(
        [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
        x_stroke,
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace("×", id, 10.0, GOLD_DIM)],
        Some("typed_ui_event"),
    );
    resp.clicked()
}

pub(super) fn paint_styled_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    src: (f32, f32, f32, f32),
    label: &str,
    variant: ButtonVariant,
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let hovered = resp.hovered();
    let (bg, border, fg) = match variant {
        ButtonVariant::PrimaryGold => (
            if hovered { BTN_PRIMARY_HOVER } else { BTN_PRIMARY_BG },
            GOLD_BRIGHT,
            DARK_INK,
        ),
        ButtonVariant::DangerCrimson => (
            if hovered { BTN_STOP_HOVER } else { BTN_STOP_BG },
            CRIMSON_ACCENT,
            IVORY_INK,
        ),
        ButtonVariant::SecondaryJade => (
            if hovered {
                BTN_SECONDARY_HOVER
            } else {
                BTN_SECONDARY_BG
            },
            if hovered { GOLD_BRIGHT } else { BRONZE_EDGE },
            if hovered { GOLD_BRIGHT } else { IVORY_INK },
        ),
    };
    let cr = CornerRadius::same((4.5 * s) as u8);
    ui.painter().rect_filled(rect, cr, bg);
    ui.painter()
        .rect_stroke(rect, cr, Stroke::new(1.0 * s, border), StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        glass::font(frame, 10.5),
        fg,
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace(label, id, 10.5, fg)],
        Some("typed_ui_event"),
    );
    resp.clicked()
}
