use xlqy3_shared::models::PlayerState;

use super::*;
use crate::db;
use crate::storage_snapshot::{CharacterRows, GameSaves, SnapshotSink, V3Rows};

const ACCOUNT: &str = "account-a";

struct Storage {
    directory: std::path::PathBuf,
    url: String,
}

impl Storage {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!("xlqy-v3-{}", uuid::Uuid::new_v4()));
        let url = format!("sqlite:{}", directory.join("save.sqlite3").display());
        Self { directory, url }
    }

    fn open(&self) -> Connection {
        db::init_schema(&self.url).unwrap();
        Connection::open(self.directory.join("save.sqlite3")).unwrap()
    }

    fn saves(&self) -> GameSaves {
        GameSaves::new(SnapshotSink::start(self.url.clone(), &Default::default()))
    }

    /// The gold of `name` and its 天兽令.
    fn stored(&self, name: &str) -> (Option<u64>, Option<u64>) {
        let player = db::load_player(&self.url, ACCOUNT, name).unwrap();
        let record = db::load_v3_record(&self.url, ACCOUNT, name).unwrap();
        (
            player.map(|player| player.gold),
            record.map(|record| {
                record
                    .bag
                    .item_bag
                    .iter()
                    .filter(|i| i.name == "天兽令")
                    .map(|i| i.quantity)
                    .sum::<u64>()
            }),
        )
    }
}

impl Drop for Storage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn record(name: &str, tokens: u64) -> V3PlayerRecord {
    let mut record = V3PlayerRecord {
        player_name: name.into(),
        ..V3PlayerRecord::default()
    };
    record.bag.add_item("天兽令", 0, tokens, false, vec![]);
    record
}

fn rows(name: &str, revision_hint: i64, amount: u64) -> CharacterRows {
    CharacterRows {
        account: ACCOUNT.into(),
        revision_hint,
        player: PlayerState {
            name: name.into(),
            gold: amount,
            ..PlayerState::default()
        },
        v3_record: Some(record(name, amount)),
        steps: Vec::new(),
    }
}

fn entry(name: &str, floor: u32) -> TowerRankingEntry {
    TowerRankingEntry {
        player_name: name.into(),
        profession: "道".into(),
        highest_floor: floor,
        clear_time_ms: 88_000,
    }
}

#[test]
fn a_record_keeps_everything_through_storage() {
    // Arrange
    let mut before = record("三飞大侠", 12);
    before.soft_pity.gold_equip_dry = 42;
    before.gacha_pity.mythic_pity = 88;
    before.titles.equipped_title_id = Some("starter_welcome".into());
    before.daily_caps.enhance_gems = 3;

    // Act
    let after: V3PlayerRecord = read(&encode(&before).unwrap());

    // Assert
    assert_eq!(
        after
            .bag
            .item_bag
            .iter()
            .filter(|i| i.name == "天兽令")
            .map(|i| i.quantity)
            .sum::<u64>(),
        12
    );
    assert_eq!(after.filter_rule, before.filter_rule);
    assert_eq!(after.soft_pity, before.soft_pity);
    assert_eq!(after.gacha_pity, before.gacha_pity);
    assert_eq!(after.titles, before.titles);
    assert_eq!(after.daily_caps, before.daily_caps);
}

