//! Zero-blur Apple iOS / iPadOS Dark Vibrancy surfaces and spring-eased native
//! controls: cheap fake-glass specular rims, soft ambient shadows, capsule
//! progress bars, and real gliding iOS Toggle Switches.

use bevy_egui::egui::{
    self,
    epaint::{Mesh, Vertex, WHITE_UV},
    Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, TextureId,
};

pub use super::fx_ornaments::{
    paint_dynamic_island_toast, paint_reward_glyph, paint_squircle_icon, paint_touch_ripple,
};
use super::theme::{
    self, CARD_BG, CARD_EDGE, CARD_HOVER, CARD_SPECULAR, IOS_GREEN, PILL_NEUTRAL, WELL_BG,
};

/// Smooth Apple-style spring ease-out (`0.0 -> 1.0`, crisp settle with micro-overshoot).
pub fn spring_ease(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let damp = (-7.5 * t).exp();
    (1.0 - damp * (t * 8.2).cos()).clamp(0.0, 1.04)
}

/// Linear 2-stop vertical gradient quad (used for ultra-cheap optical sheen).
pub fn paint_vgrad_rect(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    let mut mesh = Mesh::default();
    mesh.texture_id = TextureId::default();
    mesh.vertices = vec![
        Vertex { pos: rect.left_top(), uv: WHITE_UV, color: top },
        Vertex { pos: rect.right_top(), uv: WHITE_UV, color: top },
        Vertex { pos: rect.right_bottom(), uv: WHITE_UV, color: bottom },
        Vertex { pos: rect.left_bottom(), uv: WHITE_UV, color: bottom },
    ];
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    painter.add(Shape::mesh(mesh));
}

/// Soft wide Apple elevation shadow (pure layered rounded rects, zero blur cost).
pub fn paint_drop_shadow(painter: &egui::Painter, rect: Rect, radius: f32, spread: f32) {
    for (step, alpha) in [(3.0_f32, 12u8), (2.0, 24), (1.0, 42)] {
        let expand = spread * (step / 3.0);
        let shadow_r = rect.expand(expand).translate(egui::vec2(0.0, expand * 0.55));
        let cr = CornerRadius::same((radius + expand * 0.85).round().clamp(0.0, 255.0) as u8);
        painter.rect_filled(shadow_r, cr, theme::rgba(0, 0, 0, alpha));
    }
}

/// Core zero-blur Apple translucent glass surface:
/// 1) semi-translucent dark graphite fill (shows soft hint of canvas beneath)
/// 2) faint optical top sheen fading over upper 36%
/// 3) crisp 1px outer glass edge + 1px specular top catchlight
pub fn paint_glass_surface(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    fill: Color32,
    edge: Color32,
    top_specular: Color32,
    stroke_w: f32,
) {
    let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
    painter.rect_filled(rect, cr, fill);

    // Subtle jade-gold atmospheric depth sheen on larger sheets/cards
    if rect.height() >= 48.0 && rect.width() > radius * 2.0 + 12.0 {
        let sheen_h = (rect.height() * 0.34).min(56.0);
        let inset_x = (radius * 0.65).min(rect.width() * 0.28);
        let sheen_rect = Rect::from_min_size(
            Pos2::new(rect.left() + inset_x, rect.top() + 1.0),
            egui::vec2((rect.width() - inset_x * 2.0).max(1.0), sheen_h),
        );
        paint_vgrad_rect(
            painter,
            sheen_rect,
            theme::rgba(44, 92, 94, 42),
            Color32::TRANSPARENT,
        );
    }

    if stroke_w > 0.0 && edge.a() > 0 {
        painter.rect_stroke(rect, cr, Stroke::new(stroke_w, edge), StrokeKind::Inside);
    }

    // Crisp 1px burnished-gold top catchlight strictly on the flat top span
    if top_specular.a() > 0 && rect.width() > radius * 1.9 + 6.0 {
        let inset = (radius * 0.92).max(4.0);
        painter.line_segment(
            [
                Pos2::new(rect.left() + inset, rect.top() + 0.9),
                Pos2::new(rect.right() - inset, rect.top() + 0.9),
            ],
            Stroke::new(1.0, top_specular),
        );
    }
}

