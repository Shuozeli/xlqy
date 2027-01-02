//! Damage and experience numbers.

use godot::{
    builtin::{Color, Rect2},
    classes::Texture2D,
};

use super::{overlays::draw_centered_outlined_text, Frame};
use crate::{
    map_view::ViewGeometry,
    world_overlays::{glyph_path, hurt_layout, hurt_motion, magnify, DIGIT_SIZE, EXP_LABEL_SIZE},
};

/// `KmHurtEffect`: damage and experience numbers.
pub(super) fn draw_hurt_digits(frame: &mut Frame) {
    let font = frame.font;
    let ViewGeometry { scale, .. } = frame.view;
    let to_screen = frame.to_screen();
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    let tex_cache = &mut *frame.tex_cache;
    let font_px_12 = (12.0 * scale).round().clamp(12.0, 24.0) as i32;
    if !render_state.hurt_state.floaters.is_empty() {
        let floaters = render_state.hurt_state.floaters.clone();
        for floater in &floaters {
            let (rise, alpha) = hurt_motion(floater.age);
            if alpha <= 0.0 {
                continue;
            }
            let modulate = if floater.critical {
                Color::from_rgba(1.0, 0.72, 0.12, alpha)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, alpha)
            };
            let (factor, pivot) = magnify(floater, rise);
            for mut glyph in hurt_layout(floater, rise) {
                glyph.top_left = pivot + (glyph.top_left - pivot) * factor;
                let path = glyph_path(&glyph);
                let size = factor
                    * if glyph.frame.is_some() {
                        DIGIT_SIZE
                    } else {
                        EXP_LABEL_SIZE
                    };
                if let Some((tex, _, _)) = tex_cache.get_or_request(&path) {
                    let tl = to_screen(glyph.top_left.x, glyph.top_left.y);
                    let dst = Rect2::from_components(tl.x, tl.y, size.x * scale, size.y * scale);
                    canvas
                        .draw_texture_rect_ex(&tex.upcast::<Texture2D>(), dst, false)
                        .modulate(modulate)
                        .done();
                } else if let Some(f) = font {
                    if let Some(d) = glyph.frame {
                        let sp = to_screen(
                            glyph.top_left.x + size.x * 0.5,
                            glyph.top_left.y + size.y * 0.5,
                        );
                        let fallback_col = if floater.critical {
                            Color::from_rgba(1.0, 0.72, 0.12, alpha)
                        } else {
                            match glyph.kind {
                                1 => Color::from_rgba(1.0, 0.25, 0.22, alpha),
                                3 => Color::from_rgba(0.35, 0.95, 0.45, alpha),
                                _ => Color::from_rgba(1.0, 0.86, 0.22, alpha),
                            }
                        };
                        draw_centered_outlined_text(
                            canvas,
                            f,
                            render_state,
                            sp,
                            &d.to_string(),
                            font_px_12,
                            fallback_col,
                        );
                    }
                }
            }
            if floater.critical {
                if let Some(f) = font {
                    let badge_px = (14.0 * scale).round().clamp(14.0, 28.0) as i32;
                    let sp = to_screen(pivot.x, pivot.y - 14.0);
                    draw_centered_outlined_text(
                        canvas,
                        f,
                        render_state,
                        sp,
                        xlqy_core::tr!("暴击"),
                        badge_px,
                        Color::from_rgba(1.0, 0.82, 0.12, alpha),
                    );
                }
            }
        }
    }
}
