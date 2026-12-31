//! The celebration when the combat power grows, and the small number when it
//! falls. When and how far is shared with the desktop (`screen_ui/cp_hud`).

#[path = "../../../src/screen_ui/cp_hud/change.rs"]
mod change;
#[path = "../../../src/screen_ui/cp_hud/glyphs.rs"]
mod glyphs;

use std::f32::consts::TAU;

use godot::builtin::{Color, Rect2, Rid, Vector2};
use godot::classes::image::Format;
use godot::classes::{Font, Image, ImageTexture, RenderingServer};
use godot::global::HorizontalAlignment;
use godot::obj::{Gd, Singleton};
use serde_json::{json, Value};

use self::change::{ActiveCpDelta, CpSurgeRuntime, Moment, DROP_DURATION, SURGE_DURATION};
use self::glyphs::{format_commas, glyph_spec, measure_art_string, uv_px, ArtInk, CP_ART_PNG};
use crate::overhead_titles::effects::{ellipse_points, rgba, seed_f32, Shape};
use crate::title_view::draw_shapes;
use xlqy_core::v3_ui::V3LiveState;

#[derive(Default)]
pub struct Power {
    runtime: CpSurgeRuntime,
    picture: Option<Gd<ImageTexture>>,
}

/// Where it is drawn, in canvas pixels.
pub struct Place {
    pub size: Vector2,
    /// Beside the combat power of the HUD.
    pub beside: Vector2,
}

impl Power {
    /// Outside the world: the next hero's power is not a gain.
    pub fn leave_world(&mut self) {
        self.runtime = CpSurgeRuntime::default();
    }

    pub fn observe(&mut self, live: &V3LiveState, now: f64) {
        if let Some(power) = &live.combat_power {
            self.runtime.observe(power, &live.map_recommendations, now);
        }
    }

    /// The change on the screen now, with its age.
    fn shown(&self, now: f64) -> Option<(&ActiveCpDelta, f64)> {
        let change = self.runtime.active.as_ref()?;
        let age = now - change.started_at;
        let lasts = if change.delta > 0 { SURGE_DURATION } else { DROP_DURATION };
        (0.0..lasts).contains(&age).then_some((change, age))
    }

    pub fn is_shown(&self, now: f64) -> bool {
        self.shown(now).is_some()
    }

    pub fn report(&self, now: f64) -> Value {
        let shown = self.shown(now).map(|(change, age)| {
            json!({
                "delta": change.delta,
                "shown": change.moment(age).shown_cp,
                "milestone": change.milestone_text,
            })
        });
        json!(shown)
    }

    pub fn draw(&mut self, item: Rid, font: &Gd<Font>, place: &Place, now: f64) {
        let Some(picture) = self.picture() else { return };
        let Some((change, age)) = self.shown(now) else { return };
        let art = Art { item, picture };
        let amount = format_commas(change.delta.unsigned_abs());
        // The desktop's screen is 600 high; a phone is read from further away.
        let s = place.size.y / 480.0;
        if change.delta < 0 {
            let alpha = 1.0 - (age / DROP_DURATION) as f32;
            let at = place.beside - Vector2::new(0.0, age as f32 * 16.0 * s);
            art.words(at, 16.0 * s, &format!("▼ -{amount}"), ArtInk::Crimson, false, alpha);
            return;
        }
        let Moment { shown_cp, scale, alpha, lift } = change.moment(age);
        let c = Vector2::new(place.size.x * 0.5, (102.0 - lift) * s);
        draw_shapes(item, &celebration([c.x, c.y], s, age as f32, alpha));
        let big = s * scale;
        art.part(c - Vector2::new(100.0 * s, 0.0), Vector2::new(85.0, 34.0) * big, uv_px(0.0, 256.0, 320.0, 128.0), alpha);
        let number = c + Vector2::new(2.0 * s, 0.0);
        art.words(number, 30.0 * big, &format_commas(shown_cp), ArtInk::Gold, true, alpha);
        let gain = c + Vector2::new(116.0 * s, 0.0);
        art.words(gain, 22.0 * big, &format!("▲ +{amount}"), ArtInk::Emerald, true, alpha);
        if let Some(words) = &change.milestone_text {
            let from = c + Vector2::new(-300.0 * s, 36.0 * s);
            font.draw_string_ex(item, from, words)
                .alignment(HorizontalAlignment::CENTER)
                .width(600.0 * s)
                .font_size((11.0 * s) as i32)
                .modulate(Color::from_rgba(1.0, 0.91, 0.52, alpha))
                .done();
        }
    }

