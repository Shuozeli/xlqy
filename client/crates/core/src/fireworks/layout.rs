//! The rockets of one show, laid out once from the seeded PRNG.

use super::rng::Rng;
use crate::stage_clear::StageCleared;

/// The source plane the show is laid out on (the HUD's 800×600).
pub const WIDTH: f32 = 800.0;
pub const HEIGHT: f32 = 600.0;

/// Festive spark colours: gold, red, orange, pink, cyan, green.
pub const PALETTE: [[u8; 3]; 6] = [
    [255, 204, 64],
    [255, 72, 64],
    [255, 146, 48],
    [255, 110, 190],
    [80, 226, 255],
    [110, 255, 130],
];

/// Rockets leave from behind the bottom status bar (y 535).
const LAUNCH_Y: f32 = 560.0;
/// Bursts keep this far from the left and right screen edges.
const MARGIN: f32 = 130.0;
/// The finale's second wave starts this many seconds in.
const SECOND_WAVE: f32 = 1.7;
const FINALE_WAVE_ROCKETS: usize = 5;
/// The last spark dies at least this long before the show ends.
const END_MARGIN: f32 = 0.05;

/// One rocket: its climb and the burst it ends in. Times are seconds after
/// the show started; positions are on the 800×600 source plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shell {
    pub launch: f32,
    /// Seconds of the climb; it bursts at `launch + rise`.
    pub rise: f32,
    pub from: (f32, f32),
    pub burst: (f32, f32),
    /// Sparks of the burst (40–80).
    pub sparks: u16,
    /// Initial speed (px/s) of the outer ring of sparks.
    pub speed: f32,
    /// Seconds the longest-lived spark lasts after the burst.
    pub life: f32,
    /// Spark core radius (px).
    pub size: f32,
    /// Main colour and accent (`PALETTE` indices).
    pub colors: [u8; 2],
    /// Seed of this burst's sparks.
    pub seed: u32,
}

impl Shell {
    pub fn bursts_at(&self) -> f32 {
        self.launch + self.rise
    }
}

/// How a stage show and the bigger finale look.
struct Style {
    sparks: (u16, u16),
    speed: (f32, f32),
    life: (f32, f32),
    size: f32,
    burst_y: (f32, f32),
    rise: (f32, f32),
    /// Seconds between two launches of a wave.
    spacing: f32,
}

const STAGE: Style = Style {
    sparks: (40, 64),
    speed: (135.0, 175.0),
    life: (0.95, 1.15),
    size: 1.6,
    burst_y: (120.0, 250.0),
    rise: (0.55, 0.75),
    spacing: 0.17,
};

const FINALE: Style = Style {
    sparks: (52, 76),
    speed: (175.0, 235.0),
    life: (1.0, 1.2),
    size: 2.1,
    burst_y: (95.0, 240.0),
    rise: (0.6, 0.8),
    spacing: 0.13,
};

/// Every rocket of the show for `cleared`, in launch order: 4–5 for a
/// stage, two waves of five bigger ones for the finale.
pub fn layout(cleared: &StageCleared) -> Vec<Shell> {
    let seed = (u32::from(cleared.activity) << 24) ^ (u32::from(cleared.stage) << 1) ^ u32::from(cleared.finished);
    let mut rng = Rng::new(seed);
    let end = cleared.duration_ms() as f32 / 1_000.0;
    let mut shells = Vec::new();
    if cleared.finished {
        for start in [0.0, SECOND_WAVE] {
            wave(&mut rng, (start, end), FINALE_WAVE_ROCKETS, &FINALE, &mut shells);
        }
    } else {
        let rockets = 4 + rng.below(2) as usize;
        wave(&mut rng, (0.0, end), rockets, &STAGE, &mut shells);
    }
    shells
}

/// One wave of `rockets`, launched one after another into shuffled columns
/// across the screen, between `start` and the show's `end`.
fn wave(rng: &mut Rng, (start, end): (f32, f32), rockets: usize, style: &Style, out: &mut Vec<Shell>) {
    let mut columns: Vec<usize> = (0..rockets).collect();
    for index in (1..rockets).rev() {
        columns.swap(index, rng.below(index as u32 + 1) as usize);
    }
    let colors = PALETTE.len() as u32;
    for (order, column) in columns.into_iter().enumerate() {
        let launch = start + order as f32 * style.spacing + rng.range(0.0, 0.08);
        let rise = rng.range(style.rise.0, style.rise.1);
        let x = MARGIN + (column as f32 + 0.5) / rockets as f32 * (WIDTH - 2.0 * MARGIN) + rng.range(-30.0, 30.0);
        let burst = (x, rng.range(style.burst_y.0, style.burst_y.1));
        let from = (x + rng.range(-45.0, 45.0), LAUNCH_Y);
        let main = rng.below(colors);
        let accent = (main + 1 + rng.below(colors - 1)) % colors;
        let sparks = style.sparks.0 + rng.below(u32::from(style.sparks.1 - style.sparks.0) + 1) as u16;
        let speed = rng.range(style.speed.0, style.speed.1);
        let life = rng.range(style.life.0, style.life.1).min(end - (launch + rise) - END_MARGIN);
        out.push(Shell {
            launch,
            rise,
            from,
            burst,
            sparks,
            speed,
            life,
            size: style.size,
            colors: [main as u8, accent as u8],
            seed: rng.next_u32(),
        });
    }
}
