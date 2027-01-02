use super::*;
use rusqlite::params;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};

struct TestDatabase {
    directory: PathBuf,
    path: PathBuf,
    url: String,
}

impl TestDatabase {
    fn new() -> Self {
        let directory =
            std::env::temp_dir().join(format!("xlqy3-local-sqlite-test-{}", uuid::Uuid::new_v4()));
        let path = directory.join("save.sqlite3");
        let url = format!("sqlite://{}", path.display());
        Self {
            directory,
            path,
            url,
        }
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}

fn player(name: &str, level: u8) -> PlayerState {
    PlayerState {
        name: name.to_string(),
        level,
        map: "杭州城".to_string(),
        ..PlayerState::default()
    }
}

#[test]
fn local_sqlite_reopens_a_persisted_player_snapshot() {
    // Arrange
    let db = TestDatabase::new();
    init_schema(&db.url).unwrap();
    verify_account(&db.url, "local-account", "first-password").unwrap();
    save_player(&db.url, "local-account", &player("local-hero", 7)).unwrap();
    assert!(db.path.is_file());

    // Act: each facade call opens a fresh connection to the on-disk file.
    let loaded = load_player_record(&db.url, "local-account", "local-hero")
        .unwrap()
        .unwrap();

    // Assert
    assert_eq!(loaded.revision, 0);
    assert_eq!(loaded.player.name, "local-hero");
    assert_eq!(loaded.player.level, 7);
}

#[test]
fn assistant_custom_filters_survive_save_reconnect_and_login_snapshot() {
    use crate::assistant::{handle_control_command, snapshot, Runtime};
    use xlqy3_shared::models::{C2sMsg, MonsterGrade::*, S2cMsg, ASSISTANT_CONFIG_SCHEMA_VERSION};

    let db = TestDatabase::new();
    init_schema(&db.url).unwrap();
    verify_account(&db.url, "test", "test").unwrap();
    let mut actor = player("自定义助手", 7);
    let mut config = source_assistant_config();
    config.escape.green = true;
    config.activities[0].enabled = false;
    config.activities[2].enabled = true;
    let filter = &mut config.activities[0].filter;
    filter.excluded_monster_grades = vec![White, Green, Blue, Purple, Gold];
    filter.name_filter_enabled = Some(true);
    filter.include_exact_names = vec!["锦鸡".into(), "".into(), "锦鸡".into()];

    let update = C2sMsg::AssistantUpdateConfig {
        client_request_id: 9,
        run_id: 0,
        expected_runtime_revision: 0,
        expected_config_revision: 0,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: config.clone(),
    };
    let mut runtime = Runtime::default();
    let mut next_run = 0;
    handle_control_command(&update, &mut actor.assistant_profile, &mut runtime, &mut next_run, 100)
        .unwrap();
    assert_eq!(actor.assistant_profile.config_revision, 1);
    save_player(&db.url, "test", &actor).unwrap();

    let loaded = load_player(&db.url, "test", &actor.name).unwrap().unwrap();
    assert_eq!(loaded.assistant_profile, actor.assistant_profile);
    assert!(matches!(
        snapshot(&Runtime::default(), &loaded.assistant_profile),
        S2cMsg::AssistantSnapshot {
            config_revision: 1, validated_config, run_checkbox_checked: false, ..
        } if validated_config == config
    ));
}

#[test]
fn local_sqlite_reopens_account_and_character_list() {
    // Arrange
    let db = TestDatabase::new();
    verify_account(&db.url, "local-account", "first-password").unwrap();
    save_player(&db.url, "local-account", &player("local-hero", 7)).unwrap();

    // Act
    let characters = list_chars(&db.url, "local-account").unwrap();

    // Assert
    assert_eq!(characters.len(), 1);
    assert_eq!(characters[0].name, "local-hero");
    assert_eq!(characters[0].level, 7);
}

#[test]
fn local_sqlite_direct_save_advances_past_a_future_revision_hint() {
    // Arrange: the direct process-authoritative write follows the
    // max(current, expected) + 1 rule, not equality-rejecting CAS.
    let db = TestDatabase::new();
    save_player(&db.url, "account", &player("hero", 1)).unwrap();
    let changed = player("hero", 2);

    // Act
    let revision = save_player_if_revision(&db.url, "account", 9, &changed).unwrap();

    // Assert
    assert_eq!(revision, 10);
}

#[test]
fn local_sqlite_stale_mirror_cannot_replace_a_newer_snapshot() {
    // Arrange
    let db = TestDatabase::new();
    save_player(&db.url, "account", &player("hero", 1)).unwrap();
    save_player_if_revision(&db.url, "account", 0, &player("hero", 9)).unwrap();

    // Act
    let revision = mirror_player_snapshot(&db.url, "account", 0, &player("hero", 2)).unwrap();

    // Assert
    assert_eq!(revision, 1);
    let persisted = load_player_record(&db.url, "account", "hero")
        .unwrap()
        .unwrap();
    assert_eq!(persisted.revision, 1);
    assert_eq!(persisted.player.level, 9);
}

#[test]
fn local_sqlite_concurrent_saves_allocate_distinct_revisions() {
    // Arrange: both writers start with the same process snapshot revision.
    let db = TestDatabase::new();
    save_player(&db.url, "account", &player("hero", 1)).unwrap();
    let barrier = Arc::new(Barrier::new(3));
    let writers = (2..=3)
        .map(|level| {
            let url = db.url.clone();
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                save_player_if_revision(&url, "account", 0, &player("hero", level))
            })
        })
        .collect::<Vec<_>>();

    // Act
    barrier.wait();
    let mut revisions = writers
        .into_iter()
        .map(|writer| writer.join().unwrap().unwrap())
        .collect::<Vec<_>>();

    // Assert
    revisions.sort_unstable();
    assert_eq!(revisions, [1, 2]);
    assert_eq!(
        load_player_record(&db.url, "account", "hero")
            .unwrap()
            .unwrap()
            .revision,
        2
    );
}

