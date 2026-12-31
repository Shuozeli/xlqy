use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use xlqy3_shared::models::PlayerState;

use super::batch::SnapshotBatch;
use super::saver::Storage;
use super::{CharacterRows, GameSaves, SavingRules, SnapshotCommand, SnapshotSink};

pub(super) fn rules() -> SavingRules {
    SavingRules::default()
}

pub(super) fn rows(name: &str, revision_hint: i64, gold: u64) -> CharacterRows {
    CharacterRows {
        account: "account-a".to_owned(),
        revision_hint,
        player: PlayerState {
            name: name.to_owned(),
            gold,
            ..PlayerState::default()
        },
        v3_record: None,
        steps: Vec::new(),
    }
}

pub(super) fn storage() -> (std::path::PathBuf, String) {
    let directory = std::env::temp_dir().join(format!("xlqy3-sink-test-{}", uuid::Uuid::new_v4()));
    let url = format!("sqlite://{}", directory.join("save.sqlite3").display());
    (directory, url)
}

pub(super) fn stored_gold(url: &str, name: &str) -> Option<u64> {
    let stored = crate::db::load_player(url, "account-a", name).unwrap();
    stored.map(|player| player.gold)
}

fn batch(commands: Vec<SnapshotCommand>) -> SnapshotBatch {
    let mut batch = SnapshotBatch::default();
    for command in commands {
        batch.absorb(command, &mut Vec::new());
    }
    batch
}

#[test]
fn a_batch_keeps_the_newest_save_of_a_character() {
    // Arrange: revision 10 also arrives late.
    let saves = [(10, 1), (11, 99), (10, 2)];
    let saves = saves.map(|(revision, gold)| rows("甲", revision, gold));

    // Act
    let batch = batch(
        saves
            .map(|rows| SnapshotCommand::Characters(vec![rows]))
            .into(),
    );

    // Assert
    let kept = batch.characters.values().map(|rows| rows.player.gold);
    assert_eq!(kept.collect::<Vec<_>>(), [99]);
}