#[test]
fn an_older_save_moves_its_records_into_the_characters() {
    // Arrange: a save of version 4 with the record table by name, which
    // also held a copy of the gold.
    let storage = Storage::new();
    db::save_player(&storage.url, ACCOUNT, &rows("旧档剑客", 0, 5).player).unwrap();
    db::save_player(&storage.url, ACCOUNT, &rows("无档", 0, 6).player).unwrap();
    let connection = storage.open();
    connection
        .execute_batch(
            "ALTER TABLE characters DROP COLUMN v3;
             DROP TABLE v3_tower_ranking;
             CREATE TABLE v3_player_state (
                 player_name TEXT PRIMARY KEY, money INTEGER NOT NULL,
                 bag_json TEXT NOT NULL, filter_json TEXT NOT NULL,
                 soft_pity_json TEXT NOT NULL, gacha_pity_json TEXT NOT NULL,
                 titles_json TEXT NOT NULL DEFAULT '{}',
                 daily_caps_json TEXT NOT NULL DEFAULT '{}',
                 updated_at_ms INTEGER NOT NULL);
             DROP TABLE gift_codes;
             PRAGMA user_version = 4;",
        )
        .unwrap();
    let old = record("旧档剑客", 7);
    connection
        .execute(
            "INSERT INTO v3_player_state VALUES
             ('旧档剑客', 999, ?1, ?2, ?3, ?4, '{}', '{}', 1)",
            params![
                serde_json::to_string(&old.bag).unwrap(),
                serde_json::to_string(&old.filter_rule).unwrap(),
                serde_json::to_string(&old.soft_pity).unwrap(),
                serde_json::to_string(&old.gacha_pity).unwrap(),
            ],
        )
        .unwrap();
    drop(connection);

    // Act
    let moved = (storage.stored("旧档剑客"), storage.stored("无档"));

    // Assert
    assert_eq!(moved, ((Some(5), Some(7)), (Some(6), None)));
    let left: i64 = storage
        .open()
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'v3_player_state'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn a_character_and_its_record_are_saved_together_or_not_at_all() {
    // Arrange: storage takes the character, then refuses its record.
    let storage = Storage::new();
    let saves = storage.saves();
    saves.save_characters(vec![rows("甲", 0, 1)]);
    saves.saved().await.unwrap();
    let connection = storage.open();
    connection
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE UPDATE OF v3 ON characters
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();

    // Act
    saves.save_characters(vec![rows("甲", 1, 2)]);
    let saved = saves.saved().await;

    // Assert
    assert!(saved.is_err(), "nobody hears that it is saved");
    assert_eq!(storage.stored("甲"), (Some(1), Some(1)));
}

#[tokio::test]
async fn the_saves_of_a_turn_wait_for_its_end() {
    // Arrange
    let storage = Storage::new();
    let saves = storage.saves();
    saves.save_characters(vec![rows("甲", 0, 1)]);
    saves.saved().await.unwrap();

    // Act: a turn that is halfway through.
    saves.begin_turn();
    saves.save_characters(vec![rows("甲", 1, 2)]);
    saves.sink().saved().await.unwrap();
    let halfway = storage.stored("甲");
    saves.save_characters(vec![rows("甲", 2, 3)]);
    saves.end_turn();
    saves.saved().await.unwrap();

    // Assert
    assert_eq!(halfway, (Some(1), Some(1)));
    assert_eq!(storage.stored("甲"), (Some(3), Some(3)));
}

#[tokio::test]
async fn a_renamed_character_keeps_its_record_and_its_tower_results() {
    // Arrange
    let storage = Storage::new();
    let saves = storage.saves();
    saves.save_characters(vec![rows("旧名剑仙", 0, 15)]);
    saves.save_v3(V3Rows {
        tower: vec![("2026-W52".into(), entry("旧名剑仙", 25))],
        ..V3Rows::default()
    });
    saves.saved().await.unwrap();

    // Act: this save does not bring the record along; another result
    // still waits under the old name.
    saves.begin_turn();
    saves.save_v3(V3Rows {
        tower: vec![("2026-W53".into(), entry("旧名剑仙", 26))],
        ..V3Rows::default()
    });
    let renamed = CharacterRows {
        v3_record: None,
        ..rows("新名剑圣", 1, 16)
    };
    saves.save_renamed_character(ACCOUNT, "旧名剑仙", vec![renamed]);
    saves.end_turn();
    saves.saved().await.unwrap();

    // Assert
    assert_eq!(storage.stored("旧名剑仙"), (None, None));
    assert_eq!(storage.stored("新名剑圣"), (Some(16), Some(15)));
    let weeks = db::load_tower_history(&storage.url).unwrap().weeks;
    for (week, floor) in [("2026-W52", 25), ("2026-W53", 26)] {
        let results = weeks[week]
            .iter()
            .map(|entry| (entry.player_name.as_str(), entry.highest_floor));
        assert_eq!(results.collect::<Vec<_>>(), [("新名剑圣", floor)]);
    }
}

#[tokio::test]
async fn whoever_takes_a_deleted_characters_name_starts_without_its_record() {
    // Arrange: 甲 is deleted, and another account gets the name.
    let storage = Storage::new();
    let saves = storage.saves();
    saves.save_characters(vec![rows("甲", 0, 9)]);
    saves.saved().await.unwrap();
    db::soft_delete_character(&storage.url, ACCOUNT, "甲", 1).unwrap();

    // Act
    db::save_player(&storage.url, "account-b", &rows("甲", 0, 1).player).unwrap();
    let next_owner = db::load_v3_record(&storage.url, "account-b", "甲").unwrap();

    // Assert: the deleted character still has its record.
    assert!(next_owner.is_none());
    let kept: Option<String> = storage
        .open()
        .query_row(
            "SELECT v3 FROM characters WHERE account = ?1 AND name = '甲'",
            [ACCOUNT],
            |row| row.get(0),
        )
        .unwrap();
    assert!(kept.is_some_and(|json| json.contains("天兽令")));
}

#[tokio::test]
async fn a_record_of_somebody_who_left_replaces_only_older_ones() {
    // Arrange: 甲 left, and its save still waits.
    let storage = Storage::new();
    let saves = storage.saves();
    let offline = |tokens| V3Rows {
        records: [((ACCOUNT.into(), "甲".into()), record("甲", tokens))].into(),
        ..V3Rows::default()
    };

    // Act: a reward arrives in the same batch, and one in a later batch.
    saves.begin_turn();
    saves.save_characters(vec![rows("甲", 0, 1)]);
    saves.save_v3(offline(2));
    saves.end_turn();
    saves.saved().await.unwrap();
    let same_batch = storage.stored("甲");
    saves.save_v3(offline(3));
    saves.saved().await.unwrap();

    // Assert
    assert_eq!(same_batch, (Some(1), Some(2)));
    assert_eq!(storage.stored("甲"), (Some(1), Some(3)));
}

#[test]
fn tower_weeks_come_back_sorted_with_the_best_result() {
    // Arrange
    let storage = Storage::new();
    let connection = storage.open();
    write_tower_row(&connection, "2026-W51", &entry("乙", 20)).unwrap();
    write_tower_row(&connection, "2026-W51", &entry("甲", 30)).unwrap();
    write_tower_row(&connection, "2026-W51", &entry("甲", 10)).unwrap();

    // Act
    let history = db::load_tower_history(&storage.url).unwrap();

    // Assert
    let ranks = history.weeks["2026-W51"]
        .iter()
        .map(|entry| (entry.player_name.as_str(), entry.highest_floor));
    assert_eq!(ranks.collect::<Vec<_>>(), [("甲", 30), ("乙", 20)]);
}

/// The record as storage gives it back when an older server wrote it.
fn read_from_an_older_server(rule: EquipFilterRule) -> V3PlayerRecord {
    let mut old = record("老玩家", 0);
    old.filter_rule = rule;
    let stored = encode(&old).unwrap();
    let field = r#""filter_news":"old_default","#;
    assert!(stored.contains(field), "{stored}");
    read(&stored.replace(field, ""))
}

fn read(stored: &str) -> V3PlayerRecord {
    serde_json::from_str(stored).unwrap()
}

#[test]
fn an_untouched_filter_rule_gets_the_new_default() {
    // Arrange
    let mut old = read_from_an_older_server(EquipFilterRule::default_before_3_0_4());

    // Act
    old.update_filter_default();

    // Assert
    assert_eq!(old.filter_rule, EquipFilterRule::default());
    assert_eq!(old.filter_news, FilterNews::Untold);
}

#[test]
fn a_filter_rule_the_player_set_stays() {
    // Arrange
    let mine = EquipFilterRule { min_level: 60, ..EquipFilterRule::default_before_3_0_4() };
    let mut old = read_from_an_older_server(mine.clone());

    // Act
    old.update_filter_default();

    // Assert
    assert_eq!(old.filter_rule, mine);
}

#[test]
fn the_old_default_chosen_by_hand_is_not_changed_again() {
    // Arrange
    let mut chosen = record("自己选的", 0);
    chosen.filter_rule = EquipFilterRule::default_before_3_0_4();
    chosen.filter_news = FilterNews::Known;

    // Act
    chosen.update_filter_default();

    // Assert
    assert_eq!(chosen.filter_rule, EquipFilterRule::default_before_3_0_4());
}
