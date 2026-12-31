//! Top-Left Permanent 《魔域》-Style Gilded Combat Power Emblem (`v3.hud.cp_emblem`).
//!
//! Anchored cleanly below the 18px top status bar (`x = 8..182, y = 22..58`),
//! completely clear of HP bars, minimap, chat, and left-side shop/storage windows
//! (auto-hides gracefully while a left-docked window or full-screen World Map is open!).
//! Evolves its border & animated aura across 4 Combat Power tiers:
//!   Tier 0 (< 1万):   玄铁古铜 (Bronze)
//!   Tier 1 (1万~5万): 鎏金云纹 + 斜向扫光 (Gilded Gold)
//!   Tier 2 (5万~18万): 紫金雷纹 + 跳动电弧 (Thunder Violet)
//!   Tier 3 (>= 18万): 帝金烈焰 + 跃动火舌火星 (Imperial Flame)

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind};
use xlqy_core::v3_ui::{CombatPowerUiView, V3LiveState};
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::glass::SourceRect;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::title_vfx::motif::rgba;
use crate::screen_ui::title_vfx::ornaments::paint_ellipse_filled;
use crate::screen_ui::v3_panels::V3HudState;

use super::art::{cp_atlas_texture, paint_art_string, paint_zhan_seal};
use super::change::cp_tier_for;
use super::glyphs::{format_commas, ArtInk};

pub const EMBLEM_SRC: SourceRect = (8.0, 22.0, 174.0, 38.0);
pub const REVERT_BODY_SRC: SourceRect = (8.0, 64.0, 76.0, 22.0);

/// Compact contextual button shown directly beneath the top-left CP emblem
/// whenever the player has a transformed body (`cloth_appearance >> 8` in `1..=6`).
pub fn draw_revert_body_button(
    ctx: &egui::Context,
    plane: SourcePlane,
    interactive_rects: &mut Vec<Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    let s = plane.scale;
    let rect = plane.rect(
        REVERT_BODY_SRC.0,
        REVERT_BODY_SRC.1,
        REVERT_BODY_SRC.2,
        REVERT_BODY_SRC.3,
    );
    interactive_rects.push(rect);

    egui::Area::new(egui::Id::new("v3.hud.revert_body.area"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .fade_in(false)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(rect.size(), egui::Sense::click());
            let hovered = resp.hovered();
            if resp.clicked() {
                events.push(crate::ui::UiEvent::V3Action(
                    xlqy_core::v3_ui::V3ActionRequest::RevertBody,
                ));
            }
            let p = ui.painter();
            let rad = CornerRadius::same((6.0 * s) as u8);
            let bg = if hovered {
                Color32::from_rgba_unmultiplied(46, 28, 14, 236)
            } else {
                Color32::from_rgba_unmultiplied(24, 18, 12, 224)
            };
            let border = if hovered {
                theme::GOLD_BRIGHT
            } else {
                Color32::from_rgb(236, 192, 88)
            };
            let label = xlqy_core::tr!("解除变身");
            p.rect_filled(rect, rad, bg);
            p.rect_stroke(rect, rad, Stroke::new(1.2 * s, border), StrokeKind::Inside);
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                crate::screen_ui::fonts::modern(10.0 * s),
                if hovered { theme::GOLD_BRIGHT } else { Color32::from_rgb(255, 226, 142) },
            );

            let (mut dummy_rects, mut dummy_events) = (Vec::new(), Vec::new());
            let mut sf = ScreenFrame::new(plane, &mut dummy_rects, &mut dummy_events, trace);
            sf.record(
                "v3.hud.revert_body",
                "ui.screen-tree",
                UiNodeKind::Button,
                REVERT_BODY_SRC,
                vec![UiPaintTrace::Text {
                    value: label.into(),
                    role: "v3.revert_body.label".into(),
                    font_size_centi: 1000,
                    color: "#ffe28e".into(),
                }],
                Some("revert_body"),
            );
        });
}

