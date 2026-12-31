use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Wake, Waker};

use super::super::deadline::NEEDED_MS;
use super::*;

struct Counter(AtomicUsize);
impl Wake for Counter {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn waker() -> Waker {
    Waker::from(Arc::new(Counter(AtomicUsize::new(0))))
}

/// A queue whose units are driven like `budget.rs` drives them: each served
/// unit is woken, runs and is charged, and the renderer no longer wants it.
#[derive(Default)]
struct Queue {
    turns: Turns,
    wanted: Wanted,
    names: std::collections::HashMap<Ticket, &'static str>,
}

impl Queue {
    fn add(&mut self, image: bool, name: &'static str) -> Ticket {
        let age = self.turns.load_age();
        self.add_aged(image, name, age)
    }

    fn add_aged(&mut self, image: bool, name: &'static str, age: u64) -> Ticket {
        let ticket = self.turns.enter(image, (!image).then(|| Arc::from(name)), age);
        self.turns.queue(ticket, waker());
        self.names.insert(ticket, name);
        ticket
    }

    fn want(&mut self, wants: &[(&str, Want)]) {
        self.wanted = wants.iter().map(|(url, want)| (Arc::from(*url), *want)).collect();
        self.turns.set_wanted(self.wanted.clone());
    }

    /// Serve one unit that takes `ms`; its name.
    fn serve(&mut self, ms: f64) -> Option<&'static str> {
        self.turns.wake_next(Room::Any)?.wake();
        let ticket = *self.names.keys().find(|ticket| !self.turns.is_queued(**ticket))?;
        assert!(self.turns.may_run(ticket, Room::Any), "a woken unit finds its class still next");
        let class = self.turns.leave(ticket)?;
        self.turns.charge(class, ms);
        let name = self.names.remove(&ticket)?;
        if self.wanted.remove(name).is_some() {
            self.turns.set_wanted(self.wanted.clone());
        }
        Some(name)
    }

    /// Serve everything, starting a new rendered frame when nothing may run.
    fn serve_all(&mut self, ms: f64) -> Vec<&'static str> {
        std::iter::from_fn(|| {
            self.serve(ms).or_else(|| {
                self.turns.begin_frame();
                self.serve(ms)
            })
        })
        .collect()
    }
}

#[test]
fn a_visible_frame_overtakes_queued_prefetch() {
    // Arrange
    let mut queue = Queue::default();
    queue.add(false, "death-1");
    queue.add(false, "death-2");
    queue.want(&[("npc", Want::Now), ("npc-next", Want::Clip)]);
    queue.add(false, "npc-next");
    queue.add(false, "npc");

    // Act
    let order = queue.serve_all(1.0);

    // Assert
    assert_eq!(order, ["npc", "npc-next", "death-1", "death-2"]);
}

#[test]
fn wants_are_served_from_the_most_to_the_least_urgent() {
    // Arrange
    let mut queue = Queue::default();
    queue.want(&[("sheet", Want::Sheet), ("clip", Want::Clip), ("near", Want::Nearby), ("npc", Want::Now)]);
    for name in ["prefetch", "sheet", "clip", "near", "npc"] {
        queue.add(false, name);
    }
    queue.add(true, "tile");

    // Act
    let front: Vec<_> = (0..3).filter_map(|_| queue.serve(1.0)).collect();
    let back = queue.serve_all(1.0);

    // Assert
    assert_eq!(front, ["npc", "tile", "near"]);
    assert_eq!(back, ["clip", "sheet", "prefetch"]);
}

#[test]
fn a_queued_prefetch_is_upgraded_when_its_actor_needs_it() {
    // Arrange
    let mut queue = Queue::default();
    for name in ["death-1", "death-2", "run-3"] {
        queue.add(false, name);
    }

    // Act
    queue.want(&[("run-3", Want::Now)]);

    // Assert
    assert_eq!(queue.serve_all(1.0), ["run-3", "death-1", "death-2"]);
}

#[test]
fn a_frame_nobody_wants_any_more_goes_back_to_its_place_in_the_prefetch() {
    // Arrange
    let mut queue = Queue::default();
    queue.want(&[("gone", Want::Now)]);
    for name in ["older", "gone", "newer"] {
        queue.add(false, name);
    }

    // Act
    queue.want(&[]);

    // Assert
    assert_eq!(queue.serve_all(1.0), ["older", "gone", "newer"]);
}

