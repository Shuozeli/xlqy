//! Draws titles with Godot: the lettering over the heads and in the preview of
//! 称号殿 (`shaders/title.gdshader`), the ring under the feet and the burst
//! when a title is put on. How they look is shared with the desktop.

use glam::Vec2;
use godot::builtin::{
    Color, PackedColorArray, PackedInt32Array, PackedVector2Array, Rid, Vector2,
};
use godot::classes::image::Format;
use godot::classes::{Image, ImageTexture, RenderingServer};
use godot::obj::{Gd, Singleton};
use serde_json::{json, Value};

use crate::overhead_titles::effects::{
    actor_seed, ellipse_points, ground_aura, lettering, Rgba, Shape, TitleVfxRuntime, LETTERING_ASPECT,
};
use crate::v3_pages::wheel::Spark;
use crate::overhead_titles::{
    classify_motif, shader_mode_for_title, title_atlas_cell_uv, TITLES_SDF_PNG,
};

/// A title over a head in the frame just drawn.
struct Worn {
    actor: String,
    title: String,
    tier: u8,
    /// The middle of the lettering, in canvas pixels.
    head: Vector2,
    scale: f32,
    ring: bool,
}

#[derive(Default)]
pub struct Titles {
    pub runtime: TitleVfxRuntime,
    worn: Vec<Worn>,
    picture: Option<Gd<ImageTexture>>,
    /// The shader has been used once, so that it is ready before the first title.
    warm: bool,
}

/// Where an actor's title is drawn.
pub struct TitlePlace<'a> {
    pub actor: &'a str,
    pub title: &'a str,
    pub tier: u8,
    pub ring: bool,
}

/// How far over the frame of an actor its title floats, in world pixels.
pub fn title_lift(has_guild: bool, on_sale: bool) -> f32 {
    let over_names = if has_guild { 49.0 } else { 38.0 };
    over_names + if on_sale { 34.0 } else { 0.0 }
}

/// Whether the letters of `title` are in the picture; others are plain text.
pub fn has_lettering(title: &str) -> bool {
    title_atlas_cell_uv(title).is_some()
}

/// The colour of a title that is plain text.
pub fn tier_color(tier: u8) -> Color {
    let (r, g, b) = match tier {
        0 => (242, 240, 234),
        1 => (94, 226, 138),
        2 => (92, 186, 255),
        3 => (204, 134, 255),
        _ => (255, 206, 86),
    };
    crate::world_overlays::rgb8(r, g, b)
}

impl Titles {
    /// Outside the world: the next hero's title is not a new one.
    pub fn leave_world(&mut self) {
        self.worn.clear();
        self.runtime = TitleVfxRuntime::default();
    }

    pub fn begin_frame(&mut self, title: &str, tier: u8, now: f64) {
        self.worn.clear();
        self.runtime.observe_local_title(title, tier, now);
    }

    /// The ring lies on the ground, below everyone.
    pub fn draw_ring(&self, item: Rid, place: &TitlePlace, foot: Vector2, scale: f32, now: f64) {
        if place.ring {
            let motif = classify_motif(place.title, place.tier);
            let seed = actor_seed(place.actor);
            let foot = [foot.x, foot.y];
            draw_shapes(item, &ground_aura(foot, scale, place.tier, motif, now as f32, seed));
        }
    }

    pub fn wear(&mut self, place: &TitlePlace, head: Vector2, scale: f32) {
        self.worn.push(Worn {
            actor: place.actor.to_owned(),
            title: place.title.trim().to_owned(),
            tier: place.tier,
            head,
            scale,
            ring: place.ring && place.tier >= 3,
        });
    }

    /// The burst over the hero who has just put a title on.
    pub fn draw_burst(&self, item: Rid, now: f64) {
        let own = self.worn.iter().find(|worn| worn.actor == LOCAL);
        if let (Some(own), Some(burst)) = (own, &self.runtime.world_burst) {
            if let Some(elapsed) = burst.elapsed(now) {
                let center = [own.head.x, own.head.y];
                draw_shapes(item, &burst.shapes(center, own.scale * 1.15, elapsed));
            }
        }
    }

    pub fn draw_letters(&mut self, item: Rid, now: f64) {
        let Some(picture) = self.picture() else { return };
        if !std::mem::replace(&mut self.warm, true) {
            // One pixel beside the letters: nothing to see.
            let corner = Vec2::splat(0.5);
            draw_quad(item, picture, corner, Vec2::ONE, 0, Color::from_rgba(0.0, 0.0, 0.0, 0.0));
        }
        for (index, worn) in self.worn.iter().enumerate() {
            draw_lettering(item, picture, (&worn.title, worn.tier), worn.head, worn.scale, now, index);
        }
    }

