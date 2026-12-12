//! Main-thread glue for `package_assets::build_budget` in the browser.
//!
//! Asset-reader futures run on the page's only thread. Before each unit of
//! decode/unpack work a future awaits `reserve`; when this frame's budget is
//! spent it queues its `Waker` and suspends (zero polling timers).
//!
//! Waiting units are woken one at a time, in order: one when a frame starts
//! (`begin_frame`), and the next whenever a unit finishes with budget left.
//! Waking every waiter each frame polled thousands of actor-frame tasks per
//! frame on a busy map only for all but a few to queue again.
//!
//! Two lanes share the budget. Static images (map tiles, map objects, the
//! minimap, UI images: a bounded set per screen) go in [`Lane::Images`];
//! generated actor frames, which a busy map queues by the thousand
//! (directions, actions, death warm-up), go in [`Lane::Frames`]. Each frame
//! actor-frame work gets a small share first ([`FRAMES_SHARE_MS`]); beyond
//! it, image work goes first and frame work waits while any is queued, so a
//! new map's ground and minimap are not stuck behind actor frames
//! (docs/desktop-smoothness.md, 换地图).

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use crate::package_assets::build_budget::{FrameBudget, WASM_FRAME_BUDGET_MS};
use crate::package_assets::stream::waiters::WaiterList;

thread_local! {
    static BUDGET: RefCell<FrameBudget> = const { RefCell::new(FrameBudget::new(WASM_FRAME_BUDGET_MS)) };
    /// `yield_frame` callers: all woken when a frame starts.
    static NEXT_FRAME_WAITERS: RefCell<WaiterList> = RefCell::new(WaiterList::default());
    static IMAGE_WAITERS: RefCell<WaiterList> = RefCell::new(WaiterList::default());
    static FRAME_WAITERS: RefCell<WaiterList> = RefCell::new(WaiterList::default());
    /// Image-lane units waiting for budget (`ImageQueued` guards).
    static IMAGES_QUEUED: Cell<usize> = const { Cell::new(0) };
    /// Frame-lane work charged in the current frame (ms).
    static FRAMES_SPENT_MS: Cell<f64> = const { Cell::new(0.0) };
}

/// Actor-frame work that still runs each frame while images are queued, so
/// the actors of a new map (and a halo of prefetched tiles) do not wait for
/// every image before the first frame of theirs.
const FRAMES_SHARE_MS: f64 = 3.0;

/// Whether frame-lane work must wait for queued image work now.
fn frames_behind_images() -> bool {
    IMAGES_QUEUED.with(Cell::get) > 0 && FRAMES_SPENT_MS.with(Cell::get) >= FRAMES_SHARE_MS
}

/// Units woken when a frame starts. More than one, so a waker whose task
/// has gone away does not leave a whole frame's budget unused.
const WOKEN_PER_FRAME: usize = 2;

/// Which queue a unit of budgeted work waits in (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lane {
    Images,
    Frames,
}

/// Counts one image-lane unit as queued for as long as it waits (also when
/// its future is dropped while waiting).
struct ImageQueued;

impl ImageQueued {
    fn new() -> Self {
        IMAGES_QUEUED.with(|count| count.set(count.get() + 1));
        Self
    }
}

impl Drop for ImageQueued {
    fn drop(&mut self) {
        IMAGES_QUEUED.with(|count| count.set(count.get().saturating_sub(1)));
    }
}

pub(crate) fn now_ms() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |performance| performance.now())
}

/// Bevy `First` system: a new rendered frame restores the budget and wakes
/// the first waiting units (and every `yield_frame` caller).
pub fn begin_frame() {
    BUDGET.with(|budget| budget.borrow_mut().begin_frame());
    FRAMES_SPENT_MS.with(|spent| spent.set(0.0));
    for _ in 0..WOKEN_PER_FRAME {
        wake_next();
    }
    NEXT_FRAME_WAITERS.with(|waiters| {
        waiters.borrow_mut().wake_all();
    });
}