#[test]
fn local_sqlite_multi_player_save_advances_both_rows() {
    // Arrange
    let db = TestDatabase::new();
    save_player(&db.url, "a", &player("first", 1)).unwrap();
    save_player(&db.url, "b", &player("second", 1)).unwrap();
    let first = player("first", 2);
    let second = player("second", 3);

    // Act
    let revisions =
        save_players_if_revisions(&db.url, &[("a", 0, &first), ("b", 0, &second)]).unwrap();

    // Assert
    assert_eq!(revisions, [1, 1]);
}

#[test]
fn local_sqlite_source_creation_rejects_another_accounts_occupied_name() {
    // Arrange
    let db = TestDatabase::new();
    verify_account(&db.url, "first-account", "pw").unwrap();
    verify_account(&db.url, "second-account", "pw").unwrap();
    let spec = SourceCharacterCreationSpec {
        name: "张三".to_string(),
        source_gender: 0,
        source_portrait: 0,
        source_profession: 0,
        spawn_index: 0,
    };
    assert!(matches!(
        create_source_character(&db.url, "first-account", &spec).unwrap(),
        SourceCharacterCreationOutcome::Created(_)
    ));

    // Act
    let second = create_source_character(&db.url, "second-account", &spec).unwrap();

    // Assert
    assert!(matches!(
        second,
        SourceCharacterCreationOutcome::RejectedNameOccupied
    ));
}

