use std::path::PathBuf;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use xlqy3_shared::models::PlayerState;

use super::SaveFile;
use crate::storage_snapshot::{CharacterRows, SnapshotBatch};

struct Fixture {
    folder: PathBuf,
    file: PathBuf,
    url: String,
}

impl Fixture {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("xlqy3-save-{}", uuid::Uuid::new_v4()));
        let file = folder.join("save.sqlite3");
        let url = format!("sqlite://{}", file.display());
        Self { folder, file, url }
    }

    fn save_file(&self) -> SaveFile {
        SaveFile::new(self.url.clone())
    }

    fn log_bytes(&self) -> Option<u64> {
        let log = self.folder.join("save.sqlite3-wal");
        std::fs::metadata(log).ok().map(|log| log.len())
    }

    /// The gold of both characters in a copy of the save alone, without what
    /// lies beside it.
    fn in_a_copy(&self) -> [u64; 2] {
        let copy = self.folder.join(format!("{}.copy", uuid::Uuid::new_v4()));
        std::fs::copy(&self.file, &copy).unwrap();
        gold_in(&copy)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// 甲 and 乙 are always saved together, with the same gold.
fn batch(revision: i64) -> SnapshotBatch {
    let rows = ["甲", "乙"].map(|name| {
        let rows = CharacterRows {
            account: "account-a".to_owned(),
            revision_hint: revision,
            player: PlayerState {
                name: name.to_owned(),
                gold: revision as u64,
                // About as much as a real character.
                guild_name: format!("{revision} ").repeat(4_000),
                ..PlayerState::default()
            },
            v3_record: None,
            steps: Vec::new(),
        };
        ((rows.account.clone(), name.to_owned()), rows)
    });
    SnapshotBatch {
        characters: rows.into(),
        ..Default::default()
    }
}

fn gold_in(file: &std::path::Path) -> [u64; 2] {
    let url = format!("sqlite://{}", file.display());
    ["甲", "乙"].map(|name| {
        let player = crate::db::load_player(&url, "account-a", name).unwrap();
        player.map_or(0, |player| player.gold)
    })
}

fn is_whole(file: &std::path::Path) -> bool {
    let connection = Connection::open(file).unwrap();
    let check: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    check == "ok"
}

#[test]
fn every_batch_is_in_the_save_itself_while_the_connection_stays() {
    // Arrange
    let fixture = Fixture::new();
    let mut save = fixture.save_file();

    for revision in 1..=20 {
        // Act
        save.write(&batch(revision)).unwrap();

        // Assert
        assert!(save.is_open());
        assert_eq!(fixture.log_bytes(), Some(0));
        assert_eq!(fixture.in_a_copy(), [revision as u64; 2]);
    }
    save.rest();
    assert_eq!(fixture.log_bytes(), None);
}

#[test]
fn what_other_connections_write_between_two_batches_stays() {
    // Arrange
    let fixture = Fixture::new();
    let mut save = fixture.save_file();
    save.write(&batch(1)).unwrap();

    for account in 0..5 {
        // Act: somebody registers.
        let account = format!("player{account}");
        let registered = crate::db::register_account(&fixture.url, &account, "geheim123");
        save.write(&batch(2)).unwrap();

        // Assert
        registered.unwrap().unwrap();
        assert!(crate::db::verify_account(&fixture.url, &account, "geheim123").unwrap());
    }
    assert!(is_whole(&fixture.file));
}

#[test]
fn a_reader_does_not_hold_up_a_batch() {
    // Arrange: somebody reads the save for long.
    let fixture = Fixture::new();
    let mut save = fixture.save_file();
    save.write(&batch(1)).unwrap();
    let reader = Connection::open(&fixture.file).unwrap();
    reader.execute_batch("BEGIN; SELECT name FROM characters;").unwrap();

    // Act
    let start = Instant::now();
    save.write(&batch(2)).unwrap();
    let took = start.elapsed();
    let during = gold_in(&fixture.file);
    reader.execute_batch("COMMIT").unwrap();
    save.write(&batch(3)).unwrap();

    // Assert: it is saved at once, and moved into the save when nobody reads.
    assert!(took < Duration::from_secs(2), "{took:?}");
    assert_eq!(during, [2; 2]);
    assert_eq!(fixture.log_bytes(), Some(0));
    assert_eq!(fixture.in_a_copy(), [3; 2]);
}

#[test]
fn a_save_put_in_the_place_of_the_old_one_is_written_to() {
    for moved in [true, false] {
        // Arrange: an older copy with the account of 丙 takes the place,
        // moved there or copied over the open file.
        let fixture = Fixture::new();
        let mut save = fixture.save_file();
        save.write(&batch(1)).unwrap();
        save.rest();
        crate::db::register_account(&fixture.url, "accountc", "geheim123").unwrap().unwrap();
        let other = fixture.folder.join("other.sqlite3");
        std::fs::copy(&fixture.file, &other).unwrap();
        for revision in 2..=30 {
            save.write(&batch(revision)).unwrap();
        }
        let old = fixture.folder.join("old.sqlite3");
        if moved {
            std::fs::rename(&fixture.file, &old).unwrap();
            std::fs::rename(&other, &fixture.file).unwrap();
        } else {
            std::fs::copy(&other, &fixture.file).unwrap();
        }

        // Act
        save.write(&batch(31)).unwrap();
        save.rest();

        // Assert
        assert_eq!(gold_in(&fixture.file), [31; 2], "moved: {moved}");
        assert!(crate::db::verify_account(&fixture.url, "accountc", "geheim123").unwrap());
        assert!(is_whole(&fixture.file));
        if moved {
            assert_eq!(gold_in(&old), [30; 2], "the old one is complete");
        }
    }
}

#[test]
fn a_save_of_a_newer_server_is_not_written_to() {
    // Arrange
    let fixture = Fixture::new();
    let mut save = fixture.save_file();
    save.write(&batch(1)).unwrap();
    let newer = Connection::open(&fixture.file).unwrap();
    newer.pragma_update(None, "user_version", 1_000).unwrap();

    // Act
    let written = save.write(&batch(2));

    // Assert
    let error = format!("{:#}", written.unwrap_err());
    assert!(error.contains("1000"), "{error}");
    let gold: String = newer
        .query_row("SELECT data FROM characters WHERE name = '甲'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert!(gold.contains("1 1 1 "), "the first batch is still there");
}

#[test]
fn a_batch_that_fails_leaves_nothing_and_no_connection() {
    // Arrange
    let fixture = Fixture::new();
    let mut save = fixture.save_file();
    save.write(&batch(1)).unwrap();
    let refusing = Connection::open(&fixture.file).unwrap();
    refusing
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE UPDATE ON characters WHEN new.name = '乙'
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();
    drop(refusing);

    // Act
    let written = save.write(&batch(2));

    // Assert
    assert!(written.is_err() && !save.is_open());
    assert_eq!(fixture.log_bytes(), None);
    assert_eq!(gold_in(&fixture.file), [1; 2]);
}

#[test]
fn copies_made_while_batches_are_written_are_whole() {
    // Arrange
    let fixture = Fixture::new();
    let mut save = fixture.save_file();
    save.write(&batch(1)).unwrap();
    let url = fixture.url.clone();

    // Act: the admin tool copies the save again and again.
    let copying = std::thread::spawn(move || {
        let copies = (0..8).map(|at| crate::db::backup::make(&url, at).unwrap());
        copies.collect::<Vec<_>>()
    });
    let mut revision = 1;
    while !copying.is_finished() {
        revision += 1;
        save.write(&batch(revision)).unwrap();
    }

    // Assert
    let gold: Vec<_> = copying.join().unwrap().iter().map(|copy| gold_in(copy)).collect();
    assert_eq!(gold.len(), 8);
    assert!(gold.iter().all(|[a, b]| a == b && *a > 0), "{gold:?}");
    assert!(gold.is_sorted(), "{gold:?}");
    assert_eq!(gold_in(&fixture.file), [revision as u64; 2]);
    assert!(is_whole(&fixture.file));
}

/// Written by the program that [`a_killed_server_loses_nothing_it_confirmed`]
/// kills: batches without end, each confirmed when it is saved.
#[cfg(unix)]
#[test]
#[ignore = "started by a_killed_server_loses_nothing_it_confirmed"]
fn write_until_killed() {
    use std::io::Write;
    let url = std::env::var("XLQY_TEST_SAVE").unwrap();
    let mut revision: i64 = std::env::var("XLQY_TEST_REVISION").unwrap().parse().unwrap();
    let mut save = SaveFile::new(url);
    loop {
        revision += 1;
        save.write(&batch(revision)).unwrap();
        // In one piece, so that a kill cannot leave half a number.
        let line = format!("saved {revision}\n");
        std::io::stderr().write_all(line.as_bytes()).unwrap();
        if revision % 7 == 0 {
            save.rest();
        }
    }
}

#[cfg(unix)]
#[test]
fn a_killed_server_loses_nothing_it_confirmed() {
    use std::io::{BufRead, BufReader};
    let rounds = std::env::var("XLQY_TEST_KILLS").map_or(12, |kills| kills.parse().unwrap());
    // Arrange
    let fixture = Fixture::new();
    fixture.save_file().write(&batch(1)).unwrap();
    let mut stored = 1;
    for round in 0..rounds {
        let mut server = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "db::save_file::tests::write_until_killed"])
            .args(["--ignored", "--nocapture"])
            .env("XLQY_TEST_SAVE", &fixture.url)
            .env("XLQY_TEST_REVISION", stored.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = BufReader::new(server.stderr.take().unwrap()).lines();
        let first = said.next().unwrap().unwrap();

        // Act: at some moment of some batch.
        std::thread::sleep(Duration::from_micros(round * 7_919 % 60_000));
        server.kill().unwrap();
        server.wait().unwrap();

        // Assert
        let said = std::iter::once(first).chain(said.map_while(Result::ok));
        let confirmed = said
            .filter_map(|line| line.strip_prefix("saved ")?.parse::<u64>().ok())
            .last()
            .unwrap();
        let gold = gold_in(&fixture.file);
        assert_eq!(gold[0], gold[1], "round {round}: half a batch");
        // The batch it was at may be saved and not confirmed.
        assert!(
            (confirmed..=confirmed + 1).contains(&gold[0]),
            "round {round}: confirmed {confirmed}, stored {}",
            gold[0]
        );
        assert!(is_whole(&fixture.file), "round {round}");
        stored = gold[0];
    }
}
