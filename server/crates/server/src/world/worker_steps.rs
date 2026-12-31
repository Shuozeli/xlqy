//! An event that needs heavy computing: step one asks a worker, step two
//! goes on with the result (docs/design/xlqy-3.0-fix-list.md, "The game
//! thread is an event loop").
//!
//! Step two runs on the game thread, later, as a step of its own. By then
//! the game has moved on: it has to read it again and check that the result
//! still fits. Each asker has one open question, the newest; asking again
//! drops the older one. A failed, late or refused job has a result too.

use std::any::Any;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{mpsc, Notify};

use super::worker_report::WorkerReport;
use super::{SharedWorld, World};
use crate::workers::{guarded, NotReady, WorkerPool, WorkerRules};

/// Who asked, and about what.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Asker {
    /// The way of a character that walks by itself.
    Walk(String),
    /// Whether a character's next swing reaches its target from here.
    Swing(String),
    /// The way of a monster or companion.
    Npc { map: String, id: String },
    /// Whether what a player wrote is kept (`crate::feedback`).
    Feedback(String),
    /// A way a client asked for, by the client's own number: it may have
    /// several questions open.
    Client { name: String, request: u64 },
}

type AnyResult = Result<Box<dyn Any + Send>, NotReady>;
type StepTwo = Box<dyn FnOnce(&mut World, AnyResult) + Send>;

struct Open {
    number: u64,
    /// What the asker calls this question, to know it again.
    tag: u64,
    asked_at: Instant,
    /// Cleared when nobody waits for it any more, so no worker starts it.
    wanted: Arc<AtomicBool>,
    then: StepTwo,
}

struct Answer {
    asker: Asker,
    number: u64,
    /// How long the job stood in the queue.
    queued: Duration,
    result: AnyResult,
}

enum Engine {
    /// Started with the first job, so worlds that never ask have no threads.
    #[cfg_attr(test, allow(dead_code))]
    Idle,
    Threads(WorkerPool),
    /// Unit tests: the answer is there at once, so step two follows step one.
    #[cfg(test)]
    AtOnce,
    /// Tests of what happens in between: nothing is answered until the test
    /// says so.
    #[cfg(test)]
    Held(Vec<HeldJob>),
}

#[cfg(test)]
struct HeldJob {
    asker: Asker,
    number: u64,
    run: Box<dyn FnOnce() -> AnyResult + Send>,
}

/// The world's open questions to the workers.
pub(crate) struct Workers {
    engine: Engine,
    rules: WorkerRules,
    open: HashMap<Asker, Open>,
    last_number: u64,
    report: WorkerReport,
    answered: mpsc::UnboundedSender<Answer>,
    answers: mpsc::UnboundedReceiver<Answer>,
    ready: Arc<Notify>,
}

impl Default for Workers {
    fn default() -> Self {
        let (answered, answers) = mpsc::unbounded_channel();
        Self {
            #[cfg(test)]
            engine: Engine::AtOnce,
            #[cfg(not(test))]
            engine: Engine::Idle,
            rules: WorkerRules::default(),
            open: HashMap::new(),
            last_number: 0,
            report: WorkerReport::default(),
            answered,
            answers,
            ready: Arc::default(),
        }
    }
}

impl Workers {
    pub(crate) fn start(rules: WorkerRules) -> std::io::Result<Self> {
        Ok(Self {
            engine: Engine::Threads(WorkerPool::start(&rules)?),
            rules,
            ..Self::default()
        })
    }

    /// Whether the client of `name` may ask for one more. What clients ask
    /// for never takes the room of the game's own questions.
    fn client_may_ask(&self, name: &str) -> bool {
        let (mut all, mut own) = (0, 0);
        for asker in self.open.keys() {
            if let Asker::Client { name: other, .. } = asker {
                all += 1;
                own += usize::from(other == name);
            }
        }
        all < self.rules.client_queue && own < self.rules.client_queue_per_player
    }

