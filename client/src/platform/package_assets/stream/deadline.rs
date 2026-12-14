//! Keeps asset work from making a rendered frame long.
//!
//! The units of `turns` run after the frame's own work in the same turn of
//! the page's event loop, so how old the frame is by then is known when a
//! unit asks. How long the units of its class take on this machine tells when
//! it would be done. Three rules, by how much the player waits for the class:
//!
//! - [`Rule::Missing`] (the ground, blank actors): it may delay the next frame, but not to
//!   [`LONG_FRAME_MS`]. Work past a refresh eats into the next frame, so
//!   besides this frame's age the frame's own work plus the asset work after it
//!   must fit too. A frame that is long without any asset work has nothing to
//!   lose; there the per-frame budget alone decides. And every frame has
//!   [`NEEDED_MS`]: a page whose own work takes 45-50 ms never has room, and
//!   the ground of a new map came one unit every other frame.
//! - [`Rule::Playing`] (the frames and the sheet of what on-screen actors
//!   play; they show an earlier picture meanwhile): as above, but in a frame
//!   that is long by itself only [`NEEDED_MS`]. A sheet is a hundred times the
//!   work of a frame, and one that had every long frame made them longer.
//! - [`Rule::Spare`] (prefetch: nearly all the work after entering a map): in
//!   the time the page would otherwise wait for the next screen refresh, which
//!   delays nothing. A frame whose own work runs past a refresh has no such
//!   time: the next one is due at once and starts later by whatever runs here.
//!   Then only [`SPARE_MS`] per frame, and by the rule above.
//!
//! So that loading never stops, a class whose units waited [`PATIENCE`] frames
//! in a row gets one unit anyway ([`Deadline::begin_frame`]).

// Only the browser/Electron reader (and tests) queue asset work.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

/// A rendered frame longer than this is a visible hitch.
pub const LONG_FRAME_MS: f64 = 50.0;

/// The screen refresh frames are aligned to. 60 Hz for every screen: on a
/// faster one spare work may take up to two or three of its refreshes.
pub const REFRESH_MS: f64 = 1000.0 / 60.0;

/// Work per frame of [`Rule::Spare`] on a page too slow to have spare time.
pub const SPARE_MS: f64 = 2.0;

/// Work every frame has for what is on screen, however old it is.
pub const NEEDED_MS: f64 = 4.0;

/// For how many rendered frames in a row a class's units may all be kept out.
pub const PATIENCE: u32 = 4;

/// What still follows the last unit in a frame: finishing the load, the
/// browser handing the canvas to the compositor.
pub const TAIL_MS: f64 = 2.0;

/// Margin before [`LONG_FRAME_MS`]: the tail, and a next frame that costs a
/// little more than this one.
pub const MARGIN_MS: f64 = 5.0;

/// Assumed for a class before its first unit ran.
const FIRST_GUESS_MS: f64 = 1.0;

/// How fast a class forgets its longest unit: per unit, and per frame it
/// waits (one long unit must not keep it out for good).
const FORGET_PER_UNIT: f64 = 0.9;
const FORGET_PER_FRAME: f64 = 0.95;

/// When the units of a class may run (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Missing,
    Playing,
    Spare,
}

#[derive(Clone, Copy, Debug)]
struct Pace {
    /// About the longest unit lately.
    longest_ms: f64,
    kept_out: u32,
}

#[derive(Debug)]
pub struct Deadline<const CLASSES: usize> {
    rules: [Rule; CLASSES],
    classes: [Pace; CLASSES],
    /// Since the refresh this rendered frame belongs to.
    elapsed_ms: f64,
    /// The frame's own work (game, rendering), and the asset work since.
    own_ms: f64,
    spent_ms: f64,
}

impl<const CLASSES: usize> Deadline<CLASSES> {
    pub const fn new(rules: [Rule; CLASSES]) -> Self {
        let pace = Pace { longest_ms: FIRST_GUESS_MS, kept_out: 0 };
        Self { rules, classes: [pace; CLASSES], elapsed_ms: 0.0, own_ms: 0.0, spent_ms: 0.0 }
    }

    /// A rendered frame starts; `waiting` are the classes with units.
    pub fn begin_frame(&mut self, waiting: [bool; CLASSES]) {
        self.elapsed_ms = 0.0;
        self.spent_ms = 0.0;
        for (pace, waiting) in self.classes.iter_mut().zip(waiting) {
            pace.kept_out = if waiting { pace.kept_out.saturating_add(1) } else { 0 };
            pace.longest_ms *= FORGET_PER_FRAME;
        }
    }

    /// The rendered frame is `ms` old.
    pub fn set_elapsed(&mut self, ms: f64) {
        self.elapsed_ms = ms;
    }

    /// The frame's own work is done and took `ms`.
    pub fn set_own(&mut self, ms: f64) {
        self.own_ms = ms;
    }

    /// `ms` went to asset work.
    pub fn spend(&mut self, ms: f64) {
        self.spent_ms += ms;
    }

    /// Whether one more unit of `class` fits in the rendered frame.
    pub fn allows(&self, class: usize) -> bool {
        let (rule, pace) = (self.rules[class], self.classes[class]);
        // One long unit may overdraw the share of needed work: it cannot wait
        // for a frame with room for it.
        let share = rule != Rule::Spare && self.spent_ms < NEEDED_MS;
        share || pace.longest_ms <= self.left(rule) || pace.kept_out > PATIENCE
    }

    /// Time left in the rendered frame for work of `class`.
    pub fn left_ms(&self, class: usize) -> f64 {
        self.left(self.rules[class])
    }

    fn left(&self, rule: Rule) -> f64 {
        match rule {
            Rule::Missing => self.before_long(f64::INFINITY).max(NEEDED_MS - self.spent_ms),
            Rule::Playing => self.before_long(0.0).max(NEEDED_MS - self.spent_ms),
            Rule::Spare => {
                let until_refresh = REFRESH_MS - TAIL_MS - self.elapsed_ms;
                until_refresh.max(self.before_long(f64::INFINITY).min(SPARE_MS - self.spent_ms))
            }
        }
    }

    /// Time until the frame or the next one is long; `when_long` if one of
    /// them is without any asset work.
    fn before_long(&self, when_long: f64) -> f64 {
        let room = |used_ms: f64| LONG_FRAME_MS - MARGIN_MS - used_ms;
        let this = if self.elapsed_ms >= LONG_FRAME_MS { when_long } else { room(self.elapsed_ms) };
        let next = if self.own_ms >= LONG_FRAME_MS { when_long } else { room(self.own_ms + self.spent_ms) };
        this.min(next)
    }

    /// A unit of `class` ran for `ms`.
    pub fn ran(&mut self, class: usize, ms: f64) {
        let pace = &mut self.classes[class];
        pace.kept_out = 0;
        if ms.is_finite() {
            pace.longest_ms = ms.max(pace.longest_ms * FORGET_PER_UNIT);
        }
    }
}

#[cfg(test)]
#[path = "deadline_tests.rs"]
mod tests;
