//! The game thread (docs/design/xlqy-3.0-fix-list.md, section B).
//!
//! All main game logic runs on one thread: the world tick, every player's
//! session and every request that touches the world. Its tasks take turns
//! and only change at an `await`, so work that does not wait is never
//! interleaved with other game work.
//!
//! Slow work stays elsewhere: sockets on the network runtime, saves on the
//! storage writer thread, password checks and map building on the blocking
//! pool.

use std::future::Future;

use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio::task::{AbortHandle, JoinError, JoinHandle};

/// The name of the game thread, in logs and panics.
pub const NAME: &str = "game";

/// A command is one large async state machine; the default 2 MiB stack can
/// overflow while it is built.
const STACK_BYTES: usize = 16 * 1024 * 1024;

thread_local! {
    static ON_GAME_THREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static DEBUG_SCENE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Say this before anything that waits for input or output (a file, the
/// database, another thread): every player waits with the game thread. There
/// it is an error; hand the work to `runtime::storage_blocking` or a writer
/// thread and take the result as input.
pub(crate) fn may_block(what: &str) {
    if !ON_GAME_THREAD.get() {
        return;
    }
    if cfg!(any(test, feature = "test-world-harness")) {
        panic!("the game thread must not wait for {what}");
    }
    tracing::error!(what, "the game thread waits for input or output");
}

/// Say this before heavy computing, such as planning a route: like a wait, it
/// holds up every player. On the game thread it is an error; ask a worker
/// (`World::ask_worker`) and go on with its answer.
pub(crate) fn may_compute(what: &str) {
    if !ON_GAME_THREAD.get() || DEBUG_SCENE.get() {
        return;
    }
    if cfg!(any(test, feature = "test-world-harness")) {
        panic!("the game thread must not compute {what}");
    }
    tracing::error!(what, "the game thread does heavy computing");
}

/// The debug simulation builds a scene in one step; nobody plays meanwhile.
pub(crate) fn debug_scene<T>(build: impl FnOnce() -> T) -> T {
    let before = DEBUG_SCENE.replace(true);
    let built = build();
    DEBUG_SCENE.set(before);
    built
}

/// Sends work to the game thread. Cheap to clone.
#[derive(Debug, Clone)]
pub struct GameHandle(Handle);

impl GameHandle {
    /// Use the current runtime as the game thread: for tests, whose
    /// single-threaded runtime already plays that part.
    pub fn current() -> Self {
        Self(Handle::current())
    }

    /// Start `work` on the game thread.
    pub fn spawn<F>(&self, work: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.0.spawn(work)
    }

    /// Run `work` on the game thread and wait for its result. Dropping the
    /// returned future (a takeover aborts the connection's task) also stops
    /// the work.
    pub async fn run<F>(&self, work: F) -> Result<F::Output, JoinError>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        let task = self.spawn(work);
        let _stop = AbortOnDrop(task.abort_handle());
        task.await
    }
}

struct AbortOnDrop(AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The running game thread. Dropping it ends the thread and every task on it.
pub struct GameThread {
    handle: GameHandle,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl GameThread {
    pub fn start() -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            // Look for frames that are due and for new input after every
            // piece of work. By default that is every 61 pieces, and one busy
            // session then holds up the frames of the whole world.
            .event_interval(1)
            .build()?;
        let handle = GameHandle(runtime.handle().clone());
        let (stop, stopped) = oneshot::channel::<()>();
        let thread = std::thread::Builder::new()
            .name(NAME.into())
            .stack_size(STACK_BYTES)
            .spawn(move || {
                ON_GAME_THREAD.set(true);
                // Ends when the owner asks for it or is gone.
                let _ = runtime.block_on(stopped);
            })?;
        Ok(Self {
            handle,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    pub fn handle(&self) -> &GameHandle {
        &self.handle
    }
}

impl Drop for GameThread {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                tracing::error!("the game thread ended with a panic");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;

    fn thread_name() -> Option<String> {
        std::thread::current().name().map(str::to_owned)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn work_sent_from_many_threads_runs_on_the_one_game_thread() {
        // Arrange
        let game = GameThread::start().unwrap();

        // Act
        let mut callers = tokio::task::JoinSet::new();
        for _ in 0..32 {
            let handle = game.handle().clone();
            callers.spawn(async move {
                handle
                    .run(async {
                        tokio::task::yield_now().await;
                        (thread_name(), std::thread::current().id())
                    })
                    .await
                    .unwrap()
            });
        }
        let ran_on = callers.join_all().await;

        // Assert
        assert!(ran_on.iter().all(|(name, _)| name.as_deref() == Some(NAME)));
        assert!(ran_on.iter().all(|(_, id)| *id == ran_on[0].1));
    }

    #[tokio::test]
    async fn work_that_does_not_wait_is_never_interleaved() {
        // Arrange
        let game = GameThread::start().unwrap();
        let busy = Arc::new(AtomicBool::new(false));

        // Act
        let mut jobs = tokio::task::JoinSet::new();
        for _ in 0..16 {
            let (handle, busy) = (game.handle().clone(), Arc::clone(&busy));
            jobs.spawn(async move {
                handle
                    .run(async move {
                        let alone = !busy.swap(true, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(1));
                        busy.store(false, Ordering::SeqCst);
                        alone
                    })
                    .await
                    .unwrap()
            });
        }

        // Assert
        assert!(jobs.join_all().await.into_iter().all(|alone| alone));
    }

    #[tokio::test]
    async fn a_busy_piece_of_work_does_not_hold_up_a_due_timer() {
        // Arrange: work that is ready again at once, 2 ms a turn
        let game = GameThread::start().unwrap();
        let busy = game.handle().spawn(std::future::poll_fn(|context| {
            std::thread::sleep(Duration::from_millis(2));
            context.waker().wake_by_ref();
            std::task::Poll::<()>::Pending
        }));

        // Act
        let late = game
            .handle()
            .run(async {
                let due = tokio::time::Instant::now() + Duration::from_millis(20);
                tokio::time::sleep_until(due).await;
                due.elapsed()
            })
            .await
            .unwrap();
        busy.abort();

        // Assert: a few turns, not the 61 (122 ms) of tokio's default
        assert!(late < Duration::from_millis(60), "{late:?}");
    }

    #[tokio::test]
    async fn dropping_the_caller_stops_its_work() {
        // Arrange
        let game = GameThread::start().unwrap();
        let (ended, end) = oneshot::channel::<()>();
        let work = game.handle().run(async move {
            let _ended = ended;
            std::future::pending::<()>().await;
        });

        // Act
        let timed_out = tokio::time::timeout(Duration::from_millis(20), work).await;

        // Assert
        assert!(timed_out.is_err());
        let ended = tokio::time::timeout(Duration::from_secs(5), end).await;
        assert!(ended.is_ok(), "the work kept running");
    }

    #[tokio::test]
    async fn waiting_for_input_on_the_game_thread_is_refused() {
        // Arrange
        let game = GameThread::start().unwrap();
        may_block("a file: fine on this thread");

        // Act
        let refused = game.handle().run(async { may_block("a file") }).await;
        let elsewhere = game
            .handle()
            .run(crate::runtime::storage_blocking(|| {
                may_block("a file");
                Ok(7)
            }))
            .await;

        // Assert
        assert!(refused.is_err_and(|error| error.is_panic()));
        assert_eq!(elsewhere.unwrap().unwrap(), 7);
    }

    #[tokio::test]
    async fn a_panic_in_one_piece_of_work_leaves_the_thread_running() {
        // Arrange
        let game = GameThread::start().unwrap();

        // Act
        let failed = game.handle().run(async { panic!("one job failed") }).await;
        let next = game.handle().run(async { 7 }).await;

        // Assert
        assert!(failed.is_err_and(|error| error.is_panic()));
        assert_eq!(next.unwrap(), 7);
    }
}