    /// The threads. `None` when the system gives no more of them.
    fn pool(&mut self) -> Option<WorkerPool> {
        if let Engine::Threads(pool) = &self.engine {
            return Some(pool.clone());
        }
        let pool = WorkerPool::start(&self.rules)
            .inspect_err(|error| tracing::error!(%error, "the worker threads did not start"))
            .ok()?;
        if matches!(self.engine, Engine::Idle) {
            self.engine = Engine::Threads(pool.clone());
        }
        Some(pool)
    }

    /// Whether `asker` still waits for the answer to its question `tag`.
    pub(crate) fn is_open(&self, asker: &Asker, tag: u64) -> bool {
        self.open.get(asker).is_some_and(|open| open.tag == tag)
    }

    pub(crate) fn open_count(&self) -> usize {
        self.open.len()
    }

    /// Hand the job over. An answer that is there already comes back.
    fn submit<T: Send + 'static>(
        &mut self,
        asker: &Asker,
        number: u64,
        wanted: &Arc<AtomicBool>,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Option<Result<T, NotReady>> {
        #[cfg(test)]
        match &mut self.engine {
            Engine::AtOnce => return Some(guarded(job)),
            Engine::Held(jobs) => {
                jobs.push(HeldJob {
                    asker: asker.clone(),
                    number,
                    run: Box::new(move || guarded(job).map(|value| Box::new(value) as _)),
                });
                return None;
            }
            Engine::Idle | Engine::Threads(_) => (),
        }
        let Some(pool) = self.pool() else {
            return Some(Err(NotReady::Refused));
        };
        let (asker, wanted) = (asker.clone(), Arc::clone(wanted));
        let (answered, ready) = (self.answered.clone(), Arc::clone(&self.ready));
        let asked_at = Instant::now();
        let accepted = pool.submit(move || {
            if !wanted.load(Ordering::Relaxed) {
                return;
            }
            let queued = asked_at.elapsed();
            let result = guarded(job).map(|value| Box::new(value) as _);
            let _ = answered.send(Answer {
                asker,
                number,
                queued,
                result,
            });
            ready.notify_one();
        });
        (!accepted).then_some(Err(NotReady::Refused))
    }
}

impl World {
    /// Step one: let a worker compute `job`; `then` is step two. When there
    /// is a result right away (the queue is full; or a unit test), it comes
    /// back together with `then`, for the caller to go on.
    pub(crate) fn ask_worker<T, Then>(
        &mut self,
        asker: Asker,
        tag: u64,
        job: impl FnOnce() -> T + Send + 'static,
        then: Then,
    ) -> Result<(), (Result<T, NotReady>, Then)>
    where
        T: Send + 'static,
        Then: FnOnce(&mut World, Result<T, NotReady>) + Send + 'static,
    {
        self.forget_worker(&asker);
        self.workers.last_number += 1;
        let number = self.workers.last_number;
        let wanted = Arc::new(AtomicBool::new(true));
        if let Asker::Client { name, .. } = &asker {
            if !self.workers.client_may_ask(name) {
                self.workers.report.clients_refused += 1;
                return Err((Err(NotReady::Refused), then));
            }
        }
        if let Some(result) = self.workers.submit(&asker, number, &wanted, job) {
            if matches!(result, Err(NotReady::Refused)) {
                self.workers.report.refused += 1;
                tracing::warn!(?asker, "the worker queue is full");
            }
            return Err((result, then));
        }
        let then: StepTwo = Box::new(move |world, result| {
            let result = result.map(|value| {
                *value
                    .downcast::<T>()
                    .expect("a worker returns what its job computes")
            });
            then(world, result);
        });
        self.workers.open.insert(
            asker,
            Open {
                number,
                tag,
                asked_at: Instant::now(),
                wanted,
                then,
            },
        );
        if self.debug_simulation {
            self.debug_world_tick_phase.work_started();
        }
        Ok(())
    }

