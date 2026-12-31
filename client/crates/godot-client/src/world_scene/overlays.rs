//! Bars, names, signs and bubbles.

use glam::Vec2;
use godot::{
    builtin::{Color, Rect2, Vector2},
    classes::{Font, Node2D, Texture2D},
    obj::Gd,
};

use super::{state::WorldRenderState, Frame};
use crate::{
    map_view::ViewGeometry,
    title_view::{has_lettering, tier_color, TitlePlace},
    ui,
    world_overlays::{overlay_frame_top, rgb8, source_life_color},
};

const VENDING_SIGN_WIDTH: f32 = 119.0;
const VENDING_SIGN_HEIGHT: f32 = 19.0;
const BUBBLE_HEIGHT: f32 = 15.0;
const BUBBLE_PAD_X: f32 = 6.0;

/// Exact `KmDotFont::DrawFontOutLine`: sub-pixel centered horizontally &
/// vertically around `center_screen`, with 4-neighbor `(-1,0),(1,0),(0,-1),(0,1)`
/// crisp black pixel outlines.
pub(super) fn draw_centered_outlined_text(
    canvas: &mut Gd<Node2D>,
    font: &Gd<Font>,
    render_state: &mut WorldRenderState,
    center_screen: Vector2,
    text: &str,
    font_size: i32,
    color: Color,
) {
    if text.is_empty() {
        return;
    }
    // Phone: names and labels read ~25% larger than the desktop sizes.
    let sz = ((font_size * 5 / 4) & !1).max(14);
    let Some((line, half)) = render_state.text_lines.get(font, text, sz) else {
        return;
    };
    let at = center_screen - *half;
    let item = canvas.get_canvas_item();
    let outline = Color::from_rgba(0.0, 0.0, 0.0, color.a);
    for (ox, oy) in [(-1.0f32, 0.0f32), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        line.draw_ex(item, at + Vector2::new(ox, oy))
            .color(outline)
            .done();
    }
    line.draw_ex(item, at).color(color).done();
}

pub fn vending_sign_world_rect(
    world_position: Vec2,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
    has_badge: bool,
) -> (f32, f32, f32, f32) {
    let top = overlay_frame_top(world_position, descriptor, direction, action)
        - 40.0
        - if has_badge { 18.0 } else { 0.0 };
    let x1 = world_position.x - 60.0;
    (x1, top, x1 + VENDING_SIGN_WIDTH, top + VENDING_SIGN_HEIGHT)
}

pub(super) enum QueuedOverlay {
    HpBar {
        wx: f32,
        overlay_top: f32,
        hp: i64,
        hp_max: i64,
        show_numbers: bool,
    },
    CenteredLabel {
        wx: f32,
        wy: f32,
        text: String,
        color: Color,
        font_px: i32,
    },
    VendingSign {
        rect: (f32, f32, f32, f32),
        ad_text: String,
        highlighted: bool,
    },
    SpeechBubble {
        wx: f32,
        wy: f32,
        text: String,
    },
}

impl QueuedOverlay {
    /// A title whose letters are not in the picture, as plain text; an empty
    /// one is not drawn.
    pub(super) fn title(place: &TitlePlace, head: Vec2) -> Self {
        let text = if has_lettering(place.title) {
            String::new()
        } else {
            format!("【{}】", place.title)
        };
        Self::CenteredLabel {
            wx: head.x,
            wy: head.y,
            text,
            color: tier_color(place.tier),
            font_px: 14,
        }
    }
}

/// The title someone wears; the ring is not drawn under a stall.
pub(super) fn title_place<'a>(
    actor: &'a str,
    title: &'a str,
    tier: u8,
    on_sale: bool,
) -> Option<TitlePlace<'a>> {
    let title = title.trim();
    (!title.is_empty()).then_some(TitlePlace {
        actor,
        title,
        tier,
        ring: !on_sale,
    })
}

pub(super) fn has_overhead_badge(guild_name: &str, title: &str) -> bool {
    !guild_name.is_empty() || !title.trim().is_empty()
}

