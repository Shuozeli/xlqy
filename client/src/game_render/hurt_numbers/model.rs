//! `KmHurtEffect` (blade2/src/KmEffect.cpp:124-187) numbers: which digit set
//! a life or experience change uses, the source rise/fade, and the glyph
//! layout of `DrawHurt`.

use bevy::platform::collections::HashMap;

use bevy::prelude::Vec2;

/// `\Face\数字1.img`: damage the local character takes (`RecvSpcLife`).
pub const LOCAL_DAMAGE: u8 = 1;
/// `\Face\数字2.img`: any one-point loss.
pub const ONE_POINT: u8 = 2;
/// `\Face\数字3.img` plus `\Face\经验.img`: experience gains (`RecvSpcExp`).
pub const EXPERIENCE: u8 = 3;
/// `\Face\数字4.img`: other players, monsters, pets and summons.
pub const ACTOR_DAMAGE: u8 = 4;
/// `KmObj::AddHurtEffect` anchors the number this far above the frame top.
pub const ABOVE_FRAME_TOP: f32 = 30.0;
/// `m_WordDis`: one digit every 10 px.
pub const DIGIT_SPACING: f32 = 10.0;
/// `RecvSpcExp` shows gains of at least 10.
pub const MIN_EXPERIENCE: i64 = 10;
/// One KmHurtEffect::Activate step per NPC tick (40 ms).
const TICK_SECONDS: f32 = 0.04;
/// Alpha 32 at start; the effect is deleted once it drops below zero.
const START_ALPHA: i32 = 32;
/// Total lifetime: 16 rising ticks, then 33 fading ticks.
pub const LIFETIME_SECONDS: f32 = 49.0 * TICK_SECONDS;

/// Whose life changed: it selects the digit set like the receive handlers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// `RecvSpcLife` for `m_Spc`.
    Local,
    /// `RecvSpcLife` for a `KmMpc`, pet/summon life.
    Actor,
    /// `RecvNpcLife` / `RecvNpcDie` for a monster.
    Monster,
}

/// One floating `KmHurtEffect`.
#[derive(Clone, Debug, PartialEq)]
pub struct Floater {
    pub value: i64,
    pub kind: u8,
    /// Followed by the `经验` image.
    pub label: bool,
    /// Whether this damage floater came from a critical hit.
    pub critical: bool,
    /// `m_X` (with its `GmRandom(0, 15)` offset) and `m_Y` in world pixels.
    pub origin: Vec2,
    pub age: f32,
}

/// One image to draw: digit `frame` of a set, or the label (`frame` None).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub kind: u8,
    pub frame: Option<u8>,
    /// Top-left in world pixels (`DrawTrans` with a zero image centre).
    pub top_left: Vec2,
}

/// The digit set for a life loss of `lost`. `RecvNpcDie` always uses set 4
/// for the life that was left.
pub fn damage_kind(owner: Owner, lost: i64, killed: bool) -> u8 {
    match owner {
        Owner::Monster if killed => ACTOR_DAMAGE,
        _ if lost == 1 => ONE_POINT,
        Owner::Local => LOCAL_DAMAGE,
        Owner::Actor | Owner::Monster => ACTOR_DAMAGE,
    }
}

/// Rise in source pixels and opacity (0..=1) after `age` seconds.
pub fn motion(age: f32) -> (f32, f32) {
    let ticks = (age.max(0.0) / TICK_SECONDS) as u32;
    let (mut rise, mut speed, mut alpha) = (0i32, 1i32, START_ALPHA);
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
    (rise as f32, alpha as f32 / START_ALPHA as f32)
}

/// `KmHurtEffect::DrawHurt` glyph positions after rising `rise` pixels.
pub fn layout(floater: &Floater, rise: f32) -> Vec<Glyph> {
    let digits = floater.value.max(0).to_string();
    let width = digits.len() as i64 * DIGIT_SPACING as i64;
    let mut x = floater.origin.x - (width >> 1) as f32 - 7.0;
    let mut y = floater.origin.y - rise;
    if floater.label {
        x -= 10.0;
        y += 80.0;
    }
    let mut glyphs: Vec<Glyph> = digits
        .bytes()
        .enumerate()
        .map(|(index, digit)| Glyph {
            kind: floater.kind,
            frame: Some(digit - b'0'),
            top_left: Vec2::new(x + index as f32 * DIGIT_SPACING, y),
        })
        .collect();
    if floater.label {
        glyphs.push(Glyph {
            kind: floater.kind,
            frame: None,
            top_left: Vec2::new(x + width as f32, y - 2.0),
        });
    }
    glyphs
}

/// How long a server-authored critical marker waits for the matching life drop.
const CRIT_MARK_TTL_SECONDS: f32 = 0.5;

/// Floating numbers and the life/experience they were derived from.
#[derive(Default)]
pub struct HurtState {
    pub floaters: Vec<Floater>,
    last_life: HashMap<String, i64>,
    pending_crits: HashMap<String, f32>,
    last_exp: Option<i64>,
    seed: u32,
}

impl HurtState {
    /// `GmRandom(0, 15)` for `m_X`.
    fn jitter(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((self.seed >> 16) % 16) as f32
    }

    /// Mark `id` so its next observed HP drop renders as a critical hit.
    pub fn mark_critical(&mut self, id: &str) {
        self.pending_crits
            .insert(id.to_owned(), CRIT_MARK_TTL_SECONDS);
    }

    fn push(&mut self, value: i64, kind: u8, label: bool, critical: bool, anchor: Vec2) {
        let origin = Vec2::new(anchor.x + self.jitter(), anchor.y);
        self.floaters.push(Floater {
            value,
            kind,
            label,
            critical,
            origin,
            age: 0.0,
        });
    }

    /// A life update; a drop adds a number. A dead monster's life counts as
    /// zero; its killing blow shows `killing_blow` (`S2cNpcDied`) when the
    /// server sent it, else the life that was left.
    pub fn observe_life(
        &mut self,
        id: &str,
        life: i64,
        owner: Owner,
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

    /// `RecvSpcExp`: a gain of at least 10 adds a 数字3 number and 经验.
    pub fn observe_exp(&mut self, exp: i64, anchor: Vec2) {
        let Some(previous) = self.last_exp.replace(exp) else {
            return;
        };
        if exp - previous >= MIN_EXPERIENCE {
            self.push(exp - previous, EXPERIENCE, true, false, anchor);
        }
    }

    /// Nothing was shown for a while: the next observation is a new start,
    /// not one number for everything that happened meanwhile.
    pub fn forget_observed(&mut self) {
        self.last_life.clear();
        self.pending_crits.clear();
        self.last_exp = None;
    }

    /// Forget actors that left the view.
    pub fn retain_actors(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.last_life.retain(|id, _| keep(id));
        self.pending_crits.retain(|id, _| keep(id));
    }

    /// Age every number and delete the faded ones.
    pub fn advance(&mut self, seconds: f32) {
        for floater in &mut self.floaters {
            floater.age += seconds;
        }
        self.floaters
            .retain(|floater| floater.age < LIFETIME_SECONDS);
        self.pending_crits.retain(|_, ttl| {
            *ttl -= seconds;
            *ttl > 0.0
        });
    }
}
