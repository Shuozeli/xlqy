//! One frame of the show: every live particle at a moment, in closed form.

use std::f32::consts::{PI, TAU};

use super::layout::{layout, Shell, PALETTE};
use super::rng::Rng;
use crate::stage_clear::StageCleared;

/// Linear drag on sparks (1/s) and gravity (px/s², +y is down).
const DRAG: f32 = 2.4;
const GRAVITY: f32 = 70.0;
/// Seconds of motion a streak shows behind a moving spark or rocket.
const STREAK: f32 = 0.06;
/// Rocket trail: dots behind the head, and the seconds between two.
const TRAIL: usize = 5;
const TRAIL_STEP: f32 = 0.035;
/// Rockets burn warm white.
const ROCKET: [u8; 3] = [255, 236, 190];
/// Seconds of the glow where a rocket bursts.
const FLASH: f32 = 0.3;
/// Seconds of a fresh spark's white-hot start.
const HEAT: f32 = 0.15;
/// Banner fade-in and fade-out seconds.
const BANNER_IN: f32 = 0.35;
const BANNER_OUT: f32 = 0.5;

/// One bright dot: a rocket head, a trail dot or a burst spark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spark {
    /// Where it is (source px).
    pub at: (f32, f32),
    /// Where it was a moment ago; a streak runs from here to `at` (the same
    /// point for a still dot).
    pub tail: (f32, f32),
    /// Core radius (px).
    pub radius: f32,
    pub rgb: [u8; 3],
    /// Core opacity, `0..=1` (fades out and twinkles).
    pub alpha: f32,
    /// How white-hot the core is, `0..=1` (just after the burst).
    pub heat: f32,
    /// Strength of the soft halo around it, `0..=1`.
    pub glow: f32,
}

/// The short glow where a rocket just burst.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flash {
    pub at: (f32, f32),
    pub radius: f32,
    pub rgb: [u8; 3],
    pub alpha: f32,
}

/// The show at one moment, back to front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub flashes: Vec<Flash>,
    /// Rocket trails and heads, then burst sparks.
    pub sparks: Vec<Spark>,
    /// Rockets that have burst so far.
    pub bursts: usize,
    /// Banner opacity, `0..=1` (0: hidden).
    pub banner: f32,
}

/// The show for `cleared` at `elapsed` seconds: empty before it starts and
/// from `duration_ms` on.
pub fn scene(cleared: &StageCleared, elapsed: f32) -> Scene {
    if !(0.0..seconds(cleared)).contains(&elapsed) {
        return Scene::default();
    }
    let mut scene = Scene { banner: banner_alpha(cleared, elapsed), ..Scene::default() };
    let shells = layout(cleared);
    for shell in shells.iter().filter(|shell| shell.launch <= elapsed) {
        let age = elapsed - shell.bursts_at();
        if age < 0.0 {
            rocket(shell, elapsed, &mut scene.sparks);
        } else {
            scene.bursts += 1;
            burst(shell, age, &mut scene);
        }
    }
    scene
}

/// Banner opacity at `elapsed`: fades in, holds, and fades out by the end.
pub fn banner_alpha(cleared: &StageCleared, elapsed: f32) -> f32 {
    let end = seconds(cleared);
    if !(0.0..end).contains(&elapsed) {
        return 0.0;
    }
    smoothstep(0.0, BANNER_IN, elapsed) * smoothstep(0.0, BANNER_OUT, end - elapsed)
}

fn seconds(cleared: &StageCleared) -> f32 {
    cleared.duration_ms() as f32 / 1_000.0
}

/// A climbing rocket: a fading trail of dots, then the streaking head.
pub(super) fn rocket(shell: &Shell, now: f32, out: &mut Vec<Spark>) {
    for dot in (1..=TRAIL).rev() {
        let fade = 1.0 - dot as f32 / (TRAIL + 1) as f32;
        let at = climb(shell, now - dot as f32 * TRAIL_STEP);
        let radius = 1.5 * (0.4 + 0.6 * fade);
        out.push(Spark { at, tail: at, radius, rgb: ROCKET, alpha: 0.8 * fade, heat: 0.0, glow: 0.4 * fade });
    }
    let (at, tail) = (climb(shell, now), climb(shell, now - STREAK));
    out.push(Spark { at, tail, radius: 1.9, rgb: ROCKET, alpha: 1.0, heat: 0.6, glow: 0.9 });
}

/// The rocket at `time`: it slows as it nears the burst point and sways a
/// little; before the launch it waits at the launch point.
fn climb(shell: &Shell, time: f32) -> (f32, f32) {
    let u = ((time - shell.launch) / shell.rise).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - u) * (1.0 - u);
    let sway = (u * PI * 3.0).sin() * 2.5 * (1.0 - u);
    (
        shell.from.0 + (shell.burst.0 - shell.from.0) * eased + sway,
        shell.from.1 + (shell.burst.1 - shell.from.1) * eased,
    )
}

/// A burst `age` seconds old: its flash, then every spark still alive.
pub(super) fn burst(shell: &Shell, age: f32, scene: &mut Scene) {
    if age < FLASH {
        let left = 1.0 - age / FLASH;
        scene.flashes.push(Flash {
            at: shell.burst,
            radius: shell.size * (10.0 + 14.0 * (1.0 - left)),
            rgb: PALETTE[usize::from(shell.colors[0])],
            alpha: 0.6 * left * left,
        });
    }
    let mut rng = Rng::new(shell.seed);
    let count = f32::from(shell.sparks);
    for index in 0..shell.sparks {
        // Every spark draws all of its numbers, so spark `index` is the same
        // spark at every moment of the show.
        let angle = TAU * (f32::from(index) + rng.range(-0.3, 0.3)) / count;
        let reach = if rng.below(10) < 7 { rng.range(0.82, 1.0) } else { rng.range(0.35, 0.75) };
        let life = shell.life * rng.range(0.75, 1.0);
        let phase = rng.range(0.0, TAU);
        let color = shell.colors[usize::from(rng.below(4) == 0)];
        if age >= life {
            continue;
        }
        let velocity = (angle.cos() * shell.speed * reach, angle.sin() * shell.speed * reach);
        let left = 1.0 - age / life;
        let late = smoothstep(0.35, 0.8, age / life);
        let twinkle = 1.0 - late * 0.65 * (0.5 + 0.5 * (age * 30.0 + phase).sin());
        scene.sparks.push(Spark {
            at: fly(shell.burst, velocity, age),
            tail: fly(shell.burst, velocity, (age - STREAK).max(0.0)),
            radius: shell.size * (0.55 + 0.45 * left),
            rgb: PALETTE[usize::from(color)],
            alpha: left * left.sqrt() * twinkle,
            heat: (1.0 - age / HEAT).max(0.0),
            glow: left * twinkle,
        });
    }
}

/// Where a spark launched from `from` at `velocity` (px/s) is after `time`
/// seconds of linear drag and gravity.
pub(super) fn fly(from: (f32, f32), velocity: (f32, f32), time: f32) -> (f32, f32) {
    let travel = (1.0 - (-DRAG * time).exp()) / DRAG;
    (
        from.0 + velocity.0 * travel,
        from.1 + velocity.1 * travel + GRAVITY / DRAG * (time - travel),
    )
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
