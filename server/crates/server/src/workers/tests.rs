use super::*;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

fn pool(threads: usize, queue: usize) -> WorkerPool {
    WorkerPool::start(&WorkerRules {
        threads,
        queue,
        ..WorkerRules::default()
    })
    .unwrap()
}

const SOON: Duration = Duration::from_secs(10);

/// Keep one thread busy until the returned sender is gone.
fn block(pool: &WorkerPool) -> Sender<()> {
    let (go, wait) = channel::<()>();
    let (started, running) = channel::<()>();
    assert!(pool.submit(move || {
        started.send(()).unwrap();
        let _ = wait.recv();
    }));
    running.recv().unwrap();
    go
}

fn answer_of<T: Send + 'static>(
    pool: &WorkerPool,
    job: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (done, result) = channel();
    assert!(pool.submit(move || {
        let _ = done.send(job());
    }));
    result
}

#[test]
fn a_job_runs_on_a_worker_thread() {
    // Arrange
    let pool = pool(1, 1);

    // Act
    let name = answer_of(&pool, || std::thread::current().name().map(str::to_owned));

    // Assert
    assert_eq!(name.recv_timeout(SOON).unwrap(), Some("worker-0".into()));
}

#[test]
fn a_panic_is_a_result_and_the_thread_goes_on() {
    // Arrange
    let pool = pool(1, 2);

    // Act
    let failed = answer_of(&pool, || guarded(|| panic!("on purpose")) as Result<(), _>);
    assert!(pool.submit(|| panic!("on purpose")));
    let failed = failed.recv_timeout(SOON).unwrap();
    let next = answer_of(&pool, || 7).recv_timeout(SOON);

    // Assert
    assert_eq!((failed, next), (Err(NotReady::Failed), Ok(7)));
}

#[test]
fn a_full_queue_refuses_at_once() {
    // Arrange: one job runs, one waits.
    let pool = pool(1, 1);
    let go = block(&pool);
    assert!(pool.submit(|| ()));

    // Act
    let accepted = pool.submit(|| ());

    // Assert
    assert!(!accepted);
    drop(go);
}

#[test]
fn a_slow_job_holds_up_only_its_own_thread() {
    // Arrange
    let pool = pool(2, 8);
    let go = block(&pool);

    // Act
    let jobs = [0, 1, 2, 3].map(|number| answer_of(&pool, move || number));

    // Assert
    let finished = jobs.map(|job| job.recv_timeout(SOON).unwrap());
    assert_eq!(finished, [0, 1, 2, 3]);
    drop(go);
}