#[test]
fn local_sqlite_guild_registry_survives_a_new_connection() {
    // Arrange
    let db = TestDatabase::new();
    let mut registry = crate::guild::GuildRegistry::new();
    registry.guilds.insert(
        "测试帮".to_string(),
        crate::guild::Guild {
            name: "测试帮".to_string(),
            master: "hero".to_string(),
            level: 1,
            exp: 0,
            fame: 0,
            money: 0,
            members: HashMap::from([(
                "hero".to_string(),
                crate::guild::GuildMember {
                    name: "hero".to_string(),
                    rank: "帮主".to_string(),
                    title: "掌门".to_string(),
                    level: 7,
                    online: true,
                    contribution: 0,
                    online_client: Default::default(),
                },
            )]),
            member_order: vec!["hero".to_string()],
            notices: Vec::new(),
        },
    );
    mirror_guild_registry_snapshot(&db.url, 0, &registry).unwrap();

    // Act
    let loaded = load_guild_registry(&db.url).unwrap();

    // Assert
    assert_eq!(loaded.revision, 1);
    let guild = loaded.registry.guilds.get("测试帮").unwrap();
    assert_eq!(guild.master, "hero");
    assert!(!guild.members["hero"].online);
}

#[test]
fn local_sqlite_restore_queue_is_drained_at_startup() {
    // Arrange
    let db = TestDatabase::new();
    save_player(&db.url, "account", &player("hero", 1)).unwrap();
    let connection = rusqlite::Connection::open(&db.path).unwrap();
    connection
        .execute(
            "UPDATE characters SET deleted = 1 WHERE account = ?1 AND name = ?2",
            params!["account", "hero"],
        )
        .unwrap();
    drop(connection);
    enqueue_restores(&db.url, &["hero".to_string()]).unwrap();

    // Act
    let drained = drain_character_commands(&db.url).unwrap();

    // Assert
    assert_eq!(drained.completed, 1);
    assert_eq!(drained.ambiguous, 0);
    assert_eq!(
        load_player_record(&db.url, "account", "hero")
            .unwrap()
            .unwrap()
            .revision,
        1
    );
}

#[test]
fn local_sqlite_rejects_remote_authority() {
    // Arrange
    let url = "sqlite://remote.example/tmp/save.sqlite3";

    // Act
    let error = init_schema(url).unwrap_err();

    // Assert
    assert!(error.to_string().contains("absolute local file"));
}

#[test]
fn local_sqlite_rejects_parent_traversal() {
    // Arrange
    let url = "sqlite:///tmp/../save.sqlite3";

    // Act
    let error = init_schema(url).unwrap_err();

    // Assert
    assert!(error.to_string().contains("parent traversal"));
}

#[test]
fn local_sqlite_rejects_query_parameters() {
    // Arrange
    let url = "sqlite:///tmp/save.sqlite3?mode=memory";

    // Act
    let error = init_schema(url).unwrap_err();

    // Assert
    assert!(error.to_string().contains("query"));
}

#[test]
fn local_sqlite_rejects_relative_paths() {
    // Arrange
    let url = "sqlite:relative/save.sqlite3";

    // Act
    let error = init_schema(url).unwrap_err();

    // Assert
    assert!(error.to_string().contains("absolute local file"));
}

#[test]
fn local_sqlite_rejects_unknown_schema_version() {
    // Arrange
    let db = TestDatabase::new();
    std::fs::create_dir_all(&db.directory).unwrap();
    let connection = rusqlite::Connection::open(&db.path).unwrap();
    connection.pragma_update(None, "user_version", 7).unwrap();
    drop(connection);

    // Act
    let error = init_schema(&db.url).unwrap_err();

    // Assert
    assert!(error
        .to_string()
        .contains("unsupported SQLite storage schema version 7"));
}

#[test]
fn redis_storage_url_is_refused_without_echoing_it() {
    // Arrange: a leftover Redis URL, password included.
    let url = "redis://:hunter2@127.0.0.1:6379/0#xlqy3";

    // Act
    let error = init_schema(url).expect_err("Redis storage was removed");

    // Assert
    let message = format!("{error:#}");
    assert!(message.contains("Redis storage was removed"), "{message}");
    assert!(!message.contains("hunter2"), "{message}");
}

#[test]
fn non_sqlite_storage_url_is_refused() {
    // Arrange
    let url = "postgres://127.0.0.1/xlqy";

    // Act
    let error = init_schema(url).expect_err("only SQLite storage exists");

    // Assert
    assert!(format!("{error:#}").contains("expected sqlite:/absolute/path"));
}