/// Wake the oldest waiting unit: frame work first while it is under its
/// share of this frame, then image work, then frame work when no image work
/// is queued.
fn wake_next() {
    if FRAMES_SPENT_MS.with(Cell::get) < FRAMES_SHARE_MS
        && FRAME_WAITERS.with(|waiters| waiters.borrow_mut().wake_one())
    {
        return;
    }
    if IMAGE_WAITERS.with(|waiters| waiters.borrow_mut().wake_one()) {
        return;
    }
    if !frames_behind_images() {
        FRAME_WAITERS.with(|waiters| waiters.borrow_mut().wake_one());
    }
}

fn state() -> (bool, u64) {
    BUDGET.with(|budget| {
        let budget = budget.borrow();
        (budget.has_room(), budget.generation())
    })
}

/// Timer sleep used strictly for network retry backoffs (hundreds of ms),
/// never for frame or lock polling.
pub(super) async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

struct NextFrame {
    observed_generation: u64,
}

impl Future for NextFrame {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if state().1 != self.observed_generation {
            return Poll::Ready(());
        }
        NEXT_FRAME_WAITERS.with(|waiters| {
            waiters.borrow_mut().push(cx.waker().clone());
        });
        Poll::Pending
    }
}

/// Suspend until the next rendered Bevy frame begins (zero polling timers).
pub(super) async fn yield_frame() {
    let (_, generation) = state();
    NextFrame {
        observed_generation: generation,
    }
    .await;
}

/// Queued in a lane until woken (`wake_next`). A unit that was woken but
/// found the budget taken queues again at the front, keeping its turn. A
/// unit dropped while queued (its load was cancelled) leaves the queue, so
/// a wake is never spent on it.
struct Turn {
    lane: Lane,
    again: bool,
    queued: Option<std::task::Waker>,
    owned: bool,
}

impl Turn {
    fn waiters(&self) -> &'static std::thread::LocalKey<RefCell<WaiterList>> {
        match self.lane {
            Lane::Images => &IMAGE_WAITERS,
            Lane::Frames => &FRAME_WAITERS,
        }
    }
}

impl Future for Turn {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.queued.is_some() {
            return Poll::Ready(());
        }
        let waker = cx.waker().clone();
        let again = self.again;
        let owned = self.waiters().with(|waiters| {
            let mut waiters = waiters.borrow_mut();
            if again {
                waiters.push_front(waker.clone())
            } else {
                waiters.push_back(waker.clone())
            }
        });
        // Only the turn that queued the task takes it out again on drop: a
        // second wait of the same task shares that place in the queue.
        self.owned = owned;
        self.queued = Some(waker);
        Poll::Pending
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(waker) = self.queued.take().filter(|_| self.owned) {
            self.waiters().with(|waiters| waiters.borrow_mut().remove(&waker));
        }
    }
}

/// Wait until the current frame has budget left for one unit of `lane`
/// work: frame work also waits while image work is queued.
pub(super) async fn reserve(lane: Lane) {
    let _queued = (lane == Lane::Images).then(ImageQueued::new);
    let mut again = false;
    loop {
        let (room, _) = state();
        let behind_images = lane == Lane::Frames && frames_behind_images();
        if room && !behind_images {
            return;
        }
        Turn { lane, again, queued: None, owned: false }.await;
        again = true;
    }
}

/// Run one unit of actor-frame work and charge its time to the current frame.
pub(super) async fn run<T>(work: impl FnOnce() -> T) -> T {
    run_in(Lane::Frames, work).await
}

/// Run one unit of `lane` work and charge its time to the current frame,
/// then hand any budget left to the next waiting unit.
pub(super) async fn run_in<T>(lane: Lane, work: impl FnOnce() -> T) -> T {
    reserve(lane).await;
    let started = now_ms();
    let result = work();
    let elapsed = now_ms() - started;
    if lane == Lane::Frames && elapsed.is_finite() && elapsed > 0.0 {
        FRAMES_SPENT_MS.with(|spent| spent.set(spent.get() + elapsed));
    }
    let room = BUDGET.with(|budget| {
        let mut budget = budget.borrow_mut();
        budget.charge(elapsed);
        budget.has_room()
    });
    if room {
        wake_next();
    }
    result
}
