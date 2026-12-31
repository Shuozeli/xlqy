#![cfg(test)]
//! `--backfill-starter-mount` against a temporary SQLite save store built
//! with the real character constructor and the durable save codec.

use super::{run_with, Gift, Summary};
use crate::{
    db,
    equipment_lines::EquipmentLineCatalogue,
    equipment_progression::{classes, refine::RefineRules},
    items::ItemCatalogue,
    starter_pack::mount::MountRules,
};
use rand::{rngs::StdRng, SeedableRng};
use std::{path::PathBuf, sync::OnceLock};
use xlqy3_shared::models::{PlayerState, Profession};

const BUDDHIST: u16 = 0;
const SCHOLAR: u16 = 1;
const TAOIST: u16 = 2;
const MOUNT_SLOT: usize = crate::pet_mount::MOUNT_SLOT;

fn data_dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| ItemCatalogue::load(&data_dir()).expect("items"))
}

fn rules() -> MountRules<'static> {
    static LINES: OnceLock<EquipmentLineCatalogue> = OnceLock::new();
    static REFINE: OnceLock<RefineRules> = OnceLock::new();
    let pet_mount = crate::pet_mount::test_rules_shared();
    MountRules {
        items: items(),
        lines: LINES.get_or_init(|| {
            let mut lines = EquipmentLineCatalogue::load(&data_dir(), items()).expect("lines");
            lines
                .install_mount_lines(pet_mount, items())
                .expect("mount lines");
            lines
        }),
        refine: REFINE.get_or_init(|| RefineRules::load(&data_dir(), items()).expect("refine")),
        pet_mount,
    }
}

struct TestDatabase {
    directory: PathBuf,
    path: PathBuf,
    url: String,
}