#[test]
fn strict_login_requires_the_matching_password_for_an_existing_account() {
    // Arrange
    let db = TestDatabase::new();
    register_account(&db.url, "player-one", "secret-pass")
        .unwrap()
        .unwrap();

    // Act
    let right = local_sqlite::verify_account_strict(&db.url, "player-one", "secret-pass").unwrap();
    let wrong = local_sqlite::verify_account_strict(&db.url, "player-one", "not-it").unwrap();

    // Assert
    assert!(right);
    assert!(!wrong);
}

#[test]
fn strict_login_with_a_new_account_name_creates_the_account() {
    // Arrange
    let db = TestDatabase::new();

    // Act
    let first = local_sqlite::verify_account_strict(&db.url, "newcomer", "first-pass").unwrap();

    // Assert
    assert!(first);
    assert!(local_sqlite::account_exists(&db.url, "newcomer").unwrap());
    assert!(!local_sqlite::verify_account_strict(&db.url, "newcomer", "other-pass").unwrap());
    assert!(local_sqlite::verify_account_strict(&db.url, "newcomer", "first-pass").unwrap());
}

#[test]
fn strict_login_accepts_a_short_password_for_a_new_account() {
    // Arrange
    let db = TestDatabase::new();

    // Act
    let short = local_sqlite::verify_account_strict(&db.url, "alice", "alice").unwrap();

    // Assert
    assert!(short);
}

#[test]
fn strict_login_auto_creation_follows_registration_rules() {
    // Arrange
    let db = TestDatabase::new();

    // Act
    let empty_password = local_sqlite::verify_account_strict(&db.url, "newcomer", "").unwrap();

    // Assert
    assert!(!empty_password);
    assert!(!local_sqlite::account_exists(&db.url, "newcomer").unwrap());
}

