//! Whose turn it is to use the browser main thread for asset work.
//!
//! Decoding and composing run in units on the page's only thread, under a
//! small budget per rendered frame. Every waiting unit belongs to a [`Class`]
//! and [`Turns`] picks the next one:
//!
//! 1. [`Class::Image`] (map tiles, map objects, minimap, UI images) and
//!    [`Class::Now`] (an actor on screen with nothing to draw, the local
//!    player's missing frame) share the front by time: while both wait, images
//!    get [`IMAGE_SHARE`] times as much. [`Class::Nearby`] (an actor just out
//!    of view with nothing to draw) uses the actors' share after `Now`.
//! 2. [`Class::Clip`]: the rest of the clips on-screen actors are playing.
//! 3. [`Class::Sheet`]: their whole sheets, which replace those clips.
//! 4. [`Class::Later`]: prefetch (other directions, actions, death frames).
//!
//! Each finished frame is also a texture to upload in the next rendered frame,
//! which costs far more than decoding it. So the last three classes finish at
//! most [`PACED_BYTES`] of pixels per rendered frame, and they wait while an
//! on-screen actor has nothing to draw ([`HELD_FRAMES`] at most).
//!
//! All classes together finish at most [`FRAME_BYTES`] per rendered frame: until
//! its upload a frame is in memory several times, and that memory never shrinks.
//!
//! A class that waited [`STARVED_FRAMES`] rendered frames without one unit
//! goes first once, so everybody is served in the end.
//!
//! Inside a class the oldest *load* goes first, so a load of many units (a
//! sheet assembled cell by cell) is finished instead of queueing behind every
//! newer load after each cell. The renderer names the URLs it wants each
//! frame ([`Turns::set_wanted`]); units that already wait change class then.
//!
//! A unit that would make the rendered frame long waits for the next one
//! (`deadline`).
//!
//! Plain data without a clock: `platform/web/package_source/budget.rs` adds
//! the time budget and the futures.

// Only the browser/Electron reader (and tests) queue asset work.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::task::Waker;

use super::deadline::{Deadline, Rule};
use crate::package_assets::wants::{Want, Wanted};

/// What a unit of asset work is for, most urgent first (see the module docs
/// for how the first three share the front).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    Image,
    Now,
    Nearby,
    Clip,
    Sheet,
    Later,
}

const CLASSES: usize = 6;

impl Class {
    const ALL: [Class; CLASSES] =
        [Class::Image, Class::Now, Class::Nearby, Class::Clip, Class::Sheet, Class::Later];
    /// Served in this order once the front is empty; their pixels are paced.
    const BACK: [Class; 3] = [Class::Clip, Class::Sheet, Class::Later];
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

#[derive(Debug)]
struct Unit {
    /// The load's URL; `None` for work no renderer asks for by name.
    url: Option<Arc<str>>,
    image: bool,
    class: Class,
    /// Load age: smaller goes first inside a class.
    age: u64,
    /// `Some` while queued, `None` once woken (or not yet polled).
    waker: Option<Waker>,
}

#[derive(Default)]
pub struct Turns {
    deadline: Deadline<CLASSES>,
    units: HashMap<Ticket, Unit>,
    /// Queued units of each class, oldest load first.
    queues: [BTreeSet<(u64, Ticket)>; CLASSES],
    /// Units of each class that want to run: queued ones and woken ones.
    waiting: [usize; CLASSES],
    by_url: HashMap<Arc<str>, Vec<Ticket>>,
    wanted: Wanted,
    /// Loads waiting for a sheet another load decodes: waiting URL -> the
    /// decoding load's URL, and the reverse. The decoding load is as wanted
    /// as the most wanted load behind it.
    leader_of: HashMap<Arc<str>, Arc<str>>,
    followers: HashMap<Arc<str>, Vec<Arc<str>>>,
    /// Time images had at the front, less what actors' time entitles them
    /// to: images go next while it is negative.
    images_ahead_ms: f64,
    /// Rendered frames in a row a class waited without running a unit.
    hungry: [u32; CLASSES],
    /// Pixel bytes the paced classes finished in this rendered frame.
    paced_bytes: usize,
    /// Bytes all classes finished in this rendered frame.
    finished_bytes: usize,
    /// Rendered frames in a row with a `Want::Now` URL.
    held: u32,
    next_ticket: Ticket,
    next_age: u64,
}

impl Turns {
    /// The rendered frame is `ms` old.
    pub fn set_elapsed(&mut self, ms: f64) {
        self.deadline.set_elapsed(ms);
    }

    /// The rendered frame's own work is done and took `ms`.
    pub fn set_own(&mut self, ms: f64) {
        self.deadline.set_own(ms);
    }

    /// `ms` of this rendered frame went to asset work.
    pub fn spend(&mut self, ms: f64) {
        self.deadline.spend(ms);
    }

    /// Time left in this rendered frame for a unit of `class`.
    pub fn left_ms(&self, class: Class) -> f64 {
        self.deadline.left_ms(class as usize)
    }

    /// The age of a load that starts now (its units wait with this age).
    pub fn load_age(&mut self) -> u64 {
        self.next_age += 1;
        self.next_age
    }