#[tokio::test]
async fn one_character_that_cannot_be_written_keeps_everybody_from_being_saved() {
    // Arrange: storage refuses 乙, who has nothing to do with 甲.
    let (directory, url) = storage();
    let saves = GameSaves::new(SnapshotSink::start(url.clone(), &rules()));
    saves.save_characters(vec![rows("甲", 0, 100), rows("乙", 0, 0)]);
    saves.saved().await.unwrap();
    let storage = rusqlite::Connection::open(directory.join("save.sqlite3")).unwrap();
    storage
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE UPDATE ON characters WHEN new.name = '乙'
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();

    // Act
    saves.begin_turn();
    saves.save_characters(vec![rows("甲", 1, 40)]);
    saves.save_characters(vec![rows("乙", 1, 60)]);
    saves.end_turn();
    let saved = saves.saved().await;
    storage.execute_batch("DROP TRIGGER refuse;").unwrap();
    saves.save_characters(vec![rows("甲", 2, 41)]);
    let later = saves.saved().await;

    // Assert: storage stays at the last good save, also when it would work
    // again, and the log says who and what.
    assert!(saved.is_err() && later.is_err());
    assert_eq!(
        (stored_gold(&url, "甲"), stored_gold(&url, "乙")),
        (Some(100), Some(0))
    );
    let reason = saves.sink().failed().unwrap();
    assert!(
        reason.contains("乙") && reason.contains("refused"),
        "{reason}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn a_save_queued_before_a_rename_does_not_bring_the_old_name_back() {
    // Arrange
    let (directory, url) = storage();
    let sink = GameSaves::new(SnapshotSink::start(url.clone(), &rules()));
    sink.save_characters(vec![rows("甲", 0, 1), rows("乙", 0, 2)]);
    sink.saved().await.unwrap();

    // Act: 甲 becomes 丙 and then 丁, and 乙 takes the free name 甲.
    sink.save_characters(vec![rows("甲", 1, 10)]);
    sink.save_renamed_character("account-a", "甲", vec![rows("丙", 2, 11)]);
    sink.save_renamed_character("account-a", "丙", vec![rows("丁", 3, 12)]);
    sink.save_renamed_character("account-a", "乙", vec![rows("甲", 1, 20)]);
    sink.saved().await.unwrap();

    // Assert
    let stored = ["甲", "乙", "丙", "丁"].map(|name| stored_gold(&url, name));
    assert_eq!(stored, [Some(20), None, None, Some(12)]);
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn a_restored_character_comes_back_with_the_save_that_asked_for_it() {
    // Arrange: 乙 is deleted.
    let (directory, url) = storage();
    let sink = GameSaves::new(SnapshotSink::start(url.clone(), &rules()));
    sink.save_characters(vec![rows("甲", 0, 1), rows("乙", 0, 2)]);
    sink.saved().await.unwrap();
    crate::db::soft_delete_character(&url, "account-a", "乙", 1).unwrap();
    let while_deleted = stored_gold(&url, "乙");

    // Act
    sink.save_characters(vec![rows("甲", 1, 10)]);
    sink.restore_characters(vec!["乙".to_owned()]);
    sink.saved().await.unwrap();

    // Assert
    assert_eq!(while_deleted, None);
    assert_eq!(
        (stored_gold(&url, "甲"), stored_gold(&url, "乙")),
        (Some(10), Some(2))
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn empty_flush_waits_for_worker_ack_without_a_storage_connection() {
    // Arrange: an empty batch never opens storage, so even an unusable
    // (relative) storage URL acknowledges.
    let sink = SnapshotSink::start("sqlite:relative/flush-test.sqlite3".into(), &rules());

    // Act
    let result = sink.flush().await;

    // Assert
    assert!(result.is_ok(), "empty flush should acknowledge: {result:?}");
}

#[test]
fn snapshot_batch_keeps_only_latest_guild_registry() {
    let mut first = crate::guild::GuildRegistry::new();
    let mut founder = PlayerState {
        name: "掌门".into(),
        fame: 30,
        ..PlayerState::default()
    };
    first.create("测试帮", &mut founder).unwrap();
    let mut second = first.clone();
    second.guilds.get_mut("测试帮").unwrap().money = 99;

    let guilds = |revision_hint, registry| SnapshotCommand::GuildRegistry {
        revision_hint,
        registry,
    };
    let batch = batch(vec![guilds(10, first), guilds(11, second)]);
    let (revision, registry) = batch.guild_registry.as_ref().unwrap();
    assert_eq!(*revision, 11);
    assert_eq!(registry.guilds["测试帮"].money, 99);
}

#[tokio::test]
async fn nonblocking_sink_mirrors_latest_guild_registry_to_storage() {
    // Arrange
    let directory =
        std::env::temp_dir().join(format!("xlqy3-guild-sink-test-{}", uuid::Uuid::new_v4()));
    let storage_url = format!("sqlite://{}", directory.join("save.sqlite3").display());
    let mut first = crate::guild::GuildRegistry::new();
    let mut founder = PlayerState {
        name: "掌门".into(),
        fame: 30,
        ..PlayerState::default()
    };
    first.create("测试帮", &mut founder).unwrap();
    let mut latest = first.clone();
    latest.guilds.get_mut("测试帮").unwrap().money = 88_888;
    let sink = GameSaves::new(SnapshotSink::start(storage_url.clone(), &rules()));

    // Act
    sink.snapshot_guild_registry(0, &first);
    sink.snapshot_guild_registry(1, &latest);
    let flushed = sink.sink().flush().await;

    // Assert
    assert!(flushed.is_ok(), "{flushed:?}");
    let recovered = crate::db::load_guild_registry(&storage_url)
        .expect("background guild snapshot reached storage");
    assert_eq!(recovered.registry.guilds["测试帮"].money, 88_888);
    let _ = std::fs::remove_dir_all(&directory);
}

/// Storage that only counts its writes; each ends as `write` says.
struct Counted<F> {
    writes: Arc<AtomicUsize>,
    write: F,
}

impl<F: Fn() -> anyhow::Result<()> + Send + 'static> Storage for Counted<F> {
    fn write(&mut self, _: &SnapshotBatch) -> anyhow::Result<()> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        (self.write)()
    }

    fn rest(&mut self) {}
}

/// A saver whose every write ends as `write` says, and how many there were.
fn saver(
    rules: &SavingRules,
    write: impl Fn() -> anyhow::Result<()> + Send + 'static,
) -> (GameSaves, Arc<AtomicUsize>) {
    let writes = Arc::new(AtomicUsize::new(0));
    let storage = Counted {
        writes: Arc::clone(&writes),
        write,
    };
    let sink = SnapshotSink::start_with(Box::new(storage), rules);
    (GameSaves::new(sink), writes)
}

/// Save something twice, and say why it failed.
async fn save_twice(saves: &GameSaves) -> String {
    for revision in [1, 2] {
        saves.save_characters(vec![rows("甲", revision, 10)]);
        let saved = tokio::time::timeout(Duration::from_secs(5), saves.saved()).await;
        assert!(saved.expect("an answer").is_err(), "nothing was saved");
    }
    saves.sink().failed().expect("a reason").to_string()
}

#[tokio::test]
async fn the_first_failure_ends_saving() {
    // Arrange
    let (saves, writes) = saver(&rules(), || anyhow::bail!("the disk is full"));

    // Act
    let reason = save_twice(&saves).await;

    // Assert: it is not tried again.
    assert_eq!(reason, "the disk is full");
    assert_eq!(writes.load(Ordering::SeqCst), 1);
    assert!(saves.sink().finish().await.is_err());
}

#[tokio::test]
async fn a_writer_that_panics_is_a_failure() {
    // Arrange
    let (saves, writes) = saver(&rules(), || panic!("a broken writer"));

    // Act
    let reason = save_twice(&saves).await;

    // Assert
    assert!(reason.contains("broke off"), "{reason}");
    assert_eq!(writes.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_write_that_does_not_end_is_a_failure() {
    // Arrange
    let rules = SavingRules {
        write_limit: Duration::from_millis(50),
        ..rules()
    };
    let (saves, _) = saver(&rules, || {
        std::thread::sleep(Duration::from_secs(1));
        Ok(())
    });

    // Act
    let reason = save_twice(&saves).await;

    // Assert
    assert!(reason.contains("50 ms"), "{reason}");
}

#[tokio::test]
async fn a_save_without_an_account_or_a_name_fails_before_it_is_written() {
    let no_account = CharacterRows {
        account: " ".into(),
        ..rows("甲", 1, 10)
    };
    for (what, bad) in [("account", no_account), ("name", rows("", 1, 10))] {
        // Arrange
        let (saves, writes) = saver(&rules(), || Ok(()));

        // Act
        saves.save_characters(vec![bad]);
        let reason = saves.sink().failed().map(|reason| reason.to_string());
        let saved = saves.saved().await;

        // Assert: known at once, not when the saver gets to it.
        assert!(reason.is_some_and(|reason| reason.contains(what)));
        assert!(saved.is_err());
        assert_eq!(writes.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn a_stopping_server_writes_what_waits_and_that_is_no_failure() {
    // Arrange
    let (saves, writes) = saver(&rules(), || Ok(()));
    saves.save_characters(vec![rows("甲", 1, 10)]);

    // Act
    let finished = saves.sink().finish().await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Assert: the saver has ended, and nothing is wrong.
    assert!(finished.is_ok());
    assert_eq!(writes.load(Ordering::SeqCst), 1);
    assert_eq!(saves.sink().failed(), None);
}

#[test]
fn a_saver_that_is_cut_off_is_a_failure() {
    // Arrange
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (saves, _) = runtime.block_on(async { saver(&rules(), || Ok(())) });

    // Act: nobody asked it to end.
    drop(runtime);

    // Assert
    assert!(saves.sink().failed().is_some());
}

#[tokio::test]
async fn a_guild_that_cannot_be_written_keeps_the_money_for_it() {
    // Arrange: storage takes no guilds.
    let (directory, url) = storage();
    crate::db::init_schema(&url).unwrap();
    let connection = rusqlite::Connection::open(directory.join("save.sqlite3")).unwrap();
    connection
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE INSERT ON guild_registry
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();
    let saves = GameSaves::new(SnapshotSink::start(url.clone(), &rules()));

    // Act: 甲 founds a guild for money.
    saves.begin_turn();
    saves.save_characters(vec![rows("甲", 1, 10)]);
    saves.snapshot_guild_registry(1, &crate::guild::GuildRegistry::new());
    saves.end_turn();
    let founded = saves.saved().await;

    // Assert
    assert!(founded.is_err());
    assert_eq!(stored_gold(&url, "甲"), None);
    let reason = saves.sink().failed().unwrap();
    assert!(reason.contains("guilds"), "{reason}");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn storage_that_cannot_be_written_is_found_at_the_start() {
    // Arrange
    let (directory, url) = storage();
    crate::db::init_schema(&url).unwrap();
    let file = directory.join("save.sqlite3");
    let good = crate::db::check_writable(&url);
    let mut locked = std::fs::metadata(&file).unwrap().permissions();
    locked.set_readonly(true);
    std::fs::set_permissions(&file, locked).unwrap();

    // Act
    let read_only = crate::db::check_writable(&url);

    // Assert
    assert!(good.is_ok(), "{good:?}");
    assert!(read_only.is_err());
    let _ = std::fs::remove_dir_all(&directory);
}