impl TestDatabase {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "xlqy3-starter-mount-backfill-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("save.sqlite3");
        let url = format!("sqlite:{}", path.display());
        db::init_schema(&url).expect("schema");
        Self {
            directory,
            path,
            url,
        }
    }

    fn save(&self, account: &str, player: &PlayerState) {
        db::save_player(&self.url, account, player).expect("save");
    }

    fn load(&self, account: &str, name: &str) -> PlayerState {
        db::load_player(&self.url, account, name)
            .expect("load")
            .expect("character exists")
    }

    /// Raw (name, data, revision) rows, to prove a run wrote nothing.
    fn rows(&self) -> Vec<(String, String, i64)> {
        let connection = rusqlite::Connection::open(&self.path).unwrap();
        let mut statement = connection
            .prepare("SELECT name, data, revision FROM characters ORDER BY name")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    }

    fn backfill(&self, dry_run: bool) -> Summary {
        run_with(&rules(), &self.url, Gift::Maxed, dry_run).expect("backfill")
    }

    fn give_starter(&self, dry_run: bool) -> Summary {
        run_with(&rules(), &self.url, Gift::Starter, dry_run).expect("give")
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// A character from the real source constructor (empty bag and storage).
fn character(name: &str, source_profession: u16) -> PlayerState {
    db::build_source_character(&db::SourceCharacterCreationSpec {
        name: name.into(),
        source_gender: 0,
        source_portrait: 0,
        source_profession,
        spawn_index: 0,
    })
    .expect("source constructor")
}

/// A mount as the 2026-11-19 pack gave it: 仙器 极品, one class-three roll.
fn old_pack_mount(name: &str) -> xlqy3_shared::models::ItemSlot {
    let roll = classes::roll_appearance(3, &mut StdRng::seed_from_u64(3));
    items()
        .new_task_reward_slot(name, 3, 4, roll, true, 0)
        .expect("mount")
}

fn give_bag(player: &mut PlayerState, item: xlqy3_shared::models::ItemSlot) {
    crate::inventory::add_to_bag(&mut player.inventory, items(), item).expect("bag room");
}

fn fill_bag(player: &mut PlayerState) {
    while player.inventory.bag.iter().any(Option::is_none) {
        give_bag(player, items().new_slot("霜冥刃", 1).unwrap());
    }
}

fn fill_storage(player: &mut PlayerState) {
    let inventory = &mut player.inventory;
    for index in 0..inventory.store.len() {
        if inventory.store[index].is_none() {
            let mut item = items().new_slot("霜冥刃", 1).unwrap();
            inventory.prepare_source_item_for_insert(&mut item);
            inventory.store[index] = Some(item);
        }
    }
}

fn wearer_of(name: &str, source_profession: u16, mount: &str) -> PlayerState {
    let mut player = character(name, source_profession);
    player.level = 60;
    give_bag(&mut player, old_pack_mount(mount));
    let slot = player
        .inventory
        .bag
        .iter()
        .position(|item| item.as_ref().is_some_and(|item| item.name == mount))
        .unwrap();
    crate::equipment::equip_from_bag(
        &mut player,
        items(),
        u8::try_from(slot).unwrap(),
        crate::inventory::source_local_day(),
    )
    .expect("wear the mount");
    player
}

fn maxed(player: &PlayerState) -> Vec<&xlqy3_shared::models::ItemSlot> {
    let rules = rules();
    let inventory = &player.inventory;
    inventory
        .equip
        .iter()
        .chain(&inventory.bag)
        .chain(&inventory.store)
        .flatten()
        .filter(|item| rules.is_maxed(item, player.profession))
        .collect()
}

#[test]
fn an_equipped_starter_mount_is_upgraded_in_place() {
    // Arrange
    let db = TestDatabase::new();
    let mut player = wearer_of("骑灵风", BUDDHIST, "灵风");
    player.inventory.equip[MOUNT_SLOT].as_mut().unwrap().enchant = 2;
    let before = player.inventory.equip[MOUNT_SLOT].clone().unwrap();
    db.save("account-a", &player);

    // Act
    let summary = db.backfill(false);

    // Assert
    let after = db.load("account-a", "骑灵风");
    let mount = after.inventory.equip[MOUNT_SLOT].as_ref().unwrap();
    assert_eq!(mount.name, "灵风", "level 60 stays level 60");
    assert!(rules().is_maxed(mount, Profession::Buddhist));
    assert_eq!(mount.source_instance_id, before.source_instance_id);
    assert_eq!(
        (mount.bound, mount.enchant),
        (true, 2),
        "binding and stars kept"
    );
    assert_eq!((summary.scanned, summary.upgraded), (1, 1));
    assert_eq!(maxed(&after).len(), 1, "no duplicate");
}

#[test]
fn a_level_seventy_bag_mount_keeps_its_level_and_is_maxed_in_its_slot() {
    // Arrange: a 儒家 who had already upgraded 金华 to the level-70 青黛.
    let db = TestDatabase::new();
    let mut player = character("背青黛", SCHOLAR);
    give_bag(&mut player, old_pack_mount("青黛"));
    let slot = player
        .inventory
        .bag
        .iter()
        .position(Option::is_some)
        .unwrap();
    db.save("account-b", &player);

    // Act
    let summary = db.backfill(false);

    // Assert
    let after = db.load("account-b", "背青黛");
    let mount = after.inventory.bag[slot].as_ref().unwrap();
    assert_eq!(mount.name, "青黛", "never lowered to 金华");
    assert!(rules().is_maxed(mount, Profession::Scholar));
    assert_eq!(summary.upgraded, 1);
    assert_eq!(maxed(&after).len(), 1);
}

#[test]
fn a_character_without_a_sect_mount_gets_one_in_the_bag() {
    // Arrange: a 道家 holding only another sect's mount.
    let db = TestDatabase::new();
    let mut player = character("无坐骑", TAOIST);
    give_bag(&mut player, old_pack_mount("灵风"));
    db.save("account-c", &player);

    // Act
    let summary = db.backfill(false);

    // Assert
    let after = db.load("account-c", "无坐骑");
    let granted = maxed(&after);
    assert_eq!(granted.len(), 1);
    assert_eq!(granted[0].name, "耀仙", "the level-60 base model");
    assert!(granted[0].bound);
    assert!(after
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "灵风"));
    assert_eq!((summary.granted_bag, summary.granted_storage), (1, 0));
}

#[test]
fn a_full_bag_puts_the_granted_mount_in_storage() {
    // Arrange
    let db = TestDatabase::new();
    let mut player = character("满背包", BUDDHIST);
    fill_bag(&mut player);
    db.save("account-d", &player);

    // Act
    let summary = db.backfill(false);

    // Assert
    let after = db.load("account-d", "满背包");
    assert!(after
        .inventory
        .store
        .iter()
        .flatten()
        .any(|item| rules().is_maxed(item, Profession::Buddhist)));
    assert_eq!((summary.granted_bag, summary.granted_storage), (0, 1));
}

#[test]
fn a_full_bag_and_storage_is_reported_as_skipped_and_unchanged() {
    // Arrange
    let db = TestDatabase::new();
    let mut player = character("全满", SCHOLAR);
    fill_bag(&mut player);
    fill_storage(&mut player);
    db.save("account-e", &player);
    let before = db.rows();

    // Act
    let summary = db.backfill(false);

    // Assert
    assert_eq!(db.rows(), before);
    assert_eq!(summary.skipped, 1);
    assert!(summary
        .render()
        .contains("skipped account-e/全满: bag and storage are full"));
}

