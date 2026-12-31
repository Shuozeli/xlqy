//! The light around a title, as plain shapes: the ring under the feet, the
//! burst when a title is put on, and how the shader draws the lettering. The
//! desktop paints the shapes with egui, the phone with Godot.

use std::f32::consts::TAU;

use super::{classify_motif, TitleMotif};

type Point = [f32; 2];
/// Red, green, blue and an alpha that is not multiplied in.
pub type Rgba = [u8; 4];

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A filled outline that can be seen whole from its middle.
    Fill { points: Vec<Point>, color: Rgba, edge: Option<(f32, Rgba)> },
    Line { points: Vec<Point>, width: f32, color: Rgba },
}

/// The colours of the light; the plaque and the text have their own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectColors {
    /// The glow around everything.
    pub aura: [u8; 3],
    /// Wings, trails and the second ring.
    pub accent: [u8; 3],
    pub sheen: [u8; 3],
}

pub fn effect_colors(motif: TitleMotif, tier: u8) -> EffectColors {
    let (aura, accent, sheen) = match motif {
        TitleMotif::SwordSovereign => ([255, 196, 56], [255, 128, 42], [255, 250, 214]),
        TitleMotif::DragonFlame => ([255, 86, 34], [255, 204, 68], [255, 234, 168]),
        TitleMotif::CelestialBeast if tier >= 4 => ([248, 182, 82], [84, 232, 255], [198, 248, 255]),
        TitleMotif::CelestialBeast => ([152, 108, 255], [84, 232, 255], [198, 248, 255]),
        TitleMotif::ImmortalCloud => ([194, 112, 255], [255, 196, 118], [248, 218, 255]),
        TitleMotif::JadeLotus if tier >= 3 => ([255, 126, 186], [255, 212, 132], [255, 232, 244]),
        TitleMotif::JadeLotus => ([248, 198, 86], [120, 238, 198], [255, 246, 198]),
        TitleMotif::ImperialWealth => ([242, 194, 72], [94, 238, 178], [255, 246, 196]),
        TitleMotif::AzureCrystal => ([76, 178, 255], [164, 238, 255], [216, 246, 255]),
        TitleMotif::CloudJade if tier >= 1 => ([82, 214, 134], [168, 248, 196], [204, 255, 224]),
        TitleMotif::CloudJade => ([196, 208, 220], [224, 230, 238], [240, 244, 250]),
    };
    EffectColors { aura, accent, sheen }
}

pub fn rgba(rgb: [u8; 3], alpha: f32) -> Rgba {
    [rgb[0], rgb[1], rgb[2], (alpha.clamp(0.0, 1.0) * 255.0).round() as u8]
}