/// Life bars, names, guilds, signs and bubbles, above the heads.
pub(super) fn draw_overlays(frame: &mut Frame) {
    let font = frame.font;
    let now_sec = frame.now_sec;
    let ViewGeometry { scale, .. } = frame.view;
    let to_screen = frame.to_screen();
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    let tex_cache = &mut *frame.tex_cache;
    let overlays = std::mem::take(&mut frame.overlays);
    let font_px_12 = (12.0 * scale).round().clamp(12.0, 24.0) as i32;
    render_state
        .titles
        .draw_burst(canvas.get_canvas_item(), now_sec);
    // All bars before the first text: the renderer joins neighbours that use
    // the same picture into one draw call, and bar, name, bar, name never do.
    for ov in &overlays {
        if let QueuedOverlay::HpBar {
            wx,
            overlay_top,
            hp,
            hp_max,
            ..
        } = *ov
        {
            draw_source_hp_bar(canvas, &to_screen, wx, overlay_top, hp, hp_max, scale);
        }
    }
    for ov in overlays {
        match ov {
            QueuedOverlay::HpBar {
                wx,
                overlay_top,
                hp,
                hp_max,
                show_numbers,
            } => {
                if show_numbers {
                    if let Some(f) = font {
                        let col = source_life_color(hp, hp_max);
                        let sp = to_screen(wx, overlay_top + 2.0);
                        draw_centered_outlined_text(
                            canvas,
                            f,
                            render_state,
                            sp,
                            &format!("{hp}/{hp_max}"),
                            font_px_12,
                            col,
                        );
                    }
                }
            }
            QueuedOverlay::CenteredLabel {
                wx,
                wy,
                text,
                color,
                font_px,
            } => {
                if let Some(f) = font {
                    let sp = to_screen(wx, wy);
                    draw_centered_outlined_text(canvas, f, render_state, sp, &text, font_px, color);
                }
            }
            QueuedOverlay::VendingSign {
                rect: (x1, y1, x2, y2),
                ad_text,
                highlighted,
            } => {
                let tl = to_screen(x1, y1);
                let dst = Rect2::from_components(tl.x, tl.y, (x2 - x1) * scale, (y2 - y1) * scale);
                if let Some((tex, _, _)) =
                    tex_cache.get_or_request("assets/ui/items/vending-sign_f000.png")
                {
                    canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), dst, false);
                } else {
                    canvas.draw_rect(dst, Color::from_rgba(0.10, 0.16, 0.12, 0.88));
                }
                if let Some(f) = font {
                    let center_sp = to_screen((x1 + x2) * 0.5, (y1 + y2) * 0.5);
                    let col = if highlighted {
                        rgb8(255, 255, 50)
                    } else {
                        rgb8(50, 255, 50)
                    };
                    draw_centered_outlined_text(
                        canvas,
                        f,
                        render_state,
                        center_sp,
                        &ad_text,
                        font_px_12,
                        col,
                    );
                }
            }
            QueuedOverlay::SpeechBubble { wx, wy, text } => {
                if let Some(f) = font {
                    let sz = (font_px_12 & !1).max(12);
                    let (tw, _, _) = render_state.measure_text(f, &text, sz);
                    let center_sp = to_screen(wx, wy);
                    let bw = tw + BUBBLE_PAD_X * 2.0 * scale;
                    let bh = BUBBLE_HEIGHT * scale;
                    canvas.draw_rect(
                        Rect2::from_components(
                            center_sp.x - bw * 0.5,
                            center_sp.y - bh * 0.5,
                            bw,
                            bh,
                        ),
                        Color::from_rgba(0.0, 0.0, 0.0, 0.58),
                    );
                    draw_centered_outlined_text(
                        canvas,
                        f,
                        render_state,
                        center_sp,
                        &text,
                        sz,
                        rgb8(255, 255, 132),
                    );
                }
            }
        }
    }
}

/// Exact `KmObj::DrawLife`: `48×4` pure-black frame at `(wx - 24, overlay_top - 8)`
/// with a `48 * frac × 2` inner fill in `source_life_color` (`RGB(0,255,0)` /
/// `(255,255,0)` / `(255,0,0)`).
fn draw_source_hp_bar(
    canvas: &mut Gd<Node2D>,
    to_screen: &impl Fn(f32, f32) -> Vector2,
    wx: f32,
    overlay_top: f32,
    hp: i64,
    hp_max: i64,
    scale: f32,
) {
    if hp_max <= 0 {
        return;
    }
    let frac = (hp.max(0) as f32 / hp_max as f32).clamp(0.0, 1.0);
    let w = 48.0 * scale;
    let bg_tl = to_screen(wx - 24.0, overlay_top - 8.0);
    canvas.draw_rect(
        Rect2::from_components(bg_tl.x, bg_tl.y, w, 4.0 * scale),
        Color::BLACK,
    );
    let fill_tl = to_screen(wx - 24.0, overlay_top - 7.0);
    canvas.draw_rect(
        Rect2::from_components(fill_tl.x, fill_tl.y, w * frac, 2.0 * scale),
        source_life_color(hp, hp_max),
    );
}
