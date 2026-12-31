//! Threads for heavy computing (docs/design/xlqy-3.0-fix-list.md, F1).
//!
//! The game thread never does it. A job gets fixed shared data or a copy of
//! its input, knows nothing of the world and changes nothing; it returns a
//! result. The number of threads is fixed and the queue is limited: a job
//! that does not fit is refused at once instead of making everybody wait.
//!
//! How the game goes on with a result is `world/worker_steps.rs`.

mod rules;

use std::panic::{catch_unwind, AssertUnwindSafe};

use crossbeam_channel::{bounded, Sender};

pub(crate) use rules::WorkerRules;

type Job = Box<dyn FnOnce() + Send>;

/// Why a job has no result. It says nothing about what was asked: a route
/// that is not ready is not a missing route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotReady {
    /// The job panicked.
    Failed,
    /// It took longer than `give_up_after`.
    Late,
    /// The queue is full, or the client has asked too much.
    Refused,
}

/// Run a job; a panic in it is a result too.
pub(crate) fn guarded<T>(job: impl FnOnce() -> T) -> Result<T, NotReady> {
    catch_unwind(AssertUnwindSafe(job)).map_err(|_| {
        tracing::error!("a worker job panicked");
        NotReady::Failed
    })
}

/// The threads, with one queue in front of them all. Cheap to clone; they
/// end when the last handle is gone.
#[derive(Clone)]
pub(crate) struct WorkerPool {
    jobs: Sender<Job>,
}

impl WorkerPool {
    pub(crate) fn start(rules: &WorkerRules) -> std::io::Result<Self> {
        let (jobs, waiting) = bounded::<Job>(rules.queue);
        for number in 0..rules.threads {
            let waiting = waiting.clone();
            std::thread::Builder::new()
                .name(format!("worker-{number}"))
                .spawn(move || {
                    for job in waiting {
                        job();
                    }
                })?;
        }
        Ok(Self { jobs })
    }

    /// Hand `job` over. Never waits; `false` when the queue is full.
    pub(crate) fn submit(&self, job: impl FnOnce() + Send + 'static) -> bool {
        self.jobs
            .try_send(Box::new(move || {
                let _ = guarded(job);
            }))
            .is_ok()
    }
}

#[cfg(test)]
mod tests;