/// The same number from 0 to 1 for the same seed.
pub fn seed_f32(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

pub fn actor_seed(id: &str) -> u32 {
    id.bytes().fold(0x811C_9DC5u32, |acc, b| acc.wrapping_mul(0x0100_0193) ^ u32::from(b))
}

pub fn ellipse_points([x, y]: Point, rx: f32, ry: f32, steps: usize) -> Vec<Point> {
    let point = |i: usize| {
        let a = (i as f32 / steps as f32) * TAU;
        [x + a.cos() * rx, y + a.sin() * ry]
    };
    (0..steps).map(point).collect()
}

/// An ellipse turned by `tilt`, back to its first point.
pub fn orbit_points([x, y]: Point, rx: f32, ry: f32, tilt: f32, steps: usize) -> Vec<Point> {
    let (ct, st) = (tilt.cos(), tilt.sin());
    let point = |i: usize| {
        let a = (i as f32 / steps as f32) * TAU;
        let (lx, ly) = (a.cos() * rx, a.sin() * ry);
        [x + lx * ct - ly * st, y + lx * st + ly * ct]
    };
    (0..=steps).map(point).collect()
}

/// A star with four points.
pub fn star_points([x, y]: Point, r: f32) -> Vec<Point> {
    let inner = r * 0.28;
    vec![
        [x, y - r],
        [x + inner, y - inner],
        [x + r, y],
        [x + inner, y + inner],
        [x, y + r],
        [x - inner, y + inner],
        [x - r, y],
        [x - inner, y - inner],
    ]
}

pub fn diamond_points([x, y]: Point, rx: f32, ry: f32) -> Vec<Point> {
    vec![[x, y - ry], [x + rx, y], [x, y + ry], [x - rx, y]]
}

fn ellipse(center: Point, rx: f32, ry: f32, color: Rgba, steps: usize) -> Option<Shape> {
    let seen = color[3] > 0 && rx > 0.5 && ry > 0.5;
    seen.then(|| Shape::Fill { points: ellipse_points(center, rx, ry, steps), color, edge: None })
}

fn ring(center: Point, rx: f32, ry: f32, width: f32, color: Rgba, steps: usize) -> Shape {
    Shape::Line { points: orbit_points(center, rx, ry, 0.0, steps), width, color }
}

fn star(center: Point, r: f32, color: Rgba) -> Option<Shape> {
    let seen = r > 0.4 && color[3] > 0;
    seen.then(|| Shape::Fill { points: star_points(center, r), color, edge: None })
}

fn diamond(center: Point, rx: f32, ry: f32, color: Rgba, edge: Rgba) -> Shape {
    let edge = Some(((rx * 0.28).max(0.6), edge));
    Shape::Fill { points: diamond_points(center, rx, ry), color, edge }
}

/// 脚底光环: the ring under someone with a title of tier 3 or 4; nothing for
/// the tiers below.
pub fn ground_aura(foot: Point, scale: f32, tier: u8, motif: TitleMotif, t: f32, seed: u32) -> Vec<Shape> {
    if tier < 3 {
        return Vec::new();
    }
    let top = tier >= 4;
    let colors = effect_colors(motif, tier);
    let pulse = 0.85 + 0.15 * (t * 2.6).sin();
    let rx = (if top { 34.0 } else { 26.0 }) * scale;
    let ry = rx * 0.44; // the ground is seen from the side
    let [x, y] = foot;
    let on_ring = |a: f32| [x + a.cos() * rx, y + a.sin() * ry];

    let mut shapes = Vec::with_capacity(16);
    let floor = rgba(colors.aura, (if top { 0.14 } else { 0.10 }) * pulse);
    shapes.extend(ellipse(foot, rx * 1.18, ry * 1.18, floor, 28));
    let middle = rgba(colors.accent, (if top { 0.12 } else { 0.08 }) * pulse);
    shapes.extend(ellipse(foot, rx * 0.72, ry * 0.72, middle, 22));
    let width = (if top { 1.35 } else { 1.0 }) * scale;
    shapes.push(ring(foot, rx, ry, width, rgba(colors.aura, 0.48 * pulse), 32));

    if top {
        // A star turning one way, four diamonds going round the other way.
        let corner = |i: usize| {
            let a = t * 0.9 + (i as f32 / 8.0) * TAU;
            let r = 0.74 * if i % 2 == 0 { 1.0 } else { 0.68 };
            [x + a.cos() * rx * r, y + a.sin() * ry * r]
        };
        shapes.push(Shape::Line {
            points: (0..=8).map(corner).collect(),
            width: scale,
            color: rgba(colors.sheen, 0.46 * pulse),
        });
        shapes.extend((0..4).map(|i| {
            let at = on_ring(-t * 1.2 + (i as f32 / 4.0) * TAU);
            let (fill, edge) = (rgba(colors.sheen, 0.78), rgba(colors.aura, 0.9));
            diamond(at, 2.4 * scale, 1.4 * scale, fill, edge)
        }));
    }

    // Sparks rising from the ring.
    let spark = if motif == TitleMotif::DragonFlame { colors.accent } else { colors.sheen };
    shapes.extend((0..if top { 5u32 } else { 3 }).filter_map(|i| {
        let own = seed.wrapping_add(i.wrapping_mul(53));
        let phase = ((t * 0.68) + seed_f32(own)).fract();
        let a = seed_f32(own ^ 0x77) * TAU + t * 0.55;
        let at = [x + a.cos() * rx * 0.85, y + a.sin() * ry * 0.85 - phase * (28.0 * scale)];
        let alpha = (phase * 3.5).min(1.0) * (1.0 - phase).powf(1.3) * 0.65;
        star(at, (2.2 * (1.0 - phase * 0.4)) * scale, rgba(spark, alpha))
    }));
    shapes
}

/// The burst after a title was put on: a flash, two rings and 24 sparks.
#[derive(Clone, Debug)]
pub struct TitleBurst {
    pub started_at: f64,
    pub tier: u8,
    pub motif: TitleMotif,
}

impl TitleBurst {
    pub const DURATION: f64 = 1.45;

    /// Seconds since it began, while it can be seen.
    pub fn elapsed(&self, now: f64) -> Option<f32> {
        let elapsed = now - self.started_at;
        (0.0..Self::DURATION).contains(&elapsed).then_some(elapsed as f32)
    }

    pub fn shapes(&self, center: Point, scale: f32, elapsed: f32) -> Vec<Shape> {
        let p = (elapsed / Self::DURATION as f32).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - p).powi(3);
        let fade = (1.0 - p).powf(1.5);
        let EffectColors { aura, accent, sheen } = effect_colors(self.motif, self.tier);
        let [x, y] = center;
        let mut shapes = Vec::with_capacity(51);

        if p < 0.30 {
            let f = 1.0 - (p / 0.30);
            let (rx, ry) = ((28.0 + 38.0 * (1.0 - f)) * scale, (18.0 + 22.0 * (1.0 - f)) * scale);
            shapes.extend(ellipse(center, rx, ry, rgba(sheen, f * 0.55), 24));
        }

        let r = (14.0 + ease * 78.0) * scale;
        let width = (3.0 * (1.0 - p) + 0.8) * scale;
        shapes.push(ring(center, r, r * 0.56, width, rgba(aura, fade * 0.82), 32));
        if p > 0.08 {
            let late = ((p - 0.08) / 0.92).clamp(0.0, 1.0);
            let r = (10.0 + (1.0 - (1.0 - late).powi(3)) * 56.0) * scale;
            let width = (2.0 * (1.0 - late) + 0.6) * scale;
            let color = rgba(sheen, (1.0 - late).powf(1.4) * 0.72);
            shapes.push(ring(center, r, r * 0.56, width, color, 28));
        }

        for i in 0..24u32 {
            let a = (i as f32 / 24.0) * TAU + seed_f32(i * 17) * 0.22;
            let speed = (42.0 + seed_f32(i * 29) * 46.0) * scale;
            let far = ease * speed;
            let near = (far - 10.0 * (1.0 - p) * scale).max(0.0);
            let (dx, dy) = (a.cos(), a.sin() * 0.68);
            let head = [x + dx * far, y + dy * far - p * 12.0 * scale];
            let tail = [x + dx * near, y + dy * near - p * 8.0 * scale];
            shapes.push(Shape::Line {
                points: vec![tail, head],
                width: (1.8 * (1.0 - p * 0.6)) * scale,
                color: rgba([sheen, aura, accent][i as usize % 3], fade * 0.9),
            });
            let size = (2.6 * (1.0 - p * 0.5)) * scale;
            shapes.extend(star(head, size, rgba(sheen, fade * 0.92)));
        }
        shapes
    }
}

