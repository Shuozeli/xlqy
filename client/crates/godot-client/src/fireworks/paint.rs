//! Painting one frame of the fireworks show and summarising it for the E2E
//! render report.

use godot::builtin::{Color, Rect2, Vector2};
use godot::classes::{Font, Node2D};
use godot::obj::Gd;
use serde_json::{json, Value};
use xlqy_core::fireworks::{scene, FireworksPlayer, Spark, HEIGHT, WIDTH};
use xlqy_core::stage_clear::StageCleared;

use crate::world_scene::WorldRenderState;

/// Banner centre height (source px): upper middle, clear of the player.
const BANNER_Y: f32 = 200.0;
/// Halo radius as a multiple of the core radius.
const HALO: f32 = 2.8;
const GOLD: [u8; 3] = [255, 214, 102];
const SHADOW: [u8; 3] = [48, 22, 4];
/// Ribbon colour and opacity (the desktop's premultiplied 12,8,5 @ 190).
const RIBBON: (f32, f32, f32, f32) = (12.0 / 190.0, 8.0 / 190.0, 5.0 / 190.0, 190.0 / 255.0);

/// Banner font size, height and narrowest width (source px).
struct BannerStyle {
    font: f32,
    height: f32,
    min_width: f32,
}

const STAGE_BANNER: BannerStyle = BannerStyle {
    font: 22.0,
    height: 42.0,
    min_width: 300.0,
};
const FINALE_BANNER: BannerStyle = BannerStyle {
    font: 30.0,
    height: 56.0,
    min_width: 380.0,
};

/// The 800x600 source plane fitted into the screen (letterboxed, as on desktop).
struct Plane {
    scale: f32,
    origin: Vector2,
}

impl Plane {
    fn fit(vp_w: f32, vp_h: f32) -> Self {
        let scale = (vp_w / WIDTH).min(vp_h / HEIGHT).max(0.01);
        let origin = Vector2::new((vp_w - WIDTH * scale) * 0.5, (vp_h - HEIGHT * scale) * 0.5);
        Self { scale, origin }
    }

    fn at(&self, (x, y): (f32, f32)) -> Vector2 {
        self.origin + Vector2::new(x * self.scale, y * self.scale)
    }
}

fn rgba(rgb: [u8; 3], alpha: f32) -> Color {
    let channel = |value: u8| f32::from(value) / 255.0;
    Color::from_rgba(
        channel(rgb[0]),
        channel(rgb[1]),
        channel(rgb[2]),
        alpha.clamp(0.0, 1.0),
    )
}

/// A spark's core: its colour pulled towards white (fully while white-hot).
fn core(rgb: [u8; 3], heat: f32, alpha: f32) -> Color {
    let white = 0.45 + 0.55 * heat.clamp(0.0, 1.0);
    let channel = |value: u8| {
        let value = f32::from(value);
        ((value + (255.0 - value) * white) / 255.0).clamp(0.0, 1.0)
    };
    Color::from_rgba(
        channel(rgb[0]),
        channel(rgb[1]),
        channel(rgb[2]),
        alpha.clamp(0.0, 1.0),
    )
}

/// One frame of the show playing at `now_sec`, if any: flashes, then every
/// spark (halo, streak, core), then the gold title ribbon.
pub fn draw(
    canvas: &mut Gd<Node2D>,
    font: Option<&Gd<Font>>,
    render_state: &mut WorldRenderState,
    (vp_w, vp_h): (f32, f32),
    now_sec: f64,
) {
    let Some(show) = render_state.fireworks.show(now_sec) else {
        return;
    };
    let cleared = show.cleared.clone();
    let frame = scene(&cleared, show.elapsed);
    let plane = Plane::fit(vp_w, vp_h);
    for flash in &frame.flashes {
        let radius = flash.radius * plane.scale;
        canvas.draw_circle(plane.at(flash.at), radius, rgba(flash.rgb, flash.alpha));
    }
    for spark in &frame.sparks {
        draw_spark(canvas, &plane, spark);
    }
    if frame.banner > 0.0 {
        if let Some(font) = font {
            draw_banner(canvas, font, render_state, &plane, &cleared, frame.banner);
        }
    }
}

fn draw_spark(canvas: &mut Gd<Node2D>, plane: &Plane, spark: &Spark) {
    let (head, tail) = (plane.at(spark.at), plane.at(spark.tail));
    let radius = spark.radius * plane.scale;
    if spark.glow > 0.0 {
        canvas.draw_circle(head, radius * HALO, rgba(spark.rgb, 0.3 * spark.glow));
    }
    if tail != head {
        canvas
            .draw_line_ex(tail, head, rgba(spark.rgb, 0.75 * spark.alpha))
            .width(radius * 1.2)
            .done();
    }
    canvas.draw_circle(head, radius, core(spark.rgb, spark.heat, spark.alpha));
}

fn draw_banner(
    canvas: &mut Gd<Node2D>,
    font: &Gd<Font>,
    render_state: &mut WorldRenderState,
    plane: &Plane,
    cleared: &StageCleared,
    alpha: f32,
) {
    let style = if cleared.finished {
        &FINALE_BANNER
    } else {
        &STAGE_BANNER
    };
    let s = plane.scale;
    let size = ((style.font * s).round() as i32).max(12);
    let (text_w, text_h, ascent) = render_state.measure_text(font, &cleared.title, size);
    let width = (text_w / s + 72.0).clamp(style.min_width, WIDTH - 20.0);
    let top_left = plane.at(((WIDTH - width) / 2.0, BANNER_Y - style.height / 2.0));
    let rect = Rect2::from_components(top_left.x, top_left.y, width * s, style.height * s);
    if cleared.finished {
        let glow = rect.grow(6.0 * s);
        canvas.draw_rect(glow, rgba([255, 196, 80], 0.14 * alpha));
    }
    let (r, g, b, a) = RIBBON;
    canvas.draw_rect(rect, Color::from_rgba(r, g, b, a * alpha));
    for y in [rect.position.y + 3.0 * s, rect.end().y - 3.0 * s] {
        let (left, right) = (rect.position.x + 10.0 * s, rect.end().x - 10.0 * s);
        canvas
            .draw_line_ex(
                Vector2::new(left, y),
                Vector2::new(right, y),
                rgba(GOLD, 0.75 * alpha),
            )
            .width(s)
            .done();
    }
    let center = rect.center();
    let base = Vector2::new(center.x - text_w * 0.5, center.y - text_h * 0.5 + ascent);
    for (offset, rgb) in [(1.5 * s, SHADOW), (0.0, GOLD)] {
        canvas
            .draw_string_ex(font, base + Vector2::new(offset, offset), &cleared.title)
            .font_size(size)
            .modulate(rgba(rgb, alpha))
            .done();
    }
}

/// `fireworks` for `/render`: whether a show plays at `now_sec`, its title,
/// how many sparks this moment has and the banner opacity.
pub fn report(player: &FireworksPlayer, now_sec: f64) -> Value {
    match player.show(now_sec) {
        Some(show) => {
            let frame = scene(show.cleared, show.elapsed);
            json!({
                "playing": true,
                "title": show.cleared.title,
                "finished": show.cleared.finished,
                "sparks": frame.sparks.len(),
                "banner": frame.banner,
            })
        }
        None => json!({ "playing": false }),
    }
}
