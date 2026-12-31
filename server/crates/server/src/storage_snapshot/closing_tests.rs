//! When the saver closes the save.

use std::time::Duration;

use super::tests::{rows, rules, storage, stored_gold};
use super::{GameSaves, SavingRules, SnapshotSink};

/// The log and its index beside the save, while a connection has them.
fn beside(directory: &std::path::Path) -> [bool; 2] {
    ["save.sqlite3-wal", "save.sqlite3-shm"].map(|name| directory.join(name).exists())
}

#[tokio::test]
async fn the_save_is_closed_when_nothing_is_saved_for_a_while() {
    // Arrange
    let rules = SavingRules {
        rest_after: Duration::from_millis(200),
        ..rules()
    };
    let (directory, url) = storage();
    let saves = GameSaves::new(SnapshotSink::start(url.clone(), &rules));
    saves.save_characters(vec![rows("甲", 0, 1)]);
    saves.saved().await.unwrap();
    let while_saving = beside(&directory);

    // Act
    tokio::time::sleep(Duration::from_secs(1)).await;
    let while_quiet = beside(&directory);
    saves.save_characters(vec![rows("甲", 1, 2)]);
    let later = saves.saved().await;

    // Assert
    assert_eq!((while_saving, while_quiet), ([true; 2], [false; 2]));
    assert!(later.is_ok());
    assert_eq!(stored_gold(&url, "甲"), Some(2));
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn a_stopping_server_leaves_the_save_closed_with_everything_in_it() {
    // Arrange
    let (directory, url) = storage();
    let saves = GameSaves::new(SnapshotSink::start(url.clone(), &rules()));
    for revision in 0..20 {
        saves.save_characters(vec![rows("甲", revision, revision as u64)]);
        saves.saved().await.unwrap();
    }
    saves.save_characters(vec![rows("甲", 20, 77)]);

    // Act
    let finished = saves.sink().finish().await;

    // Assert: at once, not some time later.
    assert_eq!(beside(&directory), [false; 2]);
    assert!(finished.is_ok());
    assert_eq!(stored_gold(&url, "甲"), Some(77));
    assert_eq!(saves.sink().failed(), None);
    let _ = std::fs::remove_dir_all(&directory);
}