#[test]
fn an_equipped_level_ninety_mount_keeps_its_level() {
    // Arrange: a 三飞 at level 90 riding the 90 end of the 释 line.
    let db = TestDatabase::new();
    let mut player = character("骑天灵焰", BUDDHIST);
    (player.level, player.asc_class) = (90, xlqy3_shared::models::AscClass::Third);
    give_bag(&mut player, old_pack_mount("天灵焰"));
    let slot = player
        .inventory
        .bag
        .iter()
        .position(Option::is_some)
        .unwrap();
    crate::equipment::equip_from_bag(
        &mut player,
        items(),
        u8::try_from(slot).unwrap(),
        crate::inventory::source_local_day(),
    )
    .expect("wear the level-90 mount");
    db.save("account-g", &player);

    // Act
    let summary = db.backfill(false);

    // Assert
    let after = db.load("account-g", "骑天灵焰");
    let mount = after.inventory.equip[MOUNT_SLOT].as_ref().unwrap();
    assert_eq!(mount.name, "天灵焰");
    assert!(rules().is_maxed(mount, Profession::Buddhist));
    assert_eq!((summary.upgraded, maxed(&after).len()), (1, 1));
}

#[test]
fn a_level_eighty_storage_mount_keeps_its_level() {
    // Arrange: a 道家 keeping the level-80 逐仙 in storage.
    let db = TestDatabase::new();
    let mut player = character("存逐仙", TAOIST);
    let mut mount = old_pack_mount("逐仙");
    player.inventory.prepare_source_item_for_insert(&mut mount);
    player.inventory.store[0] = Some(mount);
    db.save("account-h", &player);

    // Act
    let summary = db.backfill(false);

    // Assert
    let after = db.load("account-h", "存逐仙");
    let mount = after.inventory.store[0].as_ref().unwrap();
    assert_eq!(mount.name, "逐仙");
    assert!(rules().is_maxed(mount, Profession::Taoist));
    assert_eq!((summary.upgraded, maxed(&after).len()), (1, 1));
    assert!(
        after.inventory.bag.iter().all(Option::is_none),
        "nothing granted"
    );
}

#[test]
fn an_already_maxed_mount_at_any_level_is_left_alone() {
    // Arrange: maxed 60, 70, 80 and 90 mounts on four 儒家.
    let db = TestDatabase::new();
    for (index, name) in ["金华", "青黛", "风火", "云晶雀"].into_iter().enumerate() {
        let mut player = character(&format!("满阶{index}"), SCHOLAR);
        let maxed = rules()
            .maxed(&old_pack_mount(name), Profession::Scholar)
            .unwrap();
        give_bag(&mut player, maxed);
        db.save(&format!("account-m{index}"), &player);
    }
    let before = db.rows();

    // Act
    let summary = db.backfill(false);

    // Assert
    assert_eq!((summary.scanned, summary.already), (4, 4));
    assert_eq!(db.rows(), before);
}

/// Every case at once, like a live store.
fn mixed_store() -> TestDatabase {
    let db = TestDatabase::new();
    db.save("account-a", &wearer_of("骑灵风", BUDDHIST, "灵风"));
    let mut bag_owner = character("背金华", SCHOLAR);
    give_bag(&mut bag_owner, old_pack_mount("金华"));
    db.save("account-b", &bag_owner);
    db.save("account-c", &character("无坐骑", TAOIST));
    let mut full = character("满背包", BUDDHIST);
    fill_bag(&mut full);
    db.save("account-d", &full);
    db
}

#[test]
fn a_second_run_changes_nothing() {
    // Arrange
    let db = mixed_store();
    let first = db.backfill(false);
    let after_first = db.rows();

    // Act
    let second = db.backfill(false);

    // Assert
    assert_eq!(
        (first.upgraded, first.granted_bag, first.granted_storage),
        (2, 1, 1)
    );
    assert_eq!(db.rows(), after_first, "no row rewritten");
    assert_eq!(
        (
            second.scanned,
            second.already,
            second.upgraded,
            second.skipped
        ),
        (4, 4, 0, 0)
    );
    assert_eq!(second.granted_bag + second.granted_storage, 0);
}