#[test]
fn strict_login_auto_created_password_is_stored_hashed() {
    // Arrange
    let db = TestDatabase::new();

    // Act
    local_sqlite::verify_account_strict(&db.url, "newcomer", "first-pass").unwrap();

    // Assert
    let stored: String = rusqlite::Connection::open(&db.path)
        .unwrap()
        .query_row(
            "SELECT password FROM accounts WHERE account = 'newcomer'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(stored.starts_with("$argon2id$"));
}

#[test]
fn registering_an_existing_account_is_refused_without_changing_its_password() {
    // Arrange
    let db = TestDatabase::new();
    register_account(&db.url, "player-two", "first-pass")
        .unwrap()
        .unwrap();

    // Act
    let again = register_account(&db.url, "player-two", "other-pass").unwrap();

    // Assert
    assert_eq!(again, Err(RegisterError::AccountExists));
    assert!(local_sqlite::verify_account_strict(&db.url, "player-two", "first-pass").unwrap());
    assert!(!local_sqlite::verify_account_strict(&db.url, "player-two", "other-pass").unwrap());
}

#[test]
fn registration_rejects_blank_account_and_empty_password() {
    // Arrange
    let db = TestDatabase::new();

    // Act
    let blank = register_account(&db.url, " ", "secret-pass").unwrap();
    let empty = register_account(&db.url, "player-three", "").unwrap();

    // Assert
    assert_eq!(blank, Err(RegisterError::InvalidAccount));
    assert_eq!(empty, Err(RegisterError::InvalidPassword));
}

#[test]
fn legacy_plaintext_password_row_is_upgraded_to_a_hash_on_strict_login() {
    // Arrange
    let db = TestDatabase::new();
    register_account(&db.url, "legacy", "placeholder")
        .unwrap()
        .unwrap();
    let connection = rusqlite::Connection::open(&db.path).unwrap();
    connection
        .execute(
            "UPDATE accounts SET password = 'old-plain' WHERE account = 'legacy'",
            [],
        )
        .unwrap();

    // Act
    let accepted = local_sqlite::verify_account_strict(&db.url, "legacy", "old-plain").unwrap();

    // Assert
    assert!(accepted);
    let stored: String = connection
        .query_row(
            "SELECT password FROM accounts WHERE account = 'legacy'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(stored.starts_with("$argon2id$"));
}

#[test]
fn legacy_plaintext_password_row_rejects_a_wrong_password_and_stays_unchanged() {
    // Arrange
    let db = TestDatabase::new();
    register_account(&db.url, "legacy", "placeholder")
        .unwrap()
        .unwrap();
    let connection = rusqlite::Connection::open(&db.path).unwrap();
    connection
        .execute(
            "UPDATE accounts SET password = 'old-plain' WHERE account = 'legacy'",
            [],
        )
        .unwrap();

    // Act
    let accepted = local_sqlite::verify_account_strict(&db.url, "legacy", "old-plai").unwrap();

    // Assert
    assert!(!accepted);
    let stored: String = connection
        .query_row(
            "SELECT password FROM accounts WHERE account = 'legacy'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, "old-plain");
}

#[test]
fn source_account_rule_accepts_letters_digits_and_five_symbols_only() {
    // Arrange
    let valid = ["alice", "a.b@c#d-e_f", "abc123"];
    let invalid = ["", "测试", "has space", "a!b", &"x".repeat(31)];

    // Act
    let accepted: Vec<bool> = valid
        .iter()
        .map(|name| crate::db::valid_account_name(name))
        .collect();
    let rejected: Vec<bool> = invalid
        .iter()
        .map(|name| crate::db::valid_account_name(name))
        .collect();

    // Assert
    assert!(accepted.iter().all(|ok| *ok));
    assert!(rejected.iter().all(|ok| !*ok));
}

#[test]
fn account_names_are_lowercased_like_source_strlwr() {
    // Arrange
    let typed = "AlIcE";

    // Act
    let normalized = crate::db::normalize_account(typed);

    // Assert
    assert_eq!(normalized, "alice");
}

fn ledger_entry(
    character: &str,
    source: &str,
    day: i32,
) -> crate::rewards::ledger::RewardLedgerEntry {
    crate::rewards::ledger::RewardLedgerEntry {
        id: 0,
        at_unix_ms: 1_763_500_000_000,
        account: "acct".into(),
        character: character.into(),
        source: source.into(),
        day,
        gold: 20_000,
        numen: 20,
        item_gold: 0,
        items: vec![("强化宝石".into(), 2), ("神器碎片".into(), 1)],
    }
}

#[test]
fn local_sqlite_reward_ledger_persists_rows_newest_first() {
    // Arrange
    let db = TestDatabase::new();
    let first = ledger_entry("一号", "sign_in", 20_411);
    let second = ledger_entry("一号", "activity_chest:20", 20_411);
    crate::db::append_reward_ledger(&db.url, &[first.clone(), second.clone()]).unwrap();

    // Act
    let rows = crate::db::reward_ledger(&db.url, "一号", 10).unwrap();

    // Assert
    let sources: Vec<_> = rows.iter().map(|row| row.source.as_str()).collect();
    assert_eq!(sources, ["activity_chest:20", "sign_in"]);
    assert_eq!(rows[0].items, second.items);
    assert!(rows[0].id > rows[1].id);
}

#[test]
fn local_sqlite_reward_chest_claimers_are_per_day_and_distinct() {
    // Arrange
    let db = TestDatabase::new();
    crate::db::append_reward_ledger(
        &db.url,
        &[
            ledger_entry("一号", "activity_chest:20", 20_411),
            ledger_entry("一号", "activity_chest:40", 20_411),
            ledger_entry("二号", "sign_in", 20_411),
            ledger_entry("三号", "activity_chest:20", 20_410),
        ],
    )
    .unwrap();

    // Act
    let claimers = crate::db::reward_chest_claimers(&db.url, 20_411).unwrap();

    // Assert
    assert_eq!(claimers, [("acct".to_owned(), "一号".to_owned())]);
}

#[test]
fn local_sqlite_migrates_a_version_one_store_to_the_reward_ledger() {
    // Arrange
    let db = TestDatabase::new();
    std::fs::create_dir_all(&db.directory).unwrap();
    let connection = rusqlite::Connection::open(&db.path).unwrap();
    connection.execute_batch(local_sqlite::SCHEMA_V1).unwrap();
    connection
        .execute(
            "INSERT INTO accounts (account, password) VALUES (?1, ?2)",
            params!["old", "pw"],
        )
        .unwrap();
    drop(connection);

    // Act
    crate::db::append_reward_ledger(&db.url, &[ledger_entry("老角色", "sign_in", 20_411)]).unwrap();

    // Assert
    let connection = rusqlite::Connection::open(&db.path).unwrap();
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let accounts: i64 = connection
        .query_row("SELECT COUNT(*) FROM accounts", [], |row| row.get(0))
        .unwrap();
    assert_eq!((version, accounts), (6, 1));
    assert_eq!(crate::db::reward_ledger(&db.url, "", 10).unwrap().len(), 1);
}

#[test]
fn local_sqlite_soft_delete_hides_the_character_and_keeps_its_name_reserved() {
    // Arrange
    let db = TestDatabase::new();
    verify_account(&db.url, "account", "password").unwrap();
    save_player(&db.url, "account", &player("hero", 3)).unwrap();
    let loaded = load_player_record(&db.url, "account", "hero")
        .unwrap()
        .unwrap();

    // Act
    let outcome = soft_delete_character(&db.url, "account", "hero", loaded.revision).unwrap();

    // Assert
    assert_eq!(outcome, CharacterDeleteOutcome::Deleted);
    assert!(list_chars(&db.url, "account").unwrap().is_empty());
    assert!(load_player_record(&db.url, "account", "hero")
        .unwrap()
        .is_none());
    assert_eq!(
        deleted_character_counts(&db.url).unwrap().get("hero"),
        Some(&1)
    );
    verify_account(&db.url, "other", "password").unwrap();
    let spec = SourceCharacterCreationSpec {
        name: "hero".into(),
        source_gender: 0,
        source_portrait: 0,
        source_profession: 0,
        spawn_index: 0,
    };
    assert!(matches!(
        create_source_character(&db.url, "other", &spec).unwrap(),
        SourceCharacterCreationOutcome::RejectedNameOccupied
    ));
}

#[test]
fn local_sqlite_soft_delete_refuses_a_stale_revision() {
    // Arrange
    let db = TestDatabase::new();
    save_player(&db.url, "account", &player("hero", 3)).unwrap();
    let loaded = load_player_record(&db.url, "account", "hero")
        .unwrap()
        .unwrap();
    save_player_if_revision(&db.url, "account", loaded.revision, &player("hero", 4)).unwrap();

    // Act
    let outcome = soft_delete_character(&db.url, "account", "hero", loaded.revision).unwrap();

    // Assert
    assert_eq!(outcome, CharacterDeleteOutcome::Stale);
    assert_eq!(list_chars(&db.url, "account").unwrap().len(), 1);
}

#[test]
fn local_sqlite_soft_delete_of_an_unknown_name_reports_missing() {
    // Arrange
    let db = TestDatabase::new();
    save_player(&db.url, "account", &player("hero", 3)).unwrap();

    // Act
    let outcome = soft_delete_character(&db.url, "other-account", "hero", 0).unwrap();

    // Assert
    assert_eq!(outcome, CharacterDeleteOutcome::Missing);
    assert_eq!(list_chars(&db.url, "account").unwrap().len(), 1);
}

#[test]
fn local_sqlite_restore_queue_brings_back_a_soft_deleted_character() {
    // Arrange
    let db = TestDatabase::new();
    save_player(&db.url, "account", &player("hero", 3)).unwrap();
    let loaded = load_player_record(&db.url, "account", "hero")
        .unwrap()
        .unwrap();
    soft_delete_character(&db.url, "account", "hero", loaded.revision).unwrap();
    enqueue_restores(&db.url, &["hero".to_string()]).unwrap();

    // Act
    let drained = drain_character_commands(&db.url).unwrap();

    // Assert
    assert_eq!(drained.completed, 1);
    assert_eq!(list_chars(&db.url, "account").unwrap()[0].name, "hero");
}

#[test]
fn account_login_ips_upserts_and_increments_count() {
    let db = TestDatabase::new();
    init_schema(&db.url).unwrap();

    local_sqlite::record_account_login_ip(&db.url, "acct1", "203.0.113.1", 1_000).unwrap();
    local_sqlite::record_account_login_ip(&db.url, "acct1", "203.0.113.1", 2_500).unwrap();
    local_sqlite::record_account_login_ip(&db.url, "acct2", "203.0.113.1", 3_000).unwrap();

    let conn = rusqlite::Connection::open(&db.path).unwrap();
    let (first, last, count): (i64, i64, i64) = conn
        .query_row(
            "SELECT first_seen_ms, last_seen_ms, login_count
             FROM account_login_ips WHERE account = 'acct1' AND ip = '203.0.113.1'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!((first, last, count), (1_000, 2_500, 2));

    let accounts_for_ip: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM account_login_ips WHERE ip = '203.0.113.1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(accounts_for_ip, 2);
}

#[test]
fn bringing_an_old_save_up_to_date_spares_a_newer_one() {
    // Arrange: read at the first revision, then saved by somebody else.
    let db = TestDatabase::new();
    init_schema(&db.url).unwrap();
    verify_account(&db.url, "account", "password").unwrap();
    save_player(&db.url, "account", &player("hero", 7)).unwrap();
    let read = load_player_record(&db.url, "account", "hero")
        .unwrap()
        .unwrap();
    save_player_if_revision(&db.url, "account", read.revision, &player("hero", 8)).unwrap();
    let mut connection = local_sqlite::connect(&db.url).unwrap();

    // Act
    let replaced =
        local_sqlite::replace_unchanged(&mut connection, "account", read.revision, &read.player);

    // Assert
    assert_eq!(replaced.unwrap(), None);
    let now = load_player_record(&db.url, "account", "hero").unwrap();
    assert_eq!(now.unwrap().player.level, 8);
}

#[test]
fn materials_keep_legacy_grades_and_merge_new_rolls_across_relogin() {
    let db = TestDatabase::new();
    init_schema(&db.url).unwrap();
    verify_account(&db.url, "test", "test").unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).unwrap();
    let mut actor = player("行者", 7);
    let mut ore = items.new_slot("铅矿石", 1).unwrap();
    crate::gathering::apply_source_quality(&mut ore, 6, 10);
    for (index, quality) in [1, 3].into_iter().enumerate() {
        let mut legacy = ore.clone();
        legacy.quality = quality;
        actor.inventory.bag[index] = Some(legacy.clone());
        actor.inventory.store[index] = Some(legacy);
    }
    for roll in [6, 8] {
        crate::gathering::apply_source_quality(&mut ore, roll, 10);
        crate::inventory::receive_source_item_to_bag(&mut actor.inventory, &items, ore.clone())
            .unwrap();
        save_player(&db.url, "test", &actor).unwrap();
        actor = load_player(&db.url, "test", &actor.name).unwrap().unwrap();
    }
    for (index, quality) in [1, 3].into_iter().enumerate() {
        for slots in [&actor.inventory.bag, &actor.inventory.store] {
            let old = slots[index].as_ref().unwrap();
            assert_eq!((old.item_class, old.quality, old.quantity), (1, quality, 1));
        }
    }
    let merged = actor.inventory.bag[2].as_ref().unwrap();
    assert_eq!((merged.item_class, merged.quality, merged.quantity), (1, 2, 2));
}
