//! Main-thread glue for `package_assets::build_budget` in the browser.
//!
//! Asset-reader futures run on the page's only thread. Before each unit of
//! decode/unpack work a future awaits `reserve`; when this frame's budget is
//! spent, or a more urgent unit waits, it queues its `Waker` and suspends
//! (zero polling timers).
//!
//! Waiting units are woken one at a time: a few when a frame starts
//! (`begin_frame`), and the next whenever a unit finishes with budget left.
//! Waking every waiter each frame polled thousands of actor-frame tasks per
//! frame on a busy map only for all but a few to queue again.
//!
//! Who goes next is `package_assets::stream::turns`: map and UI images
//! ([`Lane::Images`]) share the front with the actor frames an on-screen
//! actor cannot be drawn without; then the rest of what on-screen actors
//! play; prefetched frames last (docs/desktop-smoothness.md, 换地图).
//! Actor-frame work ([`Lane::Frames`]) is ranked by the URL of the load it
//! runs in ([`for_load`]), which the renderer's wants name every frame
//! ([`set_wanted`]).
//!
//! Work also stops before it would make a rendered frame longer than 50 ms
//! (`package_assets::stream::deadline`). What a load does between its units
//! (finding its files, copying cells out of a pack) counts against the
//! frame's budget too ([`ForLoad`]).

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll};

use crate::package_assets::build_budget::{
    FrameBudget, WASM_FRAME_BUDGET_MS, WASM_INITIAL_MAP_BUDGET_MS,
};
use crate::package_assets::stream::turns::{Class, Room, Ticket, Turns};
use crate::package_assets::stream::waiters::WaiterList;
use crate::package_assets::wants::Wanted;

pub(crate) use super::frame_clock::now_ms;
use super::frame_clock::{self, UnbudgetedTime};

thread_local! {
    static BUDGET: RefCell<FrameBudget> = const { RefCell::new(FrameBudget::new(WASM_FRAME_BUDGET_MS)) };
    /// `yield_frame` callers: all woken when a frame starts.
    static NEXT_FRAME_WAITERS: RefCell<WaiterList> = RefCell::new(WaiterList::default());
    static TURNS: RefCell<Turns> = RefCell::new(Turns::default());
    /// The renderer's wants are empty (nearly every frame of ordinary play).
    static NOTHING_WANTED: Cell<bool> = const { Cell::new(true) };
    /// The load whose future is being polled (`for_load`).
    static CURRENT_LOAD: RefCell<Option<Rc<Load>>> = const { RefCell::new(None) };
}

/// Units woken when a frame starts. More than one, so a waker whose task
/// has gone away does not leave a whole frame's budget unused.
const WOKEN_PER_FRAME: usize = 2;

/// How far the frames on-screen actors cannot be drawn without may overdraw
/// the frame's budget (`Room::NowOnly`).
const NOW_EXTRA_MS: f64 = 4.0;

/// What a unit of budgeted work is for (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lane {
    /// Map and UI images, and everything they wait for.
    Images,
    /// Actor frames and sheets, ranked by the current load's URL. Outside
    /// such a load (lists, pack tables, image files) the same as `Images`.
    Frames,
    /// Nothing on screen waits for it.
    Background,
}

/// One asset load: its age in the queue and, for an actor frame or sheet,
/// the URL the renderer wants it by.
struct Load {
    url: Option<Arc<str>>,
    age: u64,
}

impl Drop for Load {
    fn drop(&mut self) {
        if let Some(url) = &self.url {
            TURNS.with(|turns| turns.borrow_mut().unfollow(url));
        }
    }
}

struct ForLoad<F> {
    load: Rc<Load>,
    inner: Pin<Box<F>>,
}

impl<F: Future> Future for ForLoad<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        let outer = CURRENT_LOAD.with(|current| current.borrow_mut().replace(Rc::clone(&self.load)));
        if let Some(own) = frame_clock::own_work_ms() {
            TURNS.with(|turns| turns.borrow_mut().set_own(own));
        }
        let time = UnbudgetedTime::start();
        let polled = self.inner.as_mut().poll(cx);
        charge(time.ms());
        CURRENT_LOAD.with(|current| *current.borrow_mut() = outer);
        polled
    }
}

/// Run `future` as the load of `url`. The `Lane::Frames` work of an actor
/// frame or sheet is as urgent as the renderer wants that URL; every other
/// load is an image.
pub(super) async fn for_load<F: Future>(url: &str, future: F) -> F::Output {
    let age = TURNS.with(|turns| turns.borrow_mut().load_age());
    let actor = url.starts_with("xlqy://generated/") || url.starts_with("xlqy://sheet/");
    let load = Rc::new(Load { url: actor.then(|| url.into()), age });
    ForLoad { load, inner: Box::pin(future) }.await
}

fn current_load() -> Option<Rc<Load>> {
    CURRENT_LOAD.with(|current| current.borrow().clone())
}

/// The URL of the actor load being polled.
pub(super) fn current_url() -> Option<Arc<str>> {
    current_load().and_then(|load| load.url.clone())
}

/// The current load waits for a sheet that the load of `leader` decodes:
/// that load is then at least as urgent. Ends with the current load.
pub(super) fn wait_behind(leader: &Arc<str>) {
    if let Some(url) = current_url() {
        TURNS.with(|turns| turns.borrow_mut().follow(&url, leader));
    }
}