/// Delicate classical Xianxia gilded corner filigree ornaments on large modal sheets.
pub fn paint_xianxia_corners(painter: &egui::Painter, rect: Rect, scale: f32) {
    let pad = 6.0 * scale;
    let arm = 10.0 * scale;
    if rect.width() < arm * 4.0 || rect.height() < arm * 4.0 {
        return;
    }
    // Subtle inner gilded hairline frame
    let inner = rect.shrink(3.2 * scale);
    painter.rect_stroke(
        inner,
        CornerRadius::same((12.5 * scale).round().clamp(2.0, 255.0) as u8),
        Stroke::new(0.75, theme::rgba(245, 216, 144, 34)),
        StrokeKind::Inside,
    );
    let st = Stroke::new((1.25 * scale).max(1.0), theme::rgba(246, 213, 138, 165));
    let l = rect.left() + pad;
    let r = rect.right() - pad;
    let t = rect.top() + pad;
    let b = rect.bottom() - pad;
    // Top-left
    painter.line_segment([Pos2::new(l, t + arm), Pos2::new(l, t)], st);
    painter.line_segment([Pos2::new(l, t), Pos2::new(l + arm, t)], st);
    // Top-right
    painter.line_segment([Pos2::new(r - arm, t), Pos2::new(r, t)], st);
    painter.line_segment([Pos2::new(r, t), Pos2::new(r, t + arm)], st);
    // Bottom-left
    painter.line_segment([Pos2::new(l, b - arm), Pos2::new(l, b)], st);
    painter.line_segment([Pos2::new(l, b), Pos2::new(l + arm, b)], st);
    // Bottom-right
    painter.line_segment([Pos2::new(r - arm, b), Pos2::new(r, b)], st);
    painter.line_segment([Pos2::new(r, b), Pos2::new(r, b - arm)], st);
}

/// Burnished imperial-gold capsule button fill matching the Scheme A prototype CTA.
pub fn paint_gold_cta(painter: &egui::Painter, rect: Rect, radius: f32, hovered: bool) {
    let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
    let (top, bot) = if hovered {
        (Color32::from_rgb(255, 228, 146), Color32::from_rgb(224, 168, 66))
    } else {
        (theme::CTA_BG_TOP, theme::CTA_BG_BOT)
    };
    painter.rect_filled(rect, cr, bot);
    let inset_x = (radius * 0.45).min(rect.width() * 0.2);
    let grad_rect = Rect::from_min_max(
        Pos2::new(rect.left() + inset_x, rect.top() + 1.0),
        Pos2::new(rect.right() - inset_x, rect.bottom() - 1.0),
    );
    paint_vgrad_rect(painter, grad_rect, top, bot);
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.0, theme::rgba(255, 240, 186, 175)),
        StrokeKind::Inside,
    );
}

/// Elevated iOS Grouped Card (`#2C2C2E`, concentric rounding, whisper-clean rim).
pub fn paint_ios_card(painter: &egui::Painter, rect: Rect, radius: f32, hovered: bool) {
    paint_glass_surface(
        painter,
        rect,
        radius,
        if hovered { CARD_HOVER } else { CARD_BG },
        CARD_EDGE,
        CARD_SPECULAR,
        0.9,
    );
}

/// Clean gilded capsule progress bar (`r = height/2`, sunken well with subtle gold rim).
pub fn paint_ios_bar(painter: &egui::Painter, rect: Rect, ratio: f32, fill_color: Color32) {
    let r = (rect.height() * 0.5).clamp(1.5, 10.0);
    let cr = CornerRadius::same(r.round() as u8);
    painter.rect_filled(rect, cr, WELL_BG);
    painter.rect_stroke(rect, cr, Stroke::new(0.7, theme::rgba(212, 174, 96, 44)), StrokeKind::Inside);
    let ratio = ratio.clamp(0.0, 1.0);
    if ratio <= 0.005 {
        return;
    }
    let w = (rect.width() * ratio).max(rect.height().min(rect.width()));
    let fill_rect = Rect::from_min_size(rect.min, egui::vec2(w, rect.height()));
    painter.rect_filled(fill_rect, cr, fill_color);
}