    fn class_of(&self, image: bool, url: Option<&str>) -> Class {
        if image {
            return Class::Image;
        }
        let want = url.and_then(|url| {
            let behind = self.followers.get(url).into_iter().flatten();
            let behind = behind.filter_map(|follower| self.wanted.get(follower)).max();
            self.wanted.get(url).max(behind)
        });
        match want {
            Some(Want::Now) => Class::Now,
            Some(Want::Nearby) => Class::Nearby,
            Some(Want::Clip) => Class::Clip,
            Some(Want::Sheet) => Class::Sheet,
            None => Class::Later,
        }
    }

    /// `follower` waits for work that the load of `leader` does.
    pub fn follow(&mut self, follower: &Arc<str>, leader: &Arc<str>) {
        self.unfollow(follower);
        self.leader_of.insert(Arc::clone(follower), Arc::clone(leader));
        self.followers.entry(Arc::clone(leader)).or_default().push(Arc::clone(follower));
        self.reclass_url(leader);
    }

    pub fn unfollow(&mut self, follower: &str) {
        let Some(leader) = self.leader_of.remove(follower) else {
            return;
        };
        if let Some(followers) = self.followers.get_mut(&leader) {
            followers.retain(|other| **other != *follower);
            if followers.is_empty() {
                self.followers.remove(&leader);
            }
        }
        self.reclass_url(&leader);
    }

    /// A unit wants to run. Follow with `may_run`, and `queue` if it may not.
    pub fn enter(&mut self, image: bool, url: Option<Arc<str>>, age: u64) -> Ticket {
        self.next_ticket += 1;
        let ticket = self.next_ticket;
        let class = self.class_of(image, url.as_deref());
        self.waiting[class as usize] += 1;
        if let Some(url) = &url {
            self.by_url.entry(Arc::clone(url)).or_default().push(ticket);
        }
        self.units.insert(ticket, Unit { url, image, class, age, waker: None });
        ticket
    }

    /// The unit runs now or was cancelled: it no longer waits.
    pub fn leave(&mut self, ticket: Ticket) -> Option<Class> {
        let unit = self.units.remove(&ticket)?;
        self.waiting[unit.class as usize] -= 1;
        self.queues[unit.class as usize].remove(&(unit.age, ticket));
        if let Some(url) = &unit.url {
            if let Some(tickets) = self.by_url.get_mut(url) {
                tickets.retain(|other| *other != ticket);
                if tickets.is_empty() {
                    self.by_url.remove(url);
                }
            }
        }
        Some(unit.class)
    }

    /// Whether `ticket`'s class is the one to serve next.
    pub fn may_run(&self, ticket: Ticket, room: Room) -> bool {
        self.units.get(&ticket).is_some_and(|unit| self.pick(room) == Some(unit.class))
    }

    /// Wait for `wake_next`.
    pub fn queue(&mut self, ticket: Ticket, waker: Waker) {
        if let Some(unit) = self.units.get_mut(&ticket) {
            unit.waker = Some(waker);
            self.queues[unit.class as usize].insert((unit.age, ticket));
        }
    }

    pub fn is_queued(&self, ticket: Ticket) -> bool {
        self.units.get(&ticket).is_some_and(|unit| unit.waker.is_some())
    }

    fn pick(&self, room: Room) -> Option<Class> {
        let waits = |class: Class| self.waiting[class as usize] > 0 && self.deadline.allows(class as usize);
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
            (true, Some(actor)) => Some(if self.images_ahead_ms < 0.0 { Class::Image } else { actor }),
            (true, None) => Some(Class::Image),
            (false, Some(actor)) => Some(actor),
            (false, None) => {
                let held = self.paced_bytes >= PACED_BYTES || (1..=HELD_FRAMES).contains(&self.held);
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

    fn wants_now(&self) -> bool {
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

    /// Replace what the renderer wants; waiting units of URLs whose want
    /// changed move to their new class and keep their age.
    pub fn set_wanted(&mut self, wanted: Wanted) {
        let previous = std::mem::replace(&mut self.wanted, wanted);
        if self.held == 0 && self.wants_now() {
            // Before this frame's new loads start, not only from the next.
            self.held = 1;
        }
        let changed: Vec<Arc<str>> = self
            .wanted
            .iter()
            .filter(|(url, want)| previous.get(*url) != Some(*want))
            .map(|(url, _)| url)
            .chain(previous.keys().filter(|url| !self.wanted.contains_key(*url)))
            .cloned()
            .collect();
        for url in changed {
            self.reclass_url(&url);
            if let Some(leader) = self.leader_of.get(&url).cloned() {
                self.reclass_url(&leader);
            }
        }
    }

    fn reclass_url(&mut self, url: &str) {
        for ticket in self.by_url.get(url).cloned().unwrap_or_default() {
            self.reclass(ticket);
        }
    }

    fn reclass(&mut self, ticket: Ticket) {
        let Some(unit) = self.units.get(&ticket) else {
            return;
        };
        let (old, class) = (unit.class, self.class_of(unit.image, unit.url.as_deref()));
        if old == class {
            return;
        }
        let place = (unit.age, ticket);
        self.waiting[old as usize] -= 1;
        self.waiting[class as usize] += 1;
        if self.queues[old as usize].remove(&place) {
            self.queues[class as usize].insert(place);
        }
        if let Some(unit) = self.units.get_mut(&ticket) {
            unit.class = class;
        }
    }
}

#[cfg(test)]
#[path = "turns_tests.rs"]
mod turns_tests;
