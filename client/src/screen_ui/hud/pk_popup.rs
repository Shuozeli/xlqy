//! 3.0.8 HUD PK mode popup with 24h feud-lock indicator.

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::ui;

use super::HudFrame;

pub(super) fn draw_pk_menu(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    feud_lock_remaining_ms: u64,
    labels: &[&str; 3],
    event: impl Fn(u8) -> ui::UiEvent,
    display_label: impl Fn(&str) -> String,
) {
    let locked = feud_lock_remaining_ms > 0;
    let source = if locked {
        (645.0, 475.0, 96.0, 61.0)
    } else {
        (665.0, 491.0, 60.0, 45.0)
    };
    let panel = frame.rect(source.0, source.1, source.2, source.3);
    frame.claim_surface(ui, "hud.pk-menu", panel);
    ui.painter()
        .rect_filled(panel, 0.0, egui::Color32::from_black_alpha(150));
    frame.record("hud.pk-menu", "hud", UiNodeKind::Panel, source, Vec::new(), None);
    let mut y = source.1;
    if locked {
        let banner_rect = frame.rect(source.0, y, source.2, 16.0);
        let rem = xlqy_core::pk_mode::format_lock_remaining(feud_lock_remaining_ms);
        ui.painter().text(
            banner_rect.center(),
            egui::Align2::CENTER_CENTER,
            xlqy_core::tr!(fmt "锁:{rem}"),
            crate::screen_ui::fonts::source(frame.plane.scale),
            egui::Color32::from_rgb(255, 160, 120),
        );
        y += 16.0;
    }
    for (index, label) in labels.iter().enumerate() {
        let shown = display_label(label);
        let disabled = locked && index != usize::from(xlqy_core::pk_mode::FEUD);
        let row_source = (source.0, y + index as f32 * 15.0, source.2, 15.0);
        let row_id = format!("hud.pk-menu.row.{index}");
        let rect = frame.rect(row_source.0, row_source.1, row_source.2, row_source.3);
        let response = frame.interact(ui, &row_id, rect);
        ui.painter().line_segment(
            [rect.left_top(), rect.right_top()],
            egui::Stroke::new(1.0, egui::Color32::from_gray(80)),
        );
        let text_color = if disabled {
            egui::Color32::from_gray(120)
        } else if response.hovered() {
            egui::Color32::YELLOW
        } else {
            egui::Color32::from_rgb(250, 250, 250)
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            shown.as_str(),
            crate::screen_ui::fonts::source(frame.plane.scale),
            text_color,
        );
        if response.clicked() {
            frame.events.push(event(index as u8));
        }
        frame.record(
            row_id,
            "hud.pk-menu",
            UiNodeKind::Button,
            row_source,
            vec![UiPaintTrace::Text {
                value: shown,
                role: "source-menu-row".into(),
                font_size_centi: 1200,
                color: if disabled {
                    "source.menu.disabled"
                } else if response.hovered() {
                    "source.menu.hover"
                } else {
                    "source.menu.normal"
                }
                .into(),
            }],
            Some("typed_ui_event"),
        );
    }
}
