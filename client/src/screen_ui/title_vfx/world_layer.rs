//! Live World-Space Overhead Title VFX layer (`egui::Order::Middle`,
//! click-through), foreshortened Tier 3/4 ground spirit-array rings, and
//! equip/switch fanfare burst shockwaves.

use std::f32::consts::TAU;

use bevy_egui::egui::{self, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::root::SourcePlane;

use super::crest::paint_title_crest;
use super::motif::{classify_motif, palette_for, rgba, seed_f32, TitleMotif, TitlePalette};
use super::ornaments::{paint_diamond, paint_ellipse_filled, paint_star_spark, paint_tilted_orbit};

/// Above the Bevy 2D world (`Background`), cleanly beneath HUD, windows,
/// dialogs, and tooltips (`Foreground`+).
pub const LAYER_ORDER: egui::Order = egui::Order::Middle;
pub const LAYER_ID: &str = "hud.world_titles";

/// World-projected anchor published each frame by `game_render::actors` for
/// every visible player bearing an active title.
#[derive(Clone, Debug, PartialEq)]
pub struct OverheadTitleAnchor {
    pub actor_id: String,
    pub title: String,
    pub tier: u8,
    /// Center of the overhead title crest in 800×600 source logical coords.
    pub head_logical: [f32; 2],
    /// Ground foot position in 800×600 source logical coords (for Tier 3/4 aura).
    pub foot_logical: [f32; 2],
    pub is_local: bool,
    pub on_sale: bool,
}

/// Active equip/switch fanfare burst (expanding shockwaves + 24 radial sparks).
#[derive(Clone, Debug)]
pub struct TitleBurst {
    pub started_at: f64,
    pub tier: u8,
    pub motif: TitleMotif,
}

impl TitleBurst {
    pub const DURATION: f64 = 1.45;
}

/// Per-session visual runtime state owned by `ScreenUiRuntime`.
#[derive(Default)]
pub struct TitleVfxRuntime {
    initialized_local: bool,
    last_local_title: String,
    pub world_burst: Option<TitleBurst>,
    pub stage_burst: Option<TitleBurst>,
}

impl TitleVfxRuntime {
    /// Observe the local player's equipped title each frame; trigger a dramatic
    /// fanfare burst whenever the player equips or switches titles after login.
    pub fn observe_local_title(&mut self, title: &str, tier: u8, now: f64) {
        let trimmed = title.trim();
        if !self.initialized_local {
            self.initialized_local = true;
            self.last_local_title = trimmed.to_string();
            return;
        }
        if trimmed != self.last_local_title {
            self.last_local_title = trimmed.to_string();
            if !trimmed.is_empty() {
                let motif = classify_motif(trimmed, tier);
                self.world_burst = Some(TitleBurst {
                    started_at: now,
                    tier,
                    motif,
                });
                self.stage_burst = Some(TitleBurst {
                    started_at: now,
                    tier,
                    motif,
                });
            }
        }
    }

    /// Manually fire the stage preview equip burst (when clicking `佩戴`).
    pub fn trigger_stage_burst(&mut self, title: &str, tier: u8, now: f64) {
        self.stage_burst = Some(TitleBurst {
            started_at: now,
            tier,
            motif: classify_motif(title, tier),
        });
    }

    pub fn has_active_burst(&self, now: f64) -> bool {
        self.world_burst
            .as_ref()
            .is_some_and(|b| now - b.started_at < TitleBurst::DURATION)
            || self
                .stage_burst
                .as_ref()
                .is_some_and(|b| now - b.started_at < TitleBurst::DURATION)
    }
}

/// Paint all live world overhead titles, Tier 3/4 ground spirit formations,
/// and any active local equip fanfare burst onto the click-through Middle layer.
#[allow(dead_code)]
pub fn draw_world_titles(
    ctx: &egui::Context,
    plane: SourcePlane,
    anchors: &[OverheadTitleAnchor],
    runtime: &mut TitleVfxRuntime,
    now: f64,
    trace: &mut UiRenderTree,
) {
    draw_world_titles_with_mode(ctx, plane, anchors, runtime, now, false, trace);
}

/// Mode-aware variant: when `gpu_shader_active` is `true`, baked titles are
/// rendered by the Bevy 0.19 WGSL `Material2d` world shader (`title_shader`),
/// while this layer still paints Tier 3/4 ground spirit formations, equip
/// fanfare bursts, hot-reloaded unknown-title fallback, and `UiRenderTree` traces.
pub fn draw_world_titles_with_mode(
    ctx: &egui::Context,
    plane: SourcePlane,
    anchors: &[OverheadTitleAnchor],
    runtime: &mut TitleVfxRuntime,
    now: f64,
    gpu_shader_active: bool,
    trace: &mut UiRenderTree,
) {
    if anchors.is_empty() && !runtime.has_active_burst(now) {
        return;
    }
    let base = plane.base();
    let s = base.scale;
    let layer = egui::LayerId::new(LAYER_ORDER, egui::Id::new(LAYER_ID));
    let painter = ctx.layer_painter(layer).with_clip_rect(base.rect);

    // Keep animating smoothly at 60fps whenever any animated title or burst is visible.
    if anchors.iter().any(|a| a.tier >= 1) || runtime.has_active_burst(now) {
        ctx.request_repaint();
    }

    for anchor in anchors {
        let head = base
            .rect(anchor.head_logical[0], anchor.head_logical[1], 0.0, 0.0)
            .min;
        let foot = base
            .rect(anchor.foot_logical[0], anchor.foot_logical[1], 0.0, 0.0)
            .min;
        let motif = classify_motif(&anchor.title, anchor.tier);
        let pal = palette_for(motif, anchor.tier);
        let seed = hash_actor(&anchor.actor_id);

        // 1. Foreshortened Ground Spirit Formation Aura for Tier 3/4 titles
        if anchor.tier >= 3 && !anchor.on_sale {
            paint_ground_aura(&painter, foot, s, anchor.tier, motif, &pal, now as f32, seed);
        }

        // 2. Overhead Title Crest: handled by GPU WGSL Material2d when active & baked;
        //    otherwise drawn via our crisp calligraphy art-atlas / fallback painter.
        let handled_by_gpu =
            gpu_shader_active && super::art_atlas::title_atlas_cell_uv(&anchor.title).is_some();
        let plaque = if handled_by_gpu {
            let w = match anchor.tier {
                0 => 108.0,
                1 => 116.0,
                2 => 124.0,
                3 => 134.0,
                _ => 144.0,
            } * s;
            Rect::from_center_size(head, Vec2::new(w, w * 0.24))
        } else {
            paint_title_crest(
                &painter,
                head,
                s,
                &anchor.title,
                anchor.tier,
                Some(motif),
                now,
                seed,
            )
        };

        // 3. Equip/Switch Fanfare Burst right above local player's head
        if anchor.is_local {
            if let Some(burst) = runtime.world_burst.as_ref() {
                let elapsed = (now - burst.started_at) as f32;
                if elapsed >= 0.0 && (elapsed as f64) < TitleBurst::DURATION {
                    paint_burst(&painter, head, s * 1.15, burst, elapsed);
                }
            }
        }

        record_world_title_trace(trace, base, anchor, plaque);
    }

    // Expire completed world burst cleanly
    if runtime
        .world_burst
        .as_ref()
        .is_some_and(|b| now - b.started_at >= TitleBurst::DURATION)
    {
        runtime.world_burst = None;
    }
}

/// Paint a foreshortened isometric Xianxia spirit-array ground ring (`脚底光环法阵`)
/// beneath Tier 3 (仙) & Tier 4 (神) title holders.
#[allow(clippy::too_many_arguments)]
pub fn paint_ground_aura(
    painter: &Painter,
    foot: Pos2,
    scale: f32,
    tier: u8,
    motif: TitleMotif,
    pal: &TitlePalette,
    t: f32,
    seed: u32,
) {
    let pulse = 0.85 + 0.15 * (t * 2.6).sin();
    let rx = (if tier >= 4 { 34.0 } else { 26.0 }) * scale;
    let ry = rx * 0.44; // isometric 2:1 foreshortening

    // Soft translucent floor glow
    paint_ellipse_filled(
        painter,
        foot,
        rx * 1.18,
        ry * 1.18,
        rgba(pal.aura_rgb, (if tier >= 4 { 0.14 } else { 0.10 }) * pulse),
        28,
    );
    paint_ellipse_filled(
        painter,
        foot,
        rx * 0.72,
        ry * 0.72,
        rgba(pal.accent_rgb, (if tier >= 4 { 0.12 } else { 0.08 }) * pulse),
        22,
    );

    // Outer rotating rune ring
    paint_tilted_orbit(
        painter,
        foot,
        rx,
        ry,
        0.0,
        Stroke::new((if tier >= 4 { 1.35 } else { 1.0 }) * scale, rgba(pal.aura_rgb, 0.48 * pulse)),
        32,
    );

    if tier >= 4 {
        // Inner counter-rotating 8-point celestial array polygon + vertex rune diamonds
        let inner_rx = rx * 0.74;
        let inner_ry = ry * 0.74;
        let rot = t * 0.9;
        let star_pts: Vec<Pos2> = (0..=8)
            .map(|i| {
                let a = rot + (i as f32 / 8.0) * TAU;
                let r_mul = if i % 2 == 0 { 1.0 } else { 0.68 };
                Pos2::new(
                    foot.x + a.cos() * inner_rx * r_mul,
                    foot.y + a.sin() * inner_ry * r_mul,
                )
            })
            .collect();
        painter.add(Shape::line(
            star_pts,
            Stroke::new(1.0 * scale, rgba(pal.sheen_rgb, 0.46 * pulse)),
        ));
        for i in 0..4 {
            let a = -t * 1.2 + (i as f32 / 4.0) * TAU;
            let p = Pos2::new(foot.x + a.cos() * rx, foot.y + a.sin() * ry);
            paint_diamond(
                painter,
                p,
                2.4 * scale,
                1.4 * scale,
                rgba(pal.sheen_rgb, 0.78),
                rgba(pal.aura_rgb, 0.9),
            );
        }
    }

    // Gentle rising energy wisps lifting off the ground ring
    let wisps = if tier >= 4 { 5u32 } else { 3u32 };
    for i in 0..wisps {
        let s_id = seed.wrapping_add(i.wrapping_mul(53));
        let phase = ((t * 0.68) + seed_f32(s_id)).fract();
        let angle = seed_f32(s_id ^ 0x77) * TAU + t * 0.55;
        let x = foot.x + angle.cos() * rx * 0.85;
        let y = foot.y + angle.sin() * ry * 0.85 - phase * (28.0 * scale);
        let alpha = (phase * 3.5).min(1.0) * (1.0 - phase).powf(1.3) * 0.65;
        let col = if motif == TitleMotif::DragonFlame {
            rgba(pal.accent_rgb, alpha)
        } else {
            rgba(pal.sheen_rgb, alpha)
        };
        paint_star_spark(painter, Pos2::new(x, y), (2.2 * (1.0 - phase * 0.4)) * scale, col);
    }
}

/// Paint an explosive 1.45s Equip/Switch Fanfare Burst (double shockwaves,
/// luminous core flash, and 24 radial spark streaks).
pub fn paint_burst(painter: &Painter, center: Pos2, scale: f32, burst: &TitleBurst, elapsed: f32) {
    let dur = TitleBurst::DURATION as f32;
    let p = (elapsed / dur).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - p).powi(3);
    let pal = palette_for(burst.motif, burst.tier);

    // Core initial flash flare (0.0..0.32s)
    if p < 0.30 {
        let f = 1.0 - (p / 0.30);
        paint_ellipse_filled(
            painter,
            center,
            (28.0 + 38.0 * (1.0 - f)) * scale,
            (18.0 + 22.0 * (1.0 - f)) * scale,
            rgba(pal.sheen_rgb, f * 0.55),
            24,
        );
    }

    // Expanding outer & inner golden shockwave ellipses
    let fade = (1.0 - p).powf(1.5);
    let r1 = (14.0 + ease * 78.0) * scale;
    paint_tilted_orbit(
        painter,
        center,
        r1,
        r1 * 0.56,
        0.0,
        Stroke::new((3.0 * (1.0 - p) + 0.8) * scale, rgba(pal.aura_rgb, fade * 0.82)),
        32,
    );
    if p > 0.08 {
        let p2 = ((p - 0.08) / 0.92).clamp(0.0, 1.0);
        let r2 = (10.0 + (1.0 - (1.0 - p2).powi(3)) * 56.0) * scale;
        paint_tilted_orbit(
            painter,
            center,
            r2,
            r2 * 0.56,
            0.0,
            Stroke::new((2.0 * (1.0 - p2) + 0.6) * scale, rgba(pal.sheen_rgb, (1.0 - p2).powf(1.4) * 0.72)),
            28,
        );
    }

    // 24 radial spark streaks bursting outward
    for i in 0..24u32 {
        let a = (i as f32 / 24.0) * TAU + seed_f32(i * 17) * 0.22;
        let speed = (42.0 + seed_f32(i * 29) * 46.0) * scale;
        let dist = ease * speed;
        let tail_dist = (dist - 10.0 * (1.0 - p) * scale).max(0.0);
        let dir = Vec2::new(a.cos(), a.sin() * 0.68);
        let head = center + dir * dist + Vec2::new(0.0, -p * 12.0 * scale);
        let tail = center + dir * tail_dist + Vec2::new(0.0, -p * 8.0 * scale);
        let rgb = if i % 3 == 0 { pal.sheen_rgb } else if i % 3 == 1 { pal.aura_rgb } else { pal.accent_rgb };
        painter.line_segment([tail, head], Stroke::new((1.8 * (1.0 - p * 0.6)) * scale, rgba(rgb, fade * 0.9)));
        paint_star_spark(painter, head, (2.6 * (1.0 - p * 0.5)) * scale, rgba(pal.sheen_rgb, fade * 0.92));
    }
}

fn hash_actor(id: &str) -> u32 {
    id.bytes().fold(0x811C_9DC5u32, |acc, b| acc.wrapping_mul(0x0100_0193) ^ u32::from(b))
}

fn record_world_title_trace(
    trace: &mut UiRenderTree,
    base: SourcePlane,
    anchor: &OverheadTitleAnchor,
    plaque: Rect,
) {
    let x = (plaque.min.x - base.origin.x) / base.scale;
    let y = (plaque.min.y - base.origin.y) / base.scale;
    let w = plaque.width() / base.scale;
    let h = plaque.height() / base.scale;
    let (mut rects, mut events) = (Vec::new(), Vec::new());
    let mut frame = ScreenFrame::new(base, &mut rects, &mut events, trace);
    let paint = vec![UiPaintTrace::Text {
        value: anchor.title.clone(),
        role: format!("title.tier.{}", anchor.tier),
        font_size_centi: 1200,
        color: "#ffd458".to_string(),
    }];
    frame.record(
        &format!("actor.{}.title_vfx", anchor.actor_id),
        LAYER_ID,
        UiNodeKind::Text,
        (x, y, w, h),
        paint,
        None,
    );
}
