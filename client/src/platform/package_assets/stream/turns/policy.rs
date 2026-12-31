//! Scheduling classes, constants, and frame-pacing policy for [`Turns`].

use std::task::Waker;

use crate::package_assets::stream::deadline::{Deadline, Rule};
use crate::package_assets::wants::Want;

use super::Turns;

/// What a unit of asset work is for, most urgent first (see the parent module
/// docs for how the first three share the front).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    Image,
    Now,
    Nearby,
    Clip,
    Sheet,
    Later,
}

pub(super) const CLASSES: usize = 6;

impl Class {
    pub(super) const ALL: [Class; CLASSES] =
        [Class::Image, Class::Now, Class::Nearby, Class::Clip, Class::Sheet, Class::Later];
    /// Served in this order once the front is empty; their pixels are paced.
    pub(super) const BACK: [Class; 3] = [Class::Clip, Class::Sheet, Class::Later];
}

/// What may still run in this rendered frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// The frame's budget is not spent: any class.
    Any,
    /// The budget is spent, the small extra of [`Class::Now`] is not: those
    /// units are few and short, and a frame later is a frame of blank actors.
    NowOnly,
    None,
}

/// Rendered frames a class may wait without one unit before it goes first.
pub const STARVED_FRAMES: u32 = 12;

/// Pixel bytes the paced classes finish per rendered frame: about 20 actor
/// frames. Uploading several hundred prefetched frames as fast as they decode
/// made a dozen 50-100 ms frames in a row right after entering a map.
pub const PACED_BYTES: usize = 6 * 1024 * 1024;

/// Picture bytes finished per rendered frame, of whatever class. The enlarged
/// pictures of a city are some 350 MB: a quarter of a second at 60 frames.
pub const FRAME_BYTES: usize = 24 * 1024 * 1024;

/// Rendered frames in a row that wanted [`Want::Now`] frames hold the paced
/// classes back. After that (a frame that never loads) they go on.
pub const HELD_FRAMES: u32 = 30;

/// Time images get for each ms actors get while both wait at the front. Equal
/// shares made the ground of a new map arrive 1.5 times later on a slow CPU
/// that decodes PNG sheets.
pub const IMAGE_SHARE: f64 = 2.0;

/// When each class may run in a rendered frame, in the order of [`Class`]:
/// only what something on screen waits for may delay the next frame.
const RULES: [Rule; CLASSES] =
    [Rule::Missing, Rule::Missing, Rule::Missing, Rule::Playing, Rule::Playing, Rule::Spare];

impl Default for Deadline<CLASSES> {
    fn default() -> Self {
        Self::new(RULES)
    }
}

/// One waiting unit.
pub type Ticket = u64;

impl Turns {
    pub(super) fn pick(&self, room: Room) -> Option<Class> {
        let waits = |class: Class| {
            self.waiting[class as usize] > 0 && self.deadline.allows(class as usize)
        };
        match room {
            Room::Any => {}
            Room::NowOnly => return waits(Class::Now).then_some(Class::Now),
            Room::None => return None,
        }
        if self.finished_bytes >= FRAME_BYTES {
            return None;
        }
        let starved = Class::ALL
            .into_iter()
            .rev()
            .find(|class| waits(*class) && self.hungry[*class as usize] >= STARVED_FRAMES);
        if starved.is_some() {
            return starved;
        }
        let actor = [Class::Now, Class::Nearby].into_iter().find(|class| waits(*class));
        match (waits(Class::Image), actor) {
            (true, Some(actor)) => {
                Some(if self.images_ahead_ms < 0.0 { Class::Image } else { actor })
            }
            (true, None) => Some(Class::Image),
            (false, Some(actor)) => Some(actor),
            (false, None) => {
                let held =
                    self.paced_bytes >= PACED_BYTES || (1..=HELD_FRAMES).contains(&self.held);
                Class::BACK.into_iter().find(|class| !held && waits(*class))
            }
        }
    }

    /// Take the next queued unit's waker. `None` when nothing waits, or when
    /// every unit of the class to serve is already awake.
    pub fn wake_next(&mut self, room: Room) -> Option<Waker> {
        let class = self.pick(room)?;
        let (_, ticket) = self.queues[class as usize].pop_first()?;
        self.units.get_mut(&ticket)?.waker.take()
    }

    /// A unit of `class` ran for `ms`.
    pub fn charge(&mut self, class: Class, ms: f64) {
        self.hungry[class as usize] = 0;
        self.deadline.ran(class as usize, ms);
        if ms.is_finite() && ms > 0.0 {
            match class {
                Class::Image => self.images_ahead_ms += ms,
                Class::Now | Class::Nearby => self.images_ahead_ms -= IMAGE_SHARE * ms,
                Class::Clip | Class::Sheet | Class::Later => {}
            }
        }
    }

    pub(super) fn wants_now(&self) -> bool {
        self.wanted.values().any(|want| *want == Want::Now)
    }

    /// The load of `url` (`None`: an image) finished `bytes` of pixels,
    /// uploaded next frame.
    pub fn finished(&mut self, url: Option<&str>, bytes: usize) {
        self.finished_bytes += bytes;
        if Class::BACK.contains(&self.class_of(url.is_none(), url)) {
            self.paced_bytes += bytes;
        }
    }

    /// A rendered frame starts.
    pub fn begin_frame(&mut self) {
        self.paced_bytes = 0;
        self.finished_bytes = 0;
        self.deadline.begin_frame(self.waiting.map(|units| units > 0));
        self.held = if self.wants_now() { self.held.saturating_add(1) } else { 0 };
        let waits = |class: Class| self.waiting[class as usize] > 0;
        if !(waits(Class::Image) && (waits(Class::Now) || waits(Class::Nearby))) {
            self.images_ahead_ms = 0.0;
        }
        for class in Class::ALL {
            let hungry = &mut self.hungry[class as usize];
            *hungry = if self.waiting[class as usize] > 0 { *hungry + 1 } else { 0 };
        }
    }
}