#[test]
fn a_dry_run_reports_the_same_summary_and_writes_nothing() {
    // Arrange: an identical store the backfill really runs on.
    let db = mixed_store();
    let before = db.rows();
    let applied = mixed_store().backfill(false);

    // Act
    let dry = db.backfill(true);

    // Assert
    assert_eq!(db.rows(), before);
    assert!(dry.render().starts_with("starter mount backfill: DRY RUN"));
    assert_eq!(
        Summary {
            dry_run: true,
            ..applied
        },
        dry
    );
}

#[test]
fn an_older_save_version_is_migrated_and_written_at_the_current_version() {
    // Arrange: the same character stored under the previous save version.
    let db = TestDatabase::new();
    db.save("account-f", &character("旧存档", TAOIST));
    let connection = rusqlite::Connection::open(&db.path).unwrap();
    let data: String = connection
        .query_row("SELECT data FROM characters", [], |row| row.get(0))
        .unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&data).unwrap();
    value["version"] = (db::PLAYER_SAVE_VERSION - 1).into();
    // That version still kept the player log inside the save.
    value["player"]["event_log"] =
        serde_json::to_value(xlqy3_shared::player_log::PlayerEventLog::default()).unwrap();
    connection
        .execute("UPDATE characters SET data = ?1", [value.to_string()])
        .unwrap();

    // Act
    let summary = db.backfill(false);

    // Assert
    let (_, data, _) = db.rows().remove(0);
    let value: serde_json::Value = serde_json::from_str(&data).unwrap();
    assert_eq!(value["version"], db::PLAYER_SAVE_VERSION);
    assert_eq!(summary.granted_bag, 1);
    assert_eq!(maxed(&db.load("account-f", "旧存档")).len(), 1);
}

/// Names of the starter mounts (or better) in the bag and in storage.
fn starters(player: &PlayerState) -> (Vec<&str>, Vec<&str>) {
    let rules = rules();
    let names = |slots: &'_ [Option<xlqy3_shared::models::ItemSlot>]| {
        slots
            .iter()
            .flatten()
            .filter(|item| rules.is_starter_or_better(item, player.profession))
            .map(|item| rules.items.definition(&item.name).unwrap().name.as_str())
            .collect::<Vec<_>>()
    };
    (names(&player.inventory.bag), names(&player.inventory.store))
}

#[test]
fn giving_the_starter_mount_leaves_the_old_one_alone_and_gives_it_once() {
    // Arrange: the 3.0 pack used to hold a 法器 灵风 without attributes.
    let db = TestDatabase::new();
    let mut player = character("旧坐骑", BUDDHIST);
    let old = items().new_task_reward_slot("灵风", 1, 1, 0, true, 0).unwrap();
    give_bag(&mut player, old);
    db.save("account-a", &player);

    // Act
    let first = db.give_starter(false);
    let second = db.give_starter(false);

    // Assert
    let after = db.load("account-a", "旧坐骑");
    assert_eq!(starters(&after), (vec!["雷霆"], vec![]));
    let kept = after.inventory.bag.iter().flatten().find(|item| item.name == "灵风").unwrap();
    assert_eq!((kept.item_class, kept.appearance_flags), (1, 0));
    assert_eq!((first.granted_bag, second.granted_bag, second.already), (1, 0, 1));
}

#[test]
fn giving_the_starter_mount_uses_storage_when_the_bag_is_full() {
    // Arrange
    let db = TestDatabase::new();
    let mut player = character("满背包", TAOIST);
    fill_bag(&mut player);
    db.save("account-b", &player);

    // Act
    let summary = db.give_starter(false);

    // Assert
    assert_eq!(starters(&db.load("account-b", "满背包")), (vec![], vec!["幻象"]));
    assert_eq!(summary.granted_storage, 1);
}

#[test]
fn an_unopened_pack_gets_no_second_mount() {
    // Arrange
    let db = TestDatabase::new();
    let mut player = character("没开礼包", SCHOLAR);
    give_bag(&mut player, items().new_slot(crate::starter_pack::PACK_ITEM, 1).unwrap());
    db.save("account-c", &player);
    let before = db.rows();

    // Act
    let summary = db.give_starter(false);

    // Assert
    assert_eq!(summary.skipped, 1);
    assert_eq!(db.rows(), before);
}

#[test]
fn a_dry_run_of_giving_the_starter_mount_writes_nothing() {
    // Arrange
    let db = TestDatabase::new();
    db.save("account-d", &character("试运行", SCHOLAR));
    let before = db.rows();

    // Act
    let summary = db.give_starter(true);

    // Assert
    assert_eq!(summary.granted_bag, 1);
    assert_eq!(db.rows(), before);
}