    /// The ring and the burst of the preview in 称号殿, `size` canvas pixels.
    pub fn draw_preview_light(&self, item: Rid, (title, tier): (&str, u8), size: Vector2, now: f64) {
        let stage = Stage::of(size);
        let motif = classify_motif(title, tier);
        let foot = [stage.head.x, size.y * 0.82];
        draw_shapes(item, &ground_aura(foot, stage.scale, tier, motif, now as f32, 0x51A6_E001));
        let burst = self.runtime.stage_burst.as_ref();
        if let Some((burst, elapsed)) = burst.and_then(|b| Some((b, b.elapsed(now)?))) {
            draw_shapes(item, &burst.shapes([stage.head.x, stage.head.y], stage.scale, elapsed));
        }
    }

    pub fn draw_preview_letters(&mut self, item: Rid, title: (&str, u8), size: Vector2, now: f64) {
        let stage = Stage::of(size);
        if let Some(picture) = self.picture() {
            draw_lettering(item, picture, title, stage.head, stage.scale, now, 0);
        }
    }

    /// For the tests: what is over the heads.
    pub fn report(&self, now: f64) -> Value {
        let burst = self.runtime.world_burst.as_ref();
        json!({
            "worn": self.worn.iter().map(|worn| json!({
                "actor": worn.actor,
                "title": worn.title,
                "tier": worn.tier,
                "lettering": has_lettering(&worn.title),
                "ring": worn.ring,
                "x": worn.head.x,
                "y": worn.head.y,
            })).collect::<Vec<_>>(),
            "burst": burst.is_some_and(|burst| burst.elapsed(now).is_some()),
            "picture": self.picture.is_some(),
        })
    }

    fn picture(&mut self) -> Option<Rid> {
        if self.picture.is_none() {
            let png = image::load_from_memory_with_format(TITLES_SDF_PNG, image::ImageFormat::Png);
            let letters = png.ok()?.to_rgba8();
            let (w, h) = (letters.width() as i32, letters.height() as i32);
            // How far a letter is away stands in the red part.
            let away: Vec<u8> = letters.pixels().map(|p| p.0[0]).collect();
            let image = Image::create_from_data(w, h, false, Format::L8, &away.as_slice().into())?;
            self.picture = ImageTexture::create_from_image(&image);
        }
        self.picture.as_ref().map(|picture| picture.get_rid())
    }
}

/// The hero in `Worn::actor`.
pub const LOCAL: &str = "player.local";

/// Where things stand in the preview.
struct Stage {
    head: Vector2,
    scale: f32,
}

impl Stage {
    fn of(size: Vector2) -> Self {
        Self { head: Vector2::new(size.x * 0.5, size.y * 0.42), scale: size.y / 88.0 }
    }
}

fn draw_lettering(
    item: Rid,
    picture: Rid,
    (title, tier): (&str, u8),
    head: Vector2,
    scale: f32,
    now: f64,
    index: usize,
) {
    let Some([u, v, du, dv]) = title_atlas_cell_uv(title) else { return };
    let cell = (u / du).round() as i32 + 2 * (v / dv).round() as i32;
    let look = lettering(tier, now as f32, index);
    let mode = shader_mode_for_title(title, classify_motif(title, tier), tier);
    let size = Vec2::new(look.width, look.width * LETTERING_ASPECT) * scale;
    let center = Vec2::new(head.x, head.y + look.bob * scale);
    // As `look` in the shader reads it.
    let how = Color::from_rgba(
        mode as f32 / 8.0,
        f32::from(tier) / 8.0,
        look.fx_intensity / 2.0,
        look.glow_strength / 2.0,
    );
    draw_quad(item, picture, center, size, cell, how);
}

/// The number of the cell stands in the whole part of the U coordinate.
fn draw_quad(item: Rid, picture: Rid, center: Vec2, size: Vec2, cell: i32, how: Color) {
    let left = (cell * 4 + 1) as f32;
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let points = corners.map(|(x, y)| {
        Vector2::new(center.x + (x - 0.5) * size.x, center.y + (y - 0.5) * size.y)
    });
    let uvs = corners.map(|(x, y)| Vector2::new(left + x, y));
    RenderingServer::singleton()
        .canvas_item_add_triangle_array_ex(
            item,
            &PackedInt32Array::from(&[0, 1, 2, 0, 2, 3]),
            &PackedVector2Array::from(&points),
            &PackedColorArray::from(&[how; 4]),
        )
        .uvs(&PackedVector2Array::from(&uvs))
        .texture(picture)
        .done();
}

