//! Damage numbers.

use std::collections::HashMap;

use glam::Vec2;

// ── 5. `KmHurtEffect` Bitmap Hurt & Experience Digits (`hurt_numbers`) ──────

pub const LOCAL_DAMAGE: u8 = 1;
pub const ONE_POINT: u8 = 2;
pub const EXPERIENCE: u8 = 3;
pub const ACTOR_DAMAGE: u8 = 4;
pub const ABOVE_FRAME_TOP: f32 = 30.0;
pub const DIGIT_SPACING: f32 = 10.0;

/// The source floats gains of 10 and more; the phone shows every kill's.
pub const MIN_EXPERIENCE: i64 = 1;
pub const DIGIT_SIZE: Vec2 = Vec2::new(9.0, 13.0);
pub const EXP_LABEL_SIZE: Vec2 = Vec2::new(36.0, 17.0);

/// The 9x13 source digits come out at 2 mm on a phone: experience and damage
/// are drawn larger, growing from the floater's own point.
pub const EXP_MAGNIFY: f32 = 1.8;
pub const DAMAGE_MAGNIFY: f32 = 1.35;
pub const CRIT_MAGNIFY: f32 = 1.85;

/// Screen magnification of one floater and the point it grows from.
pub fn magnify(floater: &HurtFloater, rise: f32) -> (f32, Vec2) {
    let (factor, drop) = if floater.label {
        (EXP_MAGNIFY, 80.0)
    } else if floater.critical {
        (CRIT_MAGNIFY, 0.0)
    } else {
        (DAMAGE_MAGNIFY, 0.0)
    };
    (
        factor,
        Vec2::new(floater.origin.x, floater.origin.y - rise + drop),
    )
}

const HURT_TICK_SECONDS: f32 = 0.04;
const HURT_START_ALPHA: i32 = 32;
pub const HURT_LIFETIME_SECONDS: f32 = 49.0 * HURT_TICK_SECONDS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HurtOwner {
    Local,
    Actor,
    Monster,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HurtFloater {
    pub value: i64,
    pub kind: u8,
    pub label: bool,
    pub critical: bool,
    pub origin: Vec2,
    pub age: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HurtGlyph {
    pub kind: u8,
    pub frame: Option<u8>,
    pub top_left: Vec2,
}

pub fn glyph_path(glyph: &HurtGlyph) -> String {
    match glyph.frame {
        Some(digit) => format!(
            "assets/ui/hurt-numbers/digits-{}_f{digit:03}.png",
            glyph.kind
        ),
        None => "assets/ui/hurt-numbers/exp-label_f000.png".into(),
    }
}

pub fn all_hurt_digit_paths() -> Vec<String> {
    (1..=4u8)
        .flat_map(|kind| {
            (0..10u8).map(move |digit| {
                glyph_path(&HurtGlyph {
                    kind,
                    frame: Some(digit),
                    top_left: Vec2::ZERO,
                })
            })
        })
        .chain(["assets/ui/hurt-numbers/exp-label_f000.png".to_owned()])
        .collect()
}

pub fn damage_kind(owner: HurtOwner, lost: i64, killed: bool) -> u8 {
    match owner {
        HurtOwner::Monster if killed => ACTOR_DAMAGE,
        _ if lost == 1 => ONE_POINT,
        HurtOwner::Local => LOCAL_DAMAGE,
        HurtOwner::Actor | HurtOwner::Monster => ACTOR_DAMAGE,
    }
}

pub fn hurt_motion(age: f32) -> (f32, f32) {
    let ticks = (age.max(0.0) / HURT_TICK_SECONDS) as u32;
    let (mut rise, mut speed, mut alpha) = (0i32, 1i32, HURT_START_ALPHA);
    for _ in 0..ticks {
        rise += speed;
        if alpha < 10 {
            speed += 1;
        }
        if rise > 15 {
            alpha -= 1;
            if alpha < 0 {
                return (rise as f32, 0.0);
            }
        }
    }
    (rise as f32, alpha as f32 / HURT_START_ALPHA as f32)
}

pub fn hurt_layout(floater: &HurtFloater, rise: f32) -> Vec<HurtGlyph> {
    let digits = floater.value.max(0).to_string();
    let width = digits.len() as i64 * DIGIT_SPACING as i64;
    let mut x = floater.origin.x - (width >> 1) as f32 - 7.0;
    let mut y = floater.origin.y - rise;
    if floater.label {
        x -= 10.0;
        y += 80.0;
    }
    let mut glyphs: Vec<HurtGlyph> = digits
        .bytes()
        .enumerate()
        .map(|(index, digit)| HurtGlyph {
            kind: floater.kind,
            frame: Some(digit - b'0'),
            top_left: Vec2::new(x + index as f32 * DIGIT_SPACING, y),
        })
        .collect();
    if floater.label {
        glyphs.push(HurtGlyph {
            kind: floater.kind,
            frame: None,
            top_left: Vec2::new(x + width as f32, y - 2.0),
        });
    }
    glyphs
}

const CRIT_MARK_TTL_SECONDS: f32 = 0.5;

#[derive(Default)]
pub struct HurtState {
    pub floaters: Vec<HurtFloater>,
    last_life: HashMap<String, i64>,
    pending_crits: HashMap<String, f32>,
    last_exp: Option<i64>,
    seed: u32,
}

impl HurtState {
    fn jitter(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((self.seed >> 16) % 16) as f32
    }

    pub fn mark_critical(&mut self, id: &str) {
        self.pending_crits
            .insert(id.to_owned(), CRIT_MARK_TTL_SECONDS);
    }

    fn push(&mut self, value: i64, kind: u8, label: bool, critical: bool, anchor: Vec2) {
        let origin = Vec2::new(anchor.x + self.jitter(), anchor.y);
        self.floaters.push(HurtFloater {
            value,
            kind,
            label,
            critical,
            origin,
            age: 0.0,
        });
        if self.floaters.len() > 48 {
            let excess = self.floaters.len() - 48;
            self.floaters.drain(0..excess);
        }
    }

    pub fn observe_life(
        &mut self,
        id: &str,
        life: i64,
        owner: HurtOwner,
        anchor: Vec2,
        killing_blow: Option<i64>,
    ) {
        let Some(previous) = self.last_life.insert(id.to_owned(), life) else {
            return;
        };
        if previous <= 0 || life >= previous {
            return;
        }
        let killed = life <= 0;
        let lost = killing_blow
            .filter(|_| killed)
            .unwrap_or(previous - life.max(0));
        let critical = self.pending_crits.remove(id).is_some();
        self.push(
            lost,
            damage_kind(owner, lost, killed),
            false,
            critical,
            anchor,
        );
    }

    pub fn observe_exp(&mut self, exp: i64, anchor: Vec2) {
        let Some(previous) = self.last_exp.replace(exp) else {
            return;
        };
        if exp - previous >= MIN_EXPERIENCE {
            self.push(exp - previous, EXPERIENCE, true, false, anchor);
        }
    }

    pub fn retain_actors(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.last_life.retain(|id, _| keep(id));
        self.pending_crits.retain(|id, _| keep(id));
    }

    pub fn advance(&mut self, dt_seconds: f32) {
        for floater in &mut self.floaters {
            floater.age += dt_seconds;
        }
        self.floaters
            .retain(|floater| floater.age < HURT_LIFETIME_SECONDS);
        self.pending_crits.retain(|_, ttl| {
            *ttl -= dt_seconds;
            *ttl > 0.0
        });
    }
}