/// Watches which title is worn and starts the bursts.
#[derive(Default)]
pub struct TitleVfxRuntime {
    /// `None` until the first look, which says what was worn before.
    worn: Option<String>,
    pub world_burst: Option<TitleBurst>,
    pub stage_burst: Option<TitleBurst>,
}

impl TitleVfxRuntime {
    /// Look at the player's title each frame: another one starts both bursts.
    pub fn observe_local_title(&mut self, title: &str, tier: u8, now: f64) {
        let title = title.trim();
        if self.worn.as_deref() == Some(title) {
            return;
        }
        let first = self.worn.replace(title.to_owned()).is_none();
        if !first && !title.is_empty() {
            self.trigger_stage_burst(title, tier, now);
            self.world_burst = self.stage_burst.clone();
        }
    }

    /// Only the burst of the preview (when 佩戴 is pressed there).
    pub fn trigger_stage_burst(&mut self, title: &str, tier: u8, now: f64) {
        let motif = classify_motif(title, tier);
        self.stage_burst = Some(TitleBurst { started_at: now, tier, motif });
    }

    pub fn has_active_burst(&self, now: f64) -> bool {
        [&self.world_burst, &self.stage_burst]
            .into_iter()
            .flatten()
            .any(|burst| now - burst.started_at < TitleBurst::DURATION)
    }
}

/// How the shader draws the lettering of a title of one tier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lettering {
    /// The width of the picture in the 800×600 view; the letters take the middle.
    pub width: f32,
    /// How far it floats down from its place at the moment.
    pub bob: f32,
    pub fx_intensity: f32,
    pub glow_strength: f32,
    /// Whether light runs over the letters.
    pub sheen: bool,
}

/// The height of the picture for each unit of width.
pub const LETTERING_ASPECT: f32 = 0.34;

pub fn lettering(tier: u8, now: f32, index: usize) -> Lettering {
    let wave = |speed: f32, far: f32| (now * speed + index as f32).sin() * far;
    let (width, bob, fx_intensity, glow_strength) = match tier {
        0 => (142.0, 0.0, 0.25, 0.45),
        1 => (152.0, 0.0, 0.55, 0.65),
        2 => (164.0, wave(1.7, 0.65), 0.78, 0.85),
        3 => (176.0, wave(2.0, 1.1), 0.95, 1.0),
        _ => (190.0, wave(2.4, 1.6), 1.12, 1.15),
    };
    Lettering { width, bob, fx_intensity, glow_strength, sheen: tier >= 2 }
}
