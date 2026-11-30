use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use tokio::sync::Notify;

#[derive(Debug, Default)]
struct Signals {
    /// A newer login asks the session to save and leave.
    request: Notify,
    /// The request is a server restart, not a newer login: no kick.
    restart: AtomicBool,
    /// The session did not leave in time: drop whatever it awaits and run
    /// its normal save/leave path now.
    force: Notify,
    /// The task that runs the session, aborted when even a forced release
    /// does not complete.
    task: Mutex<Option<tokio::task::AbortHandle>>,
}

/// One live session's "a newer login took over" signals.
///
/// Requests are stored as permits, so a session that is busy when the
/// takeover arrives still sees it on its next loop turn. Two handles compare
/// equal only when they are the same signal.
#[derive(Debug, Clone, Default)]
pub(crate) struct SessionTakeover(Arc<Signals>);

impl SessionTakeover {
    pub(crate) fn request(&self) {
        self.0.request.notify_one();
    }

    /// The server is restarting: save and leave without a kick, so the
    /// client reconnects quietly once the server is back.
    pub(crate) fn request_restart(&self) {
        self.0.restart.store(true, Ordering::Release);
        self.0.request.notify_one();
    }

    /// Whether the request to leave is a server restart.
    pub(crate) fn is_restart(&self) -> bool {
        self.0.restart.load(Ordering::Acquire)
    }

    /// Completes once a takeover was requested (cancel-safe).
    pub(crate) async fn requested(&self) {
        self.0.request.notified().await;
    }

    pub(crate) fn force(&self) {
        self.0.force.notify_one();
    }

    /// Completes once the release was forced (cancel-safe).
    pub(crate) async fn forced(&self) {
        self.0.force.notified().await;
    }

    /// Remember the task that owns this session.
    pub(crate) fn attach_task(&self, task: tokio::task::AbortHandle) {
        *self
            .0
            .task
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(task);
    }

    /// Abort the owning task, if one was attached.
    pub(crate) fn abort_task(&self) {
        let task = self
            .0
            .task
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(task) = task {
            task.abort();
        }
    }
}

impl PartialEq for SessionTakeover {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SessionTakeover {}