/// Draw the permanent top-left 《魔域》 Combat Power Emblem.
#[allow(clippy::too_many_arguments)]
pub fn draw_emblem(
    ctx: &egui::Context,
    plane: SourcePlane,
    live: Option<&V3LiveState>,
    state: &mut V3HudState,
    now: f64,
    interactive_rects: &mut Vec<Rect>,
    trace: &mut UiRenderTree,
) {
    let cp_view: CombatPowerUiView = live
        .and_then(|s| s.combat_power.clone())
        .unwrap_or_default();
    let shown_cp = state.cp_surge.displayed_cp(cp_view.total_cp, now);
    let tier = cp_tier_for(cp_view.total_cp.max(shown_cp));
    let pulsing = state.cp_surge.emblem_pulsing(now);
    let t = now as f32;

    if tier >= 1 || pulsing {
        ctx.request_repaint();
    }

    let s = plane.scale;
    let rect = plane.rect(EMBLEM_SRC.0, EMBLEM_SRC.1, EMBLEM_SRC.2, EMBLEM_SRC.3);
    interactive_rects.push(rect);

    egui::Area::new(egui::Id::new("v3.hud.cp_emblem.area"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .fade_in(false)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(rect.size(), egui::Sense::click());
            let hovered = resp.hovered();
            if resp.clicked() {
                if state.map_guide_open {
                    state.map_guide_open = false;
                } else {
                    state.open_farm_tab(0);
                }
            }

            let p = &ui.painter().with_clip_rect(rect.expand(14.0 * s));
            let rad = CornerRadius::same((9.0 * s) as u8);

            // Outer tier aura halo behind the gilded plaque
            let (aura_rgb, border_col, bg_col) = match tier {
                3 => ([255, 98, 28], Color32::from_rgb(255, 134, 52), Color32::from_rgba_unmultiplied(36, 12, 8, 228)),
                2 => ([158, 122, 255], Color32::from_rgb(176, 146, 255), Color32::from_rgba_unmultiplied(18, 15, 32, 224)),
                1 => ([242, 192, 74], Color32::from_rgb(236, 192, 88), Color32::from_rgba_unmultiplied(15, 22, 28, 222)),
                _ => ([164, 142, 102], Color32::from_rgb(154, 132, 92), Color32::from_rgba_unmultiplied(14, 20, 25, 214)),
            };
            let pulse_boost = if pulsing {
                1.0 + 0.35 * (t * 14.0).sin().abs()
            } else {
                1.0
            };
            paint_ellipse_filled(
                p,
                rect.center(),
                rect.width() * 0.56,
                rect.height() * 0.72,
                rgba(aura_rgb, (if tier >= 2 { 0.19 } else { 0.12 }) * pulse_boost),
                20,
            );

            // Animated border VFX for Tier 3 (Imperial Flame tongues) & Tier 2 (Thunder arc)
            if tier >= 3 {
                for i in 0..10 {
                    let fx = rect.left() + (16.0 + i as f32 * 15.0) * s;
                    let fh = (3.5 + ((t * 7.5 + i as f32 * 1.15).sin().abs()) * 6.5) * s;
                    paint_ellipse_filled(
                        p,
                        Pos2::new(fx, rect.top() + 1.0 * s),
                        4.2 * s,
                        fh,
                        rgba([255, 132, 26], 0.44),
                        10,
                    );
                }
            } else if tier == 2 {
                let seed = (t * 12.0).floor();
                let pts: Vec<Pos2> = (0..=8)
                    .map(|i| {
                        let lx = rect.left() + (14.0 + i as f32 * 18.0) * s;
                        let ly = rect.top() + (seed + i as f32 * 2.7).sin() * 2.2 * s;
                        Pos2::new(lx, ly)
                    })
                    .collect();
                p.add(Shape::line(pts, Stroke::new(1.1 * s, rgba([168, 214, 255], 0.72))));
            }

            // Main dark-jade / obsidian gilded plaque
            p.rect_filled(rect, rad, bg_col);
            let stroke_w = if hovered || pulsing { 1.75 } else if tier >= 2 { 1.45 } else { 1.15 };
            p.rect_stroke(rect, rad, Stroke::new(stroke_w * s, border_col), StrokeKind::Inside);

            // Left sculpted gilded medallion with calligraphic 「战」 seal
            let seal_c = Pos2::new(rect.left() + 20.5 * s, rect.center().y);
            p.circle_filled(seal_c, 14.5 * s, Color32::from_rgb(88, 44, 10));
            p.circle_filled(seal_c, 12.5 * s, Color32::from_rgb(166, 100, 22));
            p.circle_stroke(seal_c, 14.2 * s, Stroke::new(1.3 * s, Color32::from_rgb(255, 226, 142)));

            let tex = cp_atlas_texture(ctx);
            if let Some(t_handle) = tex.as_ref() {
                paint_zhan_seal(p, t_handle, seal_c, 22.0 * s, 1.0);
            } else {
                p.text(
                    seal_c,
                    Align2::CENTER_CENTER,
                    xlqy_core::tr!("战"),
                    crate::screen_ui::fonts::modern(13.0 * s),
                    Color32::from_rgb(255, 240, 178),
                );
            }

            // Right top line: 「战斗力 · {realm}」
            let realm_txt = if cp_view.realm_label.is_empty() {
                xlqy_core::tr!("战斗力").to_string()
            } else {
                xlqy_core::tr!("战斗力 · {}", cp_view.realm_label)
            };
            p.text(
                Pos2::new(rect.left() + 41.0 * s, rect.top() + 8.5 * s),
                Align2::LEFT_CENTER,
                &realm_txt,
                crate::screen_ui::fonts::modern(8.2 * s),
                theme::GOLD_TITLE,
            );
            p.text(
                Pos2::new(rect.right() - 7.0 * s, rect.top() + 8.5 * s),
                Align2::RIGHT_CENTER,
                xlqy_core::tr!("找图 ▸"),
                crate::screen_ui::fonts::modern(7.8 * s),
                if hovered { theme::GOLD_BRIGHT } else { theme::IOS_TEAL },
            );

            // Right bottom line: 3D sculpted Molten-Gold art-text CP numerals!
            let num_txt = format_commas(shown_cp);
            if let Some(t_handle) = tex.as_ref() {
                let h_px = if num_txt.len() >= 9 { 15.0 } else { 18.0 } * s;
                paint_art_string(
                    p,
                    t_handle,
                    rect.left() + 40.0 * s,
                    rect.top() + 25.5 * s,
                    h_px,
                    &num_txt,
                    ArtInk::Gold,
                    false,
                    1.0,
                );
            } else {
                p.text(
                    Pos2::new(rect.left() + 41.0 * s, rect.top() + 25.5 * s),
                    Align2::LEFT_CENTER,
                    &num_txt,
                    crate::screen_ui::fonts::modern(12.5 * s),
                    Color32::from_rgb(255, 218, 96),
                );
            }

            // Record semantic trace node for E2E & snapshot tests
            let (mut dummy_rects, mut dummy_events) = (Vec::new(), Vec::new());
            let mut sf = ScreenFrame::new(plane, &mut dummy_rects, &mut dummy_events, trace);
            sf.record(
                "v3.hud.cp_emblem",
                "ui.screen-tree",
                UiNodeKind::Button,
                EMBLEM_SRC,
                vec![UiPaintTrace::Text {
                    value: num_txt,
                    role: "v3.cp_emblem.value".into(),
                    font_size_centi: 1250,
                    color: "#ffda60".into(),
                }],
                Some("toggle_map_guide"),
            );
        });
}
