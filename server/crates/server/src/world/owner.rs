//! The world's home: only the game thread can open it, and opening it never
//! waits (docs/design/xlqy-3.0-fix-list.md, section B).
//!
//! There is no lock. The world stays on one thread, whose tasks only take
//! turns at an `.await`. A [`Lease`] cannot be kept across an `.await` (a
//! task that tried would not compile, see the check below it), so whoever
//! opens the world finishes before anyone else can look.

use std::cell::{Cell, RefCell, RefMut};
use std::sync::OnceLock;
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use super::World;

/// One piece of game work longer than this is logged: every player waits
/// for it. One frame of the world tick is 40 ms.
const SLOW_WORK: Duration = Duration::from_millis(50);

/// State that belongs to the thread that first uses it.
pub(super) struct GameCell<T> {
    home: OnceLock<ThreadId>,
    state: RefCell<T>,
}

// SAFETY: `state` is only reached through `check_thread`, which lets exactly
// one thread through for the cell's whole life, and the `RefMut` it hands
// out is neither `Send` nor `Sync`. Other threads can at most drop the cell
// or its state, which `T: Send` allows.
unsafe impl<T: Send> Sync for GameCell<T> {}

impl<T> GameCell<T> {
    pub(super) fn new(state: T) -> Self {
        Self {
            home: OnceLock::new(),
            state: RefCell::new(state),
        }
    }

    fn check_thread(&self) {
        let here = std::thread::current().id();
        let home = *self.home.get_or_init(|| here);
        assert!(
            home == here,
            "the world belongs to thread {home:?} and was used on {here:?}; \
             send this work to the game thread (GameHandle::run)"
        );
    }

    /// Open the state. Panics on another thread, and when the caller already
    /// has it open further up the stack.
    pub(super) fn open(&self) -> RefMut<'_, T> {
        self.check_thread();
        self.state
            .try_borrow_mut()
            .expect("the world is already open in this piece of work; pass `&mut World` along")
    }

    /// [`Self::open`], or `None` when the caller already has it open further
    /// up the stack: for values that may be dropped inside game work.
    #[cfg(test)]
    pub(super) fn try_open(&self) -> Option<RefMut<'_, T>> {
        self.check_thread();
        self.state.try_borrow_mut().ok()
    }
}

/// The open world. When it closes, what the maps broadcast meanwhile goes
/// to the players on them.
pub struct Lease<'a> {
    world: RefMut<'a, World>,
    opened: Instant,
}

/// The build fails here if a [`Lease`] ever becomes `Send`: then a task
/// could keep the world open while it waits.
const _: fn() = || {
    trait AmbiguousIfSend<A> {
        fn check() {}
    }
    struct Sendable;
    impl<T: ?Sized> AmbiguousIfSend<()> for T {}
    impl<T: ?Sized + Send> AmbiguousIfSend<Sendable> for T {}
    let _ = <Lease<'static> as AmbiguousIfSend<_>>::check;
};

impl<'a> Lease<'a> {
    pub(super) fn new(world: RefMut<'a, World>) -> Self {
        Self {
            world,
            opened: Instant::now(),
        }
    }
}

impl std::ops::Deref for Lease<'_> {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

impl std::ops::DerefMut for Lease<'_> {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        self.world.save_v3_changes();
        self.world.deliver_map_events();
        let took = self.opened.elapsed();
        self.world.work_stats.add_work(took);
        if took > SLOW_WORK {
            tracing::warn!(
                took_ms = took.as_millis() as u64,
                "one piece of game work took too long; every player waited for it"
            );
        }
    }
}

thread_local! {
    static LONGEST: Cell<LongestTurn> = const { Cell::new(LongestTurn::NONE) };
}

/// The longest turn on this thread since the last [`LongestTurn::take`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LongestTurn {
    pub(crate) what: &'static str,
    pub(crate) took: Duration,
}

impl Default for LongestTurn {
    fn default() -> Self {
        Self::NONE
    }
}

impl LongestTurn {
    const NONE: Self = Self {
        what: "none",
        took: Duration::ZERO,
    };

    pub(crate) fn take() -> Self {
        LONGEST.replace(Self::NONE)
    }

    /// A turn is many pieces of world work, each perhaps short; every player
    /// waits for all of them together.
    pub(crate) fn note(what: &'static str, took: Duration) {
        if took > LONGEST.get().took {
            LONGEST.set(Self { what, took });
        }
        if took > SLOW_WORK {
            tracing::warn!(
                what,
                took_ms = took.as_millis() as u64,
                "one piece of game work took too long; every player waited for this turn"
            );
        }
    }
}

/// What the game thread did with the world since the last
/// [`Self::take`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WorkStats {
    /// Pieces of work, frames included.
    pub(crate) works: u64,
    pub(crate) longest_work: Duration,
    pub(crate) frames: u64,
    /// The furthest a frame started behind its time.
    pub(crate) latest_frame: Duration,
}

impl WorkStats {
    fn add_work(&mut self, took: Duration) {
        self.works += 1;
        self.longest_work = self.longest_work.max(took);
    }

    pub(crate) fn add_frame(&mut self, late: Duration) {
        self.frames += 1;
        self.latest_frame = self.latest_frame.max(late);
    }

    /// The numbers so far; a new period starts.
    pub(crate) fn take(&mut self) -> Self {
        std::mem::take(self)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn another_thread_is_refused() {
        // Arrange
        let cell = Arc::new(GameCell::new(1));
        *cell.open() += 1;

        // Act
        let elsewhere = std::thread::spawn({
            let cell = Arc::clone(&cell);
            move || *cell.open()
        })
        .join();

        // Assert
        let error = *elsewhere.unwrap_err().downcast::<String>().unwrap();
        assert!(
            error.contains("send this work to the game thread"),
            "{error}"
        );
        assert_eq!(*cell.open(), 2);
    }

    #[test]
    fn opening_it_twice_at_once_is_refused_and_does_not_wait() {
        // Arrange
        let cell = GameCell::new(());
        let first = cell.open();

        // Act
        let second = cell.try_open().is_some();
        drop(first);
        let after = cell.try_open().is_some();

        // Assert
        assert_eq!((second, after), (false, true));
    }

    #[test]
    fn a_new_period_starts_after_the_numbers_are_taken() {
        // Arrange
        let mut stats = WorkStats::default();
        stats.add_work(Duration::from_millis(3));
        stats.add_work(Duration::from_millis(9));
        stats.add_frame(Duration::from_millis(2));

        // Act
        let period = stats.take();

        // Assert
        assert_eq!((period.works, period.frames), (2, 1));
        assert_eq!(period.longest_work, Duration::from_millis(9));
        assert_eq!(period.latest_frame, Duration::from_millis(2));
        assert_eq!(stats, WorkStats::default());
    }
}