/// The load being polled produced `bytes` of pixels for the next upload.
pub(super) fn finished(bytes: usize) {
    let url = current_url();
    TURNS.with(|turns| turns.borrow_mut().finished(url.as_deref(), bytes));
}

/// The URLs on-screen actors want this frame and do not have yet.
pub(crate) fn set_wanted(wanted: Wanted) {
    if NOTHING_WANTED.with(|nothing| nothing.replace(wanted.is_empty())) && wanted.is_empty() {
        return;
    }
    TURNS.with(|turns| turns.borrow_mut().set_wanted(wanted));
}

/// Bevy `First` system: a new rendered frame restores the budget and wakes
/// the first waiting units (and every `yield_frame` caller).
pub fn begin_frame() {
    frame_clock::begin_frame();
    let limit = if crate::runtime::asset_loading::is_viewport_map_ready() {
        WASM_FRAME_BUDGET_MS
    } else {
        WASM_INITIAL_MAP_BUDGET_MS
    };
    BUDGET.with(|budget| {
        let mut budget = budget.borrow_mut();
        budget.set_limit_ms(limit);
        budget.begin_frame();
    });
    TURNS.with(|turns| turns.borrow_mut().begin_frame());
    for _ in 0..WOKEN_PER_FRAME {
        wake_next();
    }
    NEXT_FRAME_WAITERS.with(|waiters| {
        waiters.borrow_mut().wake_all();
    });
}

/// Wake the waiting unit whose turn it is.
fn wake_next() {
    let room = room();
    if let Some(waker) = TURNS.with(|turns| turns.borrow_mut().wake_next(room)) {
        waker.wake();
    }
}

fn generation() -> u64 {
    BUDGET.with(|budget| budget.borrow().generation())
}

/// `ms` of the rendered frame went to asset work.
fn charge(ms: f64) {
    BUDGET.with(|budget| budget.borrow_mut().charge(ms));
    TURNS.with(|turns| turns.borrow_mut().spend(ms));
    frame_clock::charged(ms);
}

fn room() -> Room {
    TURNS.with(|turns| turns.borrow_mut().set_elapsed(frame_clock::elapsed_ms()));
    BUDGET.with(|budget| {
        let budget = budget.borrow();
        if budget.has_room() {
            Room::Any
        } else if budget.has_room_beyond(NOW_EXTRA_MS) {
            Room::NowOnly
        } else {
            Room::None
        }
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
        if generation() != self.observed_generation {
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
    NextFrame {
        observed_generation: generation(),
    }
    .await;
}

/// Resolves to the unit's class once it may run now. A unit dropped while
/// waiting (its load was cancelled) leaves the queue, and hands on a turn it
/// was already given.
struct Reserve {
    lane: Lane,
    ticket: Option<Ticket>,
}

impl Reserve {
    fn enter(&self, turns: &mut Turns) -> Ticket {
        let load = current_load();
        let age = load.as_ref().map_or_else(|| turns.load_age(), |load| load.age);
        let url = load.and_then(|load| load.url.clone());
        match self.lane {
            Lane::Images => turns.enter(true, None, age),
            Lane::Frames => turns.enter(url.is_none(), url, age),
            Lane::Background => turns.enter(false, None, age),
        }
    }
}

impl Future for Reserve {
    type Output = Class;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Class> {
        let room = room();
        let class = TURNS.with(|turns| {
            let mut turns = turns.borrow_mut();
            let ticket = self.ticket.unwrap_or_else(|| self.enter(&mut turns));
            self.ticket = Some(ticket);
            if turns.may_run(ticket, room) {
                return turns.leave(ticket);
            }
            turns.queue(ticket, cx.waker().clone());
            None
        });
        if let Some(class) = class {
            self.ticket = None;
            return Poll::Ready(class);
        }
        // The budget may be for a more urgent unit: make sure one is awake.
        wake_next();
        Poll::Pending
    }
}

impl Drop for Reserve {
    fn drop(&mut self) {
        let Some(ticket) = self.ticket.take() else {
            return;
        };
        let woken = TURNS.with(|turns| {
            let mut turns = turns.borrow_mut();
            let woken = !turns.is_queued(ticket);
            turns.leave(ticket);
            woken
        });
        if woken {
            wake_next();
        }
    }
}

/// Run one unit of actor-frame work and charge its time to the current frame.
pub(super) async fn run<T>(work: impl FnOnce() -> T) -> T {
    run_in(Lane::Frames, work).await
}

/// Run one unit of `lane` work and charge its time to the current frame,
/// then hand any budget left to the next waiting unit.
pub(super) async fn run_in<T>(lane: Lane, work: impl FnOnce() -> T) -> T {
    run_for(lane, |_left_ms| work()).await
}

/// `run_in` for work that can stop anywhere: it gets the time left for it in
/// the rendered frame.
pub(super) async fn run_for<T>(lane: Lane, work: impl FnOnce(f64) -> T) -> T {
    let class = Reserve { lane, ticket: None }.await;
    let left_ms = TURNS.with(|turns| turns.borrow().left_ms(class));
    let started = now_ms();
    let result = work(left_ms);
    let elapsed = now_ms() - started;
    TURNS.with(|turns| turns.borrow_mut().charge(class, elapsed));
    charge(elapsed);
    wake_next();
    result
}