#[test]
fn images_and_needed_frames_share_the_front_by_time() {
    // Arrange: image units take 1 ms, actor frames 3 ms.
    let mut queue = Queue::default();
    queue.want(&[("a", Want::Now), ("b", Want::Now)]);
    queue.add(false, "a");
    queue.add(false, "b");
    for name in ["tile-1", "tile-2", "tile-3", "tile-4", "tile-5", "tile-6", "tile-7"] {
        queue.add(true, name);
    }
    queue.add(false, "prefetch");

    // Act
    let mut order = Vec::new();
    for _ in 0..9 {
        // The shares hold across rendered frames.
        queue.turns.begin_frame();
        let Some(name) = queue.serve(0.0) else { break };
        order.push(name);
        let (class, ms) = if name.starts_with("tile") { (Class::Image, 1.0) } else { (Class::Now, 3.0) };
        queue.turns.charge(class, ms);
    }

    // Assert
    assert_eq!(order, ["a", "tile-1", "tile-2", "tile-3", "tile-4", "tile-5", "tile-6", "b", "tile-7"]);
}

#[test]
fn prefetch_is_served_in_the_end_while_the_front_never_empties() {
    // Arrange
    let mut queue = Queue::default();
    queue.want(&[("npc", Want::Now), ("next", Want::Clip)]);
    queue.add(false, "prefetch");
    queue.add(false, "next");
    let mut served = Vec::new();

    // Act: every rendered frame brings a new tile and a new needed frame and
    // has time for one unit.
    for frame in 0..3 * STARVED_FRAMES {
        queue.want(&[("npc", Want::Now), ("next", Want::Clip)]);
        queue.add(true, "tile");
        queue.add(false, "npc");
        queue.turns.begin_frame();
        served.extend(queue.serve(5.0).map(|name| (frame, name)));
    }

    // Assert: both lanes of the front and both back classes got turns.
    for name in ["tile", "npc", "next", "prefetch"] {
        assert!(served.iter().any(|(_, served)| *served == name), "{name} starved: {served:?}");
    }
}

#[test]
fn prefetch_stops_for_the_frame_once_its_pixels_are_enough_to_upload() {
    // Arrange
    let mut queue = Queue::default();
    queue.want(&[("clip", Want::Clip)]);
    for name in ["clip", "prefetch-1", "prefetch-2"] {
        queue.add(false, name);
    }

    // Act
    let clip = queue.serve(0.1);
    queue.turns.finished(Some("clip"), PACED_BYTES / 2);
    let first = queue.serve(0.1);
    queue.turns.finished(Some("prefetch-1"), PACED_BYTES / 2);
    let full = queue.serve(0.1);
    let tile = queue.add(true, "tile");
    let tile_runs = queue.turns.may_run(tile, Room::Any);
    queue.turns.leave(tile);
    queue.names.remove(&tile);
    queue.turns.begin_frame();

    // Assert
    assert_eq!((clip, first, full), (Some("clip"), Some("prefetch-1"), None));
    assert!(tile_runs, "images are not paced");
    assert_eq!(queue.serve(0.1), Some("prefetch-2"));
}

#[test]
fn prefetch_is_held_while_an_actor_is_blank_but_not_for_ever() {
    // Arrange: the blank actor's frame is still being read from disk.
    let mut queue = Queue::default();
    queue.want(&[("npc", Want::Now)]);
    queue.add(false, "prefetch");

    // Act
    queue.turns.begin_frame();
    let held = queue.serve(0.1);
    queue.turns.hungry = [0; CLASSES];
    for _ in 0..HELD_FRAMES {
        queue.turns.begin_frame();
        queue.turns.hungry = [0; CLASSES];
    }

    // Assert
    assert_eq!(held, None);
    assert_eq!(queue.serve(0.1), Some("prefetch"));
}

#[test]
fn every_waiter_is_served_once() {
    // Arrange
    let mut queue = Queue::default();
    let names = ["a", "b", "c", "d", "e", "f"];
    for (index, name) in names.into_iter().enumerate() {
        queue.add(index % 3 == 0, name);
    }
    queue.want(&[("b", Want::Now), ("e", Want::Clip)]);

    // Act
    let mut served = queue.serve_all(1.0);

    // Assert
    served.sort_unstable();
    assert_eq!(served, names);
    assert!(queue.turns.units.is_empty() && queue.turns.by_url.is_empty());
    assert_eq!(queue.turns.waiting, [0; CLASSES]);
}

#[test]
fn a_started_load_goes_on_before_newer_loads_of_its_class() {
    // Arrange: a sheet's next cell queues after two newer frames did.
    let mut queue = Queue::default();
    let sheet = queue.turns.load_age();
    queue.add(false, "frame-1");
    queue.add(false, "frame-2");

    // Act
    queue.add_aged(false, "sheet", sheet);

    // Assert
    assert_eq!(queue.serve_all(1.0), ["sheet", "frame-1", "frame-2"]);
}

#[test]
fn a_woken_unit_that_lost_the_budget_keeps_its_turn() {
    // Arrange
    let mut queue = Queue::default();
    let first = queue.add(false, "first");
    queue.add(false, "second");
    queue.turns.wake_next(Room::Any);

    // Act: no time was left, so it queues again.
    queue.turns.queue(first, waker());

    // Assert
    assert_eq!(queue.serve_all(1.0), ["first", "second"]);
}

