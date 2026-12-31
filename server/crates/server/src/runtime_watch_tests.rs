//! The server does not go on serving a world that stands still.

use super::*;
use crate::game_thread::GameHandle;

fn serving(world_stopped: tokio::sync::oneshot::Receiver<()>) -> WhileTheGameWorks {
    let directory = std::env::temp_dir().join(format!("xlqy3-watch-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    let storage_url = format!("sqlite://{}", directory.join("save.sqlite3").display());
    crate::db::init_schema(&storage_url).unwrap();
    let world = world::share(world::World::new(
        Default::default(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    ));
    let rules = storage_snapshot::SavingRules::default();
    WhileTheGameWorks {
        saves: storage_snapshot::SnapshotSink::start(storage_url, &rules),
        world_stopped,
        world,
        game: GameHandle::current(),
        stop_limit: Duration::from_secs(1),
    }
}

#[tokio::test]
async fn a_world_tick_that_panics_stops_the_server() {
    // Arrange
    let tick = async { panic!("on purpose") };
    let (task, world_stopped) = spawn_watched(&GameHandle::current(), tick);
    let saving = serving(world_stopped);
    let world = saving.world.clone();

    // Act: the listener itself would go on for good.
    let serving = saving.serve(std::future::pending());
    let served = tokio::time::timeout(Duration::from_secs(20), serving).await;

    // Assert
    assert!(task.await.unwrap_err().is_panic());
    let error = served.expect("it stops").unwrap_err();
    assert!(error.to_string().contains("world tick"), "{error}");
    assert!(world.open().restarting, "nobody else gets in");
}

#[tokio::test]
async fn a_running_world_lets_the_listener_decide() {
    // Arrange
    let (task, world_stopped) = spawn_watched(&GameHandle::current(), std::future::pending());

    // Act
    let served = serving(world_stopped).serve(async { Ok(()) }).await;

    // Assert
    assert!(served.is_ok());
    task.abort();
}
