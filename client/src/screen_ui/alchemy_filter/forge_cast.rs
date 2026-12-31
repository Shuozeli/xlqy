//! Shared Workshop Forge Cast-Bar (`读条`) State Machine & Molten-Sparks Painter.
//!
//! Used by both `equip_tab` (equipment star enhancement) and `pet_mount_tab`
//! (equipped & bagged pet star enhancement) so the authentic 0.75s cast-bar,
//! 6-effect sparks/flash, and continuous auto-enhance (`自动冲星`) stay in sync.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::activity_hub::ActivityHubEvent;
use xlqy_core::v3_ui::V3ActionRequest;
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::V3HudState;

/// Move the bar on; when it is full the order goes out.
pub(super) fn tick_forge_cast(
    ctx: &egui::Context,
    world: Option<&WorldSnapshot>,
    state: &mut V3HudState,
    now: f64,
    events: &mut Vec<UiEvent>,
) {
    if state.forge.cast.is_some() {
        ctx.request_repaint();
    }
    if let Some(command) = state.forge.tick(world, now) {
        events.push(UiEvent::ActivityHub(ActivityHubEvent::OpenAmbassadorPage(command)));
        events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }
}

/// Paint the live animated Forge Cast Bar (`读条`) + molten sparks + completion flash.
pub(super) fn paint_forge_cast_bar(
    ui: &mut egui::Ui,
    frame: &ScreenFrame<'_>,
    state: &V3HudState,
    now: f64,
    src: SourceRect,
) {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    if let Some(cast) = state.forge.cast.as_ref() {
        let ratio = ((now - cast.started_at) / cast.duration.max(0.05)).clamp(0.0, 1.0) as f32;
        ui.painter().rect_filled(rect, CornerRadius::same((6.0 * s) as u8), theme::WELL_BG);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same((6.0 * s) as u8),
            Stroke::new(1.0, theme::IOS_ORANGE),
            StrokeKind::Inside,
        );
        let fill_w = (rect.width() * ratio).max(4.0 * s);
        let fill_rect = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
        ui.painter().rect_filled(
            fill_rect,
            CornerRadius::same((6.0 * s) as u8),
            Color32::from_rgba_premultiplied(238, 168, 44, 210),
        );
        let tip = Pos2::new(fill_rect.right(), rect.center().y);
        for i in 0..6 {
            let phase = now as f32 * 9.0 + i as f32 * 1.05;
            let dx = phase.cos() * (3.0 + (i % 3) as f32 * 2.5) * s;
            let dy = phase.sin() * 4.5 * s;
            let col = if i % 2 == 0 { theme::GOLD_BRIGHT } else { theme::IOS_ORANGE };
            ui.painter().circle_filled(Pos2::new(tip.x + dx, tip.y + dy), 1.8 * s, col);
        }
        ui.painter().circle_filled(tip, 3.6 * s, Color32::from_rgb(255, 246, 198));
        let pct = (ratio * 100.0).round() as u32;
        let lbl = if cast.sent_at.is_some() {
            xlqy_core::tr!("{} · 校验星级...", cast.label)
        } else {
            xlqy_core::tr!("{} · {}%", cast.label, pct)
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            &lbl,
            glass::font(frame, 9.0),
            Color32::WHITE,
        );
    } else if let Some((flash_at, ok)) = state.forge.flash {
        let age = (now - flash_at) as f32;
        if age < 0.75 {
            ui.ctx().request_repaint();
            let alpha = ((1.0 - age / 0.75) * 180.0) as u8;
            let col = if ok {
                Color32::from_rgba_unmultiplied(84, 224, 134, alpha)
            } else {
                Color32::from_rgba_unmultiplied(245, 136, 72, alpha)
            };
            ui.painter().rect_filled(rect, CornerRadius::same((6.0 * s) as u8), col);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                if ok {
                    xlqy_core::tr!("★ 淬炼成功！星级已提升 ★")
                } else {
                    xlqy_core::tr!("淬炼结束 · 已更新保底与状态")
                },
                glass::font(frame, 9.2),
                Color32::WHITE,
            );
        }
    }
}