/// Authentic iOS Toggle Switch (`on` blends gray -> `#30D158` green with gliding white knob).
pub fn paint_ios_toggle(painter: &egui::Painter, rect: Rect, on: bool, knob_t: f32) {
    let t = knob_t.clamp(0.0, 1.0);
    let r = (rect.height() * 0.5).round() as u8;
    let cr = CornerRadius::same(r);
    let track_col = if on && t > 0.5 {
        IOS_GREEN
    } else if !on && t < 0.5 {
        PILL_NEUTRAL
    } else {
        let mix = |a: u8, b: u8| ((a as f32) + ((b as f32) - (a as f32)) * t).round() as u8;
        Color32::from_rgb(mix(21, IOS_GREEN.r()), mix(41, IOS_GREEN.g()), mix(47, IOS_GREEN.b()))
    };
    painter.rect_filled(rect, cr, track_col);
    painter.rect_stroke(rect, cr, Stroke::new(0.8, theme::rgba(212, 174, 96, 56)), StrokeKind::Inside);

    let pad = 2.0;
    let knob_r = (rect.height() * 0.5 - pad).max(3.5);
    let x_min = rect.left() + pad + knob_r;
    let x_max = rect.right() - pad - knob_r;
    let cx = x_min + (x_max - x_min) * t;
    let cy = rect.center().y;
    // Soft thumb shadow + pure crisp Apple white knob
    painter.circle_filled(Pos2::new(cx, cy + 0.8), knob_r + 0.4, theme::rgba(0, 0, 0, 52));
    painter.circle_filled(Pos2::new(cx, cy), knob_r, Color32::WHITE);
}

/// Warm burnished-gold breathing rim on claimable reward milestones.
pub fn claimable_rim(now: f64) -> Color32 {
    let breathe = 0.5 + 0.5 * ((now as f32) * 2.4).sin();
    theme::rgba(248, 208, 104, (118.0 + breathe * 110.0) as u8)
}

/// Subtle breathing jade-emerald live status dot.
pub fn paint_live_dot(painter: &egui::Painter, center: Pos2, radius: f32, now: f64) {
    let breathe = 0.5 + 0.5 * ((now as f32) * 2.6).sin();
    let halo_a = (32.0 + breathe * 44.0) as u8;
    painter.circle_filled(center, radius * (1.55 + breathe * 0.45), theme::rgba(92, 208, 154, halo_a));
    painter.circle_filled(center, radius, IOS_GREEN);
}

#[derive(Clone)]
struct SegmentedAnim {
    from_idx: f32,
    to_idx: usize,
    started_at: f64,
}

#[derive(Clone)]
struct ToggleAnim {
    from_val: f32,
    to_on: bool,
    started_at: f64,
}

/// Smoothly spring-animated `0.0..=1.0` knob position for any named iOS Toggle.
pub fn animate_toggle(ctx: &egui::Context, key: &str, on: bool, now: f64) -> f32 {
    let id = egui::Id::new(("xlqy.ios.toggle", key));
    let mut anim = ctx
        .data(|d| d.get_temp::<ToggleAnim>(id))
        .unwrap_or(ToggleAnim {
            from_val: if on { 1.0 } else { 0.0 },
            to_on: on,
            started_at: now - 1.0,
        });
    let elapsed = ((now - anim.started_at) as f32).max(0.0);
    let target = if anim.to_on { 1.0 } else { 0.0 };
    let cur = (anim.from_val + (target - anim.from_val) * spring_ease(elapsed / 0.22)).clamp(0.0, 1.0);
    if anim.to_on != on {
        anim = ToggleAnim { from_val: cur, to_on: on, started_at: now };
    }
    ctx.data_mut(|d| d.insert_temp(id, anim));
    cur
}

/// Smoothly spring-animated floating index for the iOS Segmented Control thumb.
pub fn animate_segment(ctx: &egui::Context, target_idx: usize, now: f64) -> f32 {
    let id = egui::Id::new("xlqy.activity-hub.seg-anim");
    let mut anim = ctx
        .data(|d| d.get_temp::<SegmentedAnim>(id))
        .unwrap_or(SegmentedAnim {
            from_idx: target_idx as f32,
            to_idx: target_idx,
            started_at: now - 1.0,
        });
    let elapsed = ((now - anim.started_at) as f32).max(0.0);
    let cur = anim.from_idx + (anim.to_idx as f32 - anim.from_idx) * spring_ease(elapsed / 0.26);
    if anim.to_idx != target_idx {
        anim = SegmentedAnim { from_idx: cur, to_idx: target_idx, started_at: now };
    }
    ctx.data_mut(|d| d.insert_temp(id, anim));
    cur
}