    fn take_open_question(&mut self, asker: &Asker) -> Option<Open> {
        let open = self.workers.open.remove(asker)?;
        open.wanted.store(false, Ordering::Relaxed);
        Some(open)
    }

    fn worker_question_closed(&mut self) {
        if self.debug_simulation {
            self.debug_world_tick_phase.work_finished();
        }
    }

    /// `asker` has no use for the answer any more.
    pub(crate) fn forget_worker(&mut self, asker: &Asker) {
        if self.take_open_question(asker).is_some() {
            self.worker_question_closed();
        }
    }

    /// Step two of everything the workers have finished.
    pub(crate) fn use_worker_answers(&mut self) {
        while let Ok(answer) = self.workers.answers.try_recv() {
            self.workers
                .report
                .answered(answer.queued, answer.result.is_err());
            let current = self
                .workers
                .open
                .get(&answer.asker)
                .is_some_and(|open| open.number == answer.number);
            if !current {
                continue;
            }
            if let Some(open) = self.take_open_question(&answer.asker) {
                (open.then)(self, answer.result);
                self.worker_question_closed();
            }
        }
    }

    /// Whoever has waited too long goes on without a result.
    pub(crate) fn give_up_late_workers(&mut self) {
        let limit = self.workers.rules.give_up_after;
        let late: Vec<Asker> = self
            .workers
            .open
            .iter()
            .filter(|(_, open)| open.asked_at.elapsed() >= limit)
            .map(|(asker, _)| asker.clone())
            .collect();
        self.workers.report.late += late.len();
        self.workers.report.log_when_due();
        for asker in late {
            tracing::warn!(?asker, "a worker did not answer in time");
            if let Some(open) = self.take_open_question(&asker) {
                (open.then)(self, Err(NotReady::Late));
                self.worker_question_closed();
            }
        }
    }
}

/// Use each answer as soon as it is there. Runs until dropped.
pub(super) async fn answer_loop(world: SharedWorld) {
    let ready = Arc::clone(&world.lease().await.workers.ready);
    loop {
        ready.notified().await;
        world.lease().await.use_worker_answers();
    }
}

/// The controlled debug clock replays frames faster than any worker answers;
/// there the next frame waits for the answers, so that a replay is the same
/// every time.
pub(super) async fn wait_for_answers(world: &SharedWorld) {
    while world.lease().await.workers.open_count() > 0 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

#[cfg(test)]
impl World {
    /// From now on no question is answered until the test says so.
    pub(crate) fn hold_workers(&mut self) {
        self.workers.engine = Engine::Held(Vec::new());
        for map in self.maps.values_mut() {
            map.hold_route_wishes = true;
        }
    }

    /// Let real threads answer.
    pub(crate) fn use_worker_threads(&mut self, rules: WorkerRules) {
        self.workers = Workers::start(rules).unwrap();
        for map in self.maps.values_mut() {
            map.hold_route_wishes = true;
        }
    }

    pub(crate) fn held_jobs(&self) -> usize {
        match &self.workers.engine {
            Engine::Held(jobs) => jobs.len(),
            _ => 0,
        }
    }

    /// Finish every held job; with `instead`, each ends that way.
    pub(crate) fn finish_held_jobs(&mut self, instead: Option<NotReady>) {
        let Engine::Held(jobs) = &mut self.workers.engine else {
            panic!("hold_workers() first");
        };
        for job in std::mem::take(jobs) {
            let result = match instead {
                Some(reason) => Err(reason),
                None => (job.run)(),
            };
            let _ = self.workers.answered.send(Answer {
                asker: job.asker,
                number: job.number,
                queued: Duration::ZERO,
                result,
            });
        }
        self.use_worker_answers();
    }
}

#[cfg(test)]
#[path = "worker_steps_tests.rs"]
mod tests;
