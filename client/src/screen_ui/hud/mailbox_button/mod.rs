//! HUD 邮箱 button (design `docs/mailbox.md` §4): a small glass tile under
//! the 活动 shortcut column. While rewards wait or mail is unread it shows the
//! "has mail" icon (letter and golden glow) inside a golden halo that pulses
//! once every [`BLINK_PERIOD`] seconds, plus a red count badge; otherwise the
//! closed-box icon. A click toggles the 邮箱 window.
//!
//! The two icons are remake art drawn for this button (not original assets),
//! embedded in the binary and painted through egui's `bytes://` loader.

#[cfg(test)]
mod tests;

use bevy_egui::egui::{self, Align2, Color32, Stroke, StrokeKind};
#[cfg(test)]
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_core::mailbox_window::MailboxHud;
use xlqy_core::{UiEvent, WindowId};
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use super::{activity_shortcuts, tooltip, HudFrame};
use crate::screen_ui::activity_hub::{fx, theme};

pub(super) const WIDTH: f32 = 32.0;
pub(super) const HEIGHT: f32 = 40.0;
/// Seconds of one blink (dim, bright, dim again).
pub(super) const BLINK_PERIOD: f64 = 1.2;
pub(super) const ID: &str = "hud.mailbox";
const ICON: f32 = 26.0;
/// The halo and rim of the "has mail" state.
const GLOW: Color32 = Color32::from_rgb(255, 206, 96);

const FULL_32: &[u8] = include_bytes!("../mailbox_icons/mailbox-full-32.png");
const FULL_64: &[u8] = include_bytes!("../mailbox_icons/mailbox-full-64.png");
const EMPTY_32: &[u8] = include_bytes!("../mailbox_icons/mailbox-empty-32.png");
const EMPTY_64: &[u8] = include_bytes!("../mailbox_icons/mailbox-empty-64.png");

/// Source rect: just under the 活动 column, flush with its left edge, and
/// narrow enough to stay clear of the 日常追踪 widget (x 630) and the team
/// list (x 664) on every minimap layout, including a hidden minimap.
#[cfg(test)]
pub(super) fn button_rect(anchor_left: f32) -> (f32, f32, f32, f32) {
    button_rect_below(anchor_left, ActivityShortcut::ALL.len())
}

pub(super) fn button_rect_below(anchor_left: f32, shortcut_rows: usize) -> (f32, f32, f32, f32) {
    let (x, ..) = activity_shortcuts::button_rect(0, anchor_left);
    let below = activity_shortcuts::button_rect(shortcut_rows, anchor_left).1;
    (x, below + activity_shortcuts::GAP, WIDTH, HEIGHT)
}

/// Glow strength `0..=1` at `now` (seconds of the HUD clock): a smooth pulse
/// while the mailbox wants attention, `0` otherwise.
pub(super) fn blink_level(attention: bool, now: f64) -> f32 {
    if !attention {
        return 0.0;
    }
    let phase = (now / BLINK_PERIOD).rem_euclid(1.0);
    (0.5 - 0.5 * (phase * std::f64::consts::TAU).cos()) as f32
}

/// The icon's trace id, `bytes://` uri and PNG bytes for `attention`, at
/// `pixels` physical pixels wide (the 64-pixel art above 32).
pub(super) fn icon(attention: bool, pixels: f32) -> (&'static str, &'static str, &'static [u8]) {
    match (attention, pixels > 32.0) {
        (true, false) => ("mailbox-full", "bytes://xlqy/hud/mailbox-full-32.png", FULL_32),
        (true, true) => ("mailbox-full", "bytes://xlqy/hud/mailbox-full-64.png", FULL_64),
        (false, false) => ("mailbox-empty", "bytes://xlqy/hud/mailbox-empty-32.png", EMPTY_32),
        (false, true) => ("mailbox-empty", "bytes://xlqy/hud/mailbox-empty-64.png", EMPTY_64),
    }
}

