//! The buttons, headers and colours all 3.0 windows share.

use super::*;
use crate::screen_ui::guide_link;

/// Calm Morandi / Titanium tier badge styling for equipment tiers `0..=4`.
pub(crate) fn tier_style(tier: u8) -> (&'static str, Color32, Color32) {
    match tier {
        0 => (xlqy_core::tr!("凡器"), theme::LABEL_2, theme::PILL_NEUTRAL),
        1 => (xlqy_core::tr!("法器"), theme::IOS_GREEN, theme::IOS_GREEN_SOFT),
        2 => (xlqy_core::tr!("宝器"), theme::IOS_BLUE, theme::IOS_BLUE_SOFT),
        3 => (xlqy_core::tr!("仙器"), theme::IOS_PURPLE, theme::IOS_PURPLE_SOFT),
        _ => (xlqy_core::tr!("神器"), theme::IOS_ORANGE, theme::IOS_ORANGE_SOFT),
    }
}

/// Restrained titanium color matching currency magnitude (adapted for Dark Glass).
pub(crate) fn money_color(amount: u64) -> Color32 {
    if amount >= 100_000_000 {
        theme::IOS_ORANGE
    } else if amount >= 10_000 {
        theme::IOS_TEAL
    } else {
        theme::LABEL
    }
}

/// Compact formatted 「钱」 text helper (`亿 / 万 / 千`).
pub(crate) fn money_label_text(amount: u64) -> String {
    xlqy_core::tr!("{} 钱", format_money_zh(amount))
}

/// Paint a crisp rounded glass button pill directly on `ScreenFrame` and return
/// whether it was clicked.
pub(crate) fn glass_pill_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    id: &str,
    src: SourceRect,
    label: &str,
    primary: bool,
    enabled: bool,
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let hovered = enabled && resp.hovered();
    let (fill, edge, fg) = if !enabled {
        (theme::WELL_BG, theme::CARD_EDGE, theme::LABEL_3)
    } else if primary {
        (
            if hovered {
                Color32::from_rgb(242, 243, 247)
            } else {
                theme::CTA_BG
            },
            theme::GLASS_SPECULAR,
            theme::CTA_TEXT,
        )
    } else if hovered {
        (theme::HUD_GLASS_HOVER, theme::GLASS_SPECULAR, theme::LABEL)
    } else {
        (theme::PILL_NEUTRAL, theme::CARD_EDGE, theme::LABEL)
    };
    let rad = (rect.height() * 0.5).min(11.0 * s);
    fx::paint_glass_surface(ui.painter(), rect, rad, fill, edge, theme::CARD_SPECULAR, 0.9);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        glass::font(frame, 9.6),
        fg,
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace(label, id, 9.6, fg)],
        Some("typed_ui_event"),
    );
    enabled && resp.clicked()
}

/// Paint a circular `×` close button that mutates a local modal boolean.
pub(crate) fn modal_close_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    id: &str,
    window: SourceRect,
    open: &mut bool,
) {
    let s = frame.plane.scale;
    let src = (window.0 + window.2 - 34.0, window.1 + 14.0, 22.0, 22.0);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let fill = if resp.hovered() {
        theme::HUD_GLASS_HOVER
    } else {
        theme::PILL_NEUTRAL
    };
    ui.painter()
        .circle_filled(rect.center(), rect.width() * 0.5, fill);
    ui.painter().circle_stroke(
        rect.center(),
        rect.width() * 0.5,
        Stroke::new(0.9, theme::GLASS_EDGE),
    );
    theme::paint_close_x(
        ui.painter(),
        rect.center(),
        4.2 * s,
        if resp.hovered() {
            Color32::WHITE
        } else {
            theme::LABEL_2
        },
    );
    if resp.clicked() {
        *open = false;
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        src,
        Vec::new(),
        Some("local_modal_close"),
    );
}

pub(crate) fn paint_modal_header(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    window: SourceRect,
    title: &str,
    subtitle: &str,
    sub_color: Color32,
    accent: Color32,
    close_id: &str,
    open: &mut bool,
    guide: Option<xlqy_core::guide_links::GuideTopic>,
) {
    let (wx, wy, ww, _) = window;
    let icon_rect = frame.rect(wx + 14.0, wy + 12.0, 26.0, 26.0);
    fx::paint_squircle_icon(ui.painter(), icon_rect, theme::PILL_NEUTRAL, |p, c, r| {
        p.circle_stroke(c, r * 0.56, Stroke::new(1.5, accent));
        p.circle_filled(c, r * 0.22, accent);
    });
    let tx = wx + 48.0;
    let tw = ww - 92.0;
    glass::text(
        ui,
        frame,
        (tx, wy + 11.0, tw, 16.0),
        (title, 13.5, theme::LABEL),
        Align2::LEFT_CENTER,
    );
    glass::text(
        ui,
        frame,
        (tx, wy + 27.0, tw, 13.0),
        (subtitle, 9.5, sub_color),
        Align2::LEFT_CENTER,
    );
    if let Some(topic) = guide {
        let title_src = (tx, wy + 11.0, tw, 16.0);
        guide_link::after_title(ui, frame, parent, topic, title_src, (title, 13.5));
    }
    modal_close_button(ui, frame, parent, close_id, window, open);
    let sep_y = frame.rect(wx, wy + 46.0, ww, 1.0).top();
    let left = frame.rect(wx + 14.0, wy + 46.0, ww - 28.0, 1.0).left();
    let right = frame.rect(wx + 14.0, wy + 46.0, ww - 28.0, 1.0).right();
    ui.painter()
        .line_segment([Pos2::new(left, sep_y), Pos2::new(right, sep_y)], Stroke::new(1.0, theme::SEPARATOR));
}