    fn picture(&mut self) -> Option<Rid> {
        if self.picture.is_none() {
            let png = image::load_from_memory_with_format(CP_ART_PNG, image::ImageFormat::Png);
            let art = png.ok()?.to_rgba8();
            let (w, h) = (art.width() as i32, art.height() as i32);
            let pixels = art.as_raw().as_slice().into();
            let image = Image::create_from_data(w, h, false, Format::RGBA8, &pixels)?;
            self.picture = ImageTexture::create_from_image(&image);
        }
        self.picture.as_ref().map(|picture| picture.get_rid())
    }
}

/// What lies behind the words, and the sparks (`cp_hud/surge.rs`).
fn celebration(c: [f32; 2], s: f32, age: f32, alpha: f32) -> Vec<Shape> {
    let mut shapes = Vec::new();
    if age < 0.55 {
        let u = age / 0.55;
        let reach = [(34.0 + u * 210.0) * s, (14.0 + u * 54.0) * s];
        let ring = |i: u8| {
            let turn = f32::from(i) / 36.0 * TAU;
            [c[0] + turn.cos() * reach[0], c[1] + turn.sin() * reach[1]]
        };
        shapes.push(Shape::Line {
            points: (0..=36).map(ring).collect(),
            width: ((1.0 - u) * 4.5 * s).max(0.8),
            color: rgba([255, 220, 102], (1.0 - u) * 0.85),
        });
    }
    let wide = (age / 0.16).min(1.0) * 430.0 * s;
    let high = 54.0 * s;
    let fill = |points, color| Shape::Fill { points, color, edge: None };
    shapes.push(fill(
        ellipse_points(c, wide * 0.54, high * 0.72, 28),
        rgba([255, 162, 34], 0.20 * alpha),
    ));
    shapes.push(fill(
        ellipse_points(c, wide * 0.46, high * 0.56, 26),
        rgba([56, 20, 6], 0.78 * alpha),
    ));
    let flare = (if age < 0.35 { 0.92 } else { 0.48 }) * alpha;
    for y in [c[1] - 23.0 * s, c[1] + 23.0 * s] {
        shapes.push(Shape::Line {
            points: vec![[c[0] - wide * 0.5, y], [c[0] + wide * 0.5, y]],
            width: 1.5 * s,
            color: rgba([255, 238, 160], flare),
        });
    }
    for i in 0..22u32 {
        let u = (age + seed_f32(i * 17 + 3) * 0.55) % 1.25 / 1.25;
        let sway = (age * 6.0 + i as f32).sin() * 8.0;
        let at = [
            c[0] + ((seed_f32(i * 31 + 7) - 0.5) * 320.0 + sway) * s,
            c[1] + (16.0 - u * 68.0) * s,
        ];
        let radius = (1.3 + (1.0 - u) * 1.8) * s;
        let color = if i % 4 == 0 { [92, 255, 158] } else { [255, 218, 96] };
        shapes.push(fill(ellipse_points(at, radius, radius, 10), rgba(color, (1.0 - u) * alpha * 0.85)));
    }
    shapes
}

/// Letters of the picture.
struct Art {
    item: Rid,
    picture: Rid,
}

impl Art {
    fn part(&self, center: Vector2, size: Vector2, [left, top, right, bottom]: [f32; 4], alpha: f32) {
        let picture = Vector2::new(640.0, 384.0);
        let from = Rect2::new(
            Vector2::new(left, top) * picture,
            Vector2::new(right - left, bottom - top) * picture,
        );
        RenderingServer::singleton()
            .canvas_item_add_texture_rect_region_ex(
                self.item,
                Rect2::new(center - size * 0.5, size),
                self.picture,
                from,
            )
            .modulate(Color::from_rgba(1.0, 1.0, 1.0, alpha))
            .done();
    }

    fn words(&self, at: Vector2, height: f32, text: &str, ink: ArtInk, centered: bool, alpha: f32) {
        let mut x = at.x;
        if centered {
            x -= measure_art_string(text, height, ink) * 0.5;
        }
        for letter in text.chars() {
            let Some((part, aspect, advance)) = glyph_spec(letter, ink) else {
                x += height * 0.24;
                continue;
            };
            let center = Vector2::new(x + height * advance * 0.5, at.y);
            self.part(center, Vector2::new(height * aspect, height), part, alpha);
            x += height * advance;
        }
    }
}

#[cfg(test)]
#[path = "power_view_tests.rs"]
mod tests;