#[test]
fn a_less_urgent_unit_may_not_take_the_turn_of_a_woken_one() {
    // Arrange
    let mut queue = Queue::default();
    queue.want(&[("npc", Want::Now)]);
    let npc = queue.add(false, "npc");
    queue.turns.wake_next(Room::Any);

    // Act: prefetch arrives between the wake and the unit's poll.
    let prefetch = queue.add(false, "prefetch");

    // Assert
    assert!(!queue.turns.may_run(prefetch, Room::Any));
    assert!(queue.turns.may_run(npc, Room::Any));
    assert!(queue.turns.wake_next(Room::Any).is_none(), "the unit to serve is already awake");
}

#[test]
fn only_needed_frames_run_once_the_budget_is_spent() {
    // Arrange
    let mut queue = Queue::default();
    queue.want(&[("npc", Want::Now)]);
    let tile = queue.add(true, "tile");
    let npc = queue.add(false, "npc");

    // Act
    let woken = queue.turns.wake_next(Room::NowOnly).is_some();

    // Assert
    assert!(woken && !queue.turns.is_queued(npc) && queue.turns.is_queued(tile));
    assert!(queue.turns.may_run(npc, Room::NowOnly) && !queue.turns.may_run(npc, Room::None));
    queue.turns.leave(npc);
    assert!(queue.turns.wake_next(Room::NowOnly).is_none());
}

#[test]
fn a_cancelled_unit_leaves_the_queue() {
    // Arrange
    let mut queue = Queue::default();
    let gone = queue.add(false, "gone");
    queue.add(false, "kept");

    // Act
    queue.turns.leave(gone);
    queue.names.remove(&gone);

    // Assert
    assert_eq!(queue.serve_all(1.0), ["kept"]);
}

#[test]
fn a_sheet_decode_is_as_urgent_as_the_frame_that_waits_for_it() {
    // Arrange: a prefetch load decodes the sheet, a needed frame joins it.
    let mut queue = Queue::default();
    let (npc, leader): (Arc<str>, Arc<str>) = ("npc".into(), "leader".into());
    queue.add(false, "other");
    queue.add(false, "leader");

    // Act
    queue.turns.follow(&npc, &leader);
    queue.want(&[("npc", Want::Now)]);
    let first = queue.serve(1.0);
    queue.turns.unfollow(&npc);
    queue.want(&[]);
    queue.add(false, "leader");

    // Assert
    assert_eq!(first, Some("leader"));
    assert_eq!(queue.serve_all(1.0), ["other", "leader"]);
}

#[test]
fn prefetch_stops_where_a_missing_frame_still_goes_on() {
    // Arrange: the frame's own work ran past a refresh, and asset work has
    // had its small share of such a frame.
    let mut queue = Queue::default();
    queue.turns.begin_frame();
    queue.turns.set_own(30.0);
    queue.turns.set_elapsed(33.0);
    queue.turns.spend(3.0);
    queue.add(false, "prefetch");

    // Act
    let prefetch = queue.serve(1.0);
    queue.want(&[("npc", Want::Now)]);
    queue.add(false, "npc");
    let needed = queue.serve(1.0);
    queue.want(&[]);
    queue.turns.begin_frame();
    queue.turns.set_own(5.0);
    queue.turns.set_elapsed(5.0);

    // Assert
    assert_eq!((prefetch, needed), (None, Some("npc")));
    assert_eq!(queue.serve(1.0), Some("prefetch"));
}

#[test]
fn what_on_screen_actors_wait_for_goes_on_in_a_frame_that_is_nearly_long() {
    for (want, runs) in [(Some(Want::Now), true), (Some(Want::Clip), true), (Some(Want::Sheet), true), (None, false)] {
        // Arrange: the frame is 47 ms old when its own work is done.
        let mut queue = Queue::default();
        if let Some(want) = want {
            queue.want(&[("load", want)]);
        }
        let load = queue.add(false, "load");

        // Act
        queue.turns.begin_frame();
        queue.turns.set_own(47.0);
        queue.turns.set_elapsed(47.0);
        let first = queue.turns.may_run(load, Room::Any);
        queue.turns.spend(NEEDED_MS);
        let after_its_share = queue.turns.may_run(load, Room::Any);

        // Assert
        assert_eq!((first, after_its_share), (runs, false), "{want:?}");
    }
}

#[test]
fn the_pictures_of_one_rendered_frame_are_bounded() {
    // Arrange
    let mut queue = Queue::default();
    for name in ["ground-1", "ground-2", "ground-3"] {
        queue.add(true, name);
    }

    // Act
    queue.serve(0.1);
    queue.turns.finished(None, FRAME_BYTES - 1);
    let below = queue.serve(0.1);
    queue.turns.finished(None, 1);
    let full = queue.serve(0.1);
    queue.turns.begin_frame();
    let next = queue.serve(0.1);

    // Assert
    assert_eq!((below, full, next), (Some("ground-2"), None, Some("ground-3")));
}