#[cfg(test)]
pub(crate) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    anchor_left: f32,
    hud: &MailboxHud,
    now: f64,
) {
    draw_below(ui, frame, anchor_left, ActivityShortcut::ALL.len(), hud, now);
}

pub(crate) fn draw_below(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    anchor_left: f32,
    shortcut_rows: usize,
    hud: &MailboxHud,
    now: f64,
) {
    let source = button_rect_below(anchor_left, shortcut_rows);
    let s = frame.plane.scale;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, ID, rect);
    let active = hud.open || response.is_pointer_button_down_on();
    let (fill, edge) = if active {
        (theme::HUD_GLASS_ACTIVE, theme::GLASS_SPECULAR)
    } else if response.hovered() {
        (theme::HUD_GLASS_HOVER, theme::GLASS_EDGE)
    } else {
        (theme::HUD_GLASS, theme::GLASS_EDGE)
    };
    let radius = 8.0 * s;
    let painter = ui.painter();
    fx::paint_drop_shadow(painter, rect, radius, 2.0 * s);
    fx::paint_glass_surface(painter, rect, radius, fill, edge, theme::CARD_SPECULAR, 0.9);

    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 15.0 * s),
        egui::vec2(ICON * s, ICON * s),
    );
    let glow = blink_level(hud.attention, now);
    if glow > 0.0 {
        painter.circle_filled(icon_rect.center(), ICON * 0.5 * s * (1.0 + 0.2 * glow), GLOW.gamma_multiply(0.5 * glow));
        painter.rect_stroke(rect, radius, Stroke::new(1.2 * s, GLOW.gamma_multiply(glow)), StrokeKind::Inside);
    }
    let (asset_id, uri, bytes) = icon(hud.attention, icon_rect.width() * ui.ctx().pixels_per_point());
    egui::Image::from_bytes(uri, bytes)
        .texture_options(crate::screen_ui::root::sampling::hd_linear_options())
        .fit_to_exact_size(icon_rect.size())
        .paint_at(ui, icon_rect);

    let label = xlqy_core::tr!("邮箱");
    let ink = if active || response.hovered() { Color32::WHITE } else { theme::LABEL };
    ui.painter().text(
        egui::pos2(rect.center().x, rect.bottom() - 6.5 * s),
        Align2::CENTER_CENTER,
        label,
        crate::screen_ui::fonts::modern((9.2 * s).max(8.5)),
        ink,
    );
    if hud.badge > 0 {
        let center = egui::pos2(rect.right() - 4.0 * s, rect.top() + 4.0 * s);
        theme::paint_badge(ui.painter(), center, u8::try_from(hud.badge).unwrap_or(u8::MAX), s * 0.8);
    }
    if response.clicked() {
        frame.events.push(UiEvent::ToggleWindow(WindowId::Mailbox));
    }
    record(frame, source, asset_id, label, hud);
    let hint = if hud.attention { xlqy_core::tr!("邮箱：有奖励或新邮件") } else { label };
    tooltip::show(ui, frame, ID, "ui.screen-tree", hint, &response, false);
}

fn record(frame: &mut HudFrame<'_>, source: (f32, f32, f32, f32), asset_id: &str, label: &str, hud: &MailboxHud) {
    let paint = vec![
        UiPaintTrace::Image { asset_id: asset_id.into(), mode: UiImageMode::Exact },
        UiPaintTrace::Text {
            value: label.into(),
            role: "hud.mailbox.label".into(),
            font_size_centi: 920,
            color: "ui.text".into(),
        },
    ];
    frame.record(ID, "ui.screen-tree", UiNodeKind::Button, source, paint, Some("typed_ui_event"));
    if hud.badge > 0 {
        let badge = (source.0 + source.2 - 9.5, source.1 - 1.5, 11.0, 11.0);
        let paint = vec![UiPaintTrace::Text {
            value: hud.badge.to_string(),
            role: "hud.mailbox.badge".into(),
            font_size_centi: 780,
            color: "ui.badge".into(),
        }];
        frame.record(format!("{ID}.badge"), ID, UiNodeKind::Text, badge, paint, None);
    }
}