/// All shapes as one list of triangles, which is one call for the renderer.
#[derive(Default)]
struct Triangles {
    points: Vec<Vector2>,
    colors: Vec<Color>,
    indices: Vec<i32>,
}

impl Triangles {
    fn add(&mut self, points: &[[f32; 2]], rgba: Rgba, indices: impl Iterator<Item = usize>) {
        let first = self.points.len();
        let color = color(rgba);
        self.points.extend(points.iter().map(|&[x, y]| Vector2::new(x, y)));
        self.colors.extend(points.iter().map(|_| color));
        self.indices.extend(indices.map(|i| (first + i) as i32));
    }

    fn fill(&mut self, outline: &[[f32; 2]], color: Rgba) {
        let n = outline.len();
        let sum = outline.iter().fold([0.0, 0.0], |[x, y], p| [x + p[0], y + p[1]]);
        let mut points = outline.to_vec();
        points.push([sum[0] / n as f32, sum[1] / n as f32]);
        self.add(&points, color, (0..n).flat_map(|i| [n, i, (i + 1) % n]));
    }

    fn line(&mut self, [from, to]: [[f32; 2]; 2], width: f32, color: Rgba) {
        let along = Vec2::from(to) - Vec2::from(from);
        let side = along.perp().normalize_or_zero() * width * 0.5;
        let corner = |at: [f32; 2], side: Vec2| (Vec2::from(at) + side).to_array();
        let points = [corner(from, side), corner(to, side), corner(to, -side), corner(from, -side)];
        self.add(&points, color, [0, 1, 2, 0, 2, 3].into_iter());
    }

    fn of(shapes: &[Shape]) -> Self {
        let mut all = Self::default();
        for shape in shapes {
            match shape {
                Shape::Fill { points, color, edge } => {
                    all.fill(points, *color);
                    if let Some((width, color)) = edge {
                        let next = points.iter().cycle().skip(1);
                        points.iter().zip(next).for_each(|(a, b)| all.line([*a, *b], *width, *color));
                    }
                }
                Shape::Line { points, width, color } => {
                    points.windows(2).for_each(|w| all.line([w[0], w[1]], *width, *color));
                }
            }
        }
        all
    }
}

pub(crate) fn color([r, g, b, a]: Rgba) -> Color {
    let part = |v: u8| f32::from(v) / 255.0;
    Color::from_rgba(part(r), part(g), part(b), part(a))
}

/// The sparks of 万兽仙坛 (`v3_pages/wheel.rs`).
pub(crate) fn draw_sparks(item: Rid, sparks: &[Spark]) {
    let shape = |spark: &Spark| {
        let steps = if spark.width.is_some() { 48 } else { 10 };
        let mut points = ellipse_points(spark.at, spark.radius, spark.radius, steps);
        let color = spark.color;
        match spark.width {
            Some(width) => {
                points.push(points[0]);
                Shape::Line { points, width, color }
            }
            None => Shape::Fill { points, color, edge: None },
        }
    };
    draw_shapes(item, &sparks.iter().map(shape).collect::<Vec<_>>());
}

pub(crate) fn draw_shapes(item: Rid, shapes: &[Shape]) {
    let all = Triangles::of(shapes);
    if !all.indices.is_empty() {
        RenderingServer::singleton().canvas_item_add_triangle_array(
            item,
            &PackedInt32Array::from(all.indices),
            &PackedVector2Array::from(all.points),
            &PackedColorArray::from(all.colors),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overhead_titles::TitleMotif;

    #[test]
    fn a_ring_becomes_triangles_near_the_feet() {
        // Arrange
        let shapes = ground_aura([100.0, 200.0], 1.0, 4, TitleMotif::SwordSovereign, 3.0, 7);

        // Act
        let all = Triangles::of(&shapes);

        // Assert
        assert_eq!(all.indices.len() % 3, 0);
        assert_eq!(all.points.len(), all.colors.len());
        assert!(all.indices.iter().all(|&i| (i as usize) < all.points.len()));
        for point in &all.points {
            assert!((point.x - 100.0).abs() < 45.0 && (point.y - 200.0).abs() < 50.0, "{point}");
        }
    }

    #[test]
    fn tiers_below_three_have_no_ring() {
        // Arrange
        let foot = [0.0, 0.0];

        // Act
        let shapes = ground_aura(foot, 1.0, 2, TitleMotif::AzureCrystal, 1.0, 1);

        // Assert
        assert_eq!(shapes, Vec::new());
    }

    #[test]
    fn a_title_floats_over_the_guild_name_and_the_stall() {
        // Act
        let lifts = [title_lift(false, false), title_lift(true, false), title_lift(true, true)];

        // Assert
        assert_eq!(lifts, [38.0, 49.0, 83.0]);
    }
}
