use std::path::PathBuf;

use xlqy3_shared::item_ledger::{self, Kind};
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::book::Book;
use super::query::{Filter, Found, Line, Reader};
use super::*;

const SWORD: u8 = 1;
const MEDICINE: u8 = 10;

struct Rig {
    folder: PathBuf,
    book: Book,
}

impl Rig {
    fn new() -> Self {
        Self::with(LedgerRules::default())
    }

    fn with(rules: LedgerRules) -> Self {
        let folder = std::env::temp_dir().join(format!("xlqy3-ledger-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let book = Book::open(&folder.join("ledger.sqlite3"), rules).unwrap();
        Self { folder, book }
    }

    fn save(&mut self, saves: Vec<SavedSteps>) {
        self.book.write(vec![Note::Saved(saves)]).unwrap();
    }

    fn reader(&self) -> Reader {
        Reader::open(&self.folder.join("ledger.sqlite3")).unwrap()
    }

    fn find(&self, filter: Filter) -> Found {
        self.reader().find(&filter, 100).unwrap()
    }

    /// `item` of `name`: amount, times, balance and source of each line.
    fn lines(&self, name: &str, item: &str) -> Vec<(i64, i64, i64, String)> {
        let filter = Filter {
            character: Some(name.into()),
            item: Some(item.into()),
            ..Filter::default()
        };
        let lines = self.find(filter).lines.into_iter();
        lines
            .map(|line| (line.amount, line.times, line.balance, line.source))
            .collect()
    }

    fn restart(&mut self) {
        let path = self.folder.join("ledger.sqlite3");
        self.book = Book::open(&path, LedgerRules::default()).unwrap();
    }

    fn sql(&self, sql: &str) {
        let conn = rusqlite::Connection::open(self.folder.join("ledger.sqlite3")).unwrap();
        conn.execute_batch(sql).unwrap();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn stack(name: &str, quantity: u16) -> Option<ItemSlot> {
    Some(ItemSlot {
        name: name.into(),
        quantity,
        kind: MEDICINE,
        ..ItemSlot::default()
    })
}

fn sword(uid: u64, enchant: u8) -> Option<ItemSlot> {
    Some(ItemSlot {
        name: "青锋剑".into(),
        quantity: 1,
        kind: SWORD,
        item_uid: uid,
        enchant,
        ..ItemSlot::default()
    })
}

/// In the world for a while: the ledger has its first entry.
fn known(rig: &mut Rig, name: &str) -> PlayerState {
    let mut player = PlayerState {
        name: name.into(),
        gold: 1_000,
        ..PlayerState::default()
    };
    player.inventory.bag = vec![None; 10].into();
    player.end_step(Some(&Bag::default()));
    rig.save(vec![saved(&mut player)]);
    player
}

fn change(player: &mut PlayerState, cause: Cause, work: impl FnOnce(&mut PlayerState)) {
    item_ledger::work_starts(&player.name, cause);
    work(player);
    player.end_step(Some(&Bag::default()));
    item_ledger::work_is_done();
}

/// What the next save has of it.
fn saved(player: &mut PlayerState) -> SavedSteps {
    SavedSteps {
        name: player.name.clone(),
        steps: player.clone().take_steps(Some(&Bag::default())),
        ..SavedSteps::default()
    }
}

fn line(amount: i64, times: i64, balance: i64, source: &str) -> (i64, i64, i64, String) {
    (amount, times, balance, source.into())
}

#[test]
fn every_step_of_a_save_has_its_own_source() {
    // Arrange
    let mut rig = Rig::new();
    let mut player = known(&mut rig, "甲");

    // Act
    change(
        &mut player,
        Cause::of(Kind::Kill, "水鬼@黄泉路"),
        |player| {
            player.inventory.bag[0] = stack("寻宝锄", 3);
        },
    );
    change(&mut player, Kind::UseItem.into(), |player| {
        player.inventory.bag[0] = stack("寻宝锄", 2);
    });
    let save = saved(&mut player);
    rig.save(vec![save]);

    // Assert
    assert_eq!(
        rig.lines("甲", "寻宝锄"),
        [
            line(3, 1, 3, "击杀：水鬼@黄泉路"),
            line(-1, 1, 2, "使用物品")
        ]
    );
}

#[test]
fn a_change_nobody_explains_is_written_with_the_last_action() {
    // Arrange
    let mut rig = Rig::new();
    let mut player = known(&mut rig, "甲");
    change(&mut player, Kind::Craft.into(), |_| {});

    // Act: outside any piece of work.
    player.gold += 5;
    let save = saved(&mut player);
    rig.save(vec![save]);

    // Assert
    assert_eq!(
        rig.lines("甲", "仙币"),
        [
            line(1_000, 1, 1_000, "账本开始时已有"),
            line(5, 1, 1_005, "来源不明（上一步：制造）")
        ]
    );
}

#[test]
fn equal_entries_of_one_minute_become_one() {
    // Arrange
    let mut rig = Rig::with(LedgerRules {
        // Longer than this test can take.
        merge_seconds: 1_000_000_000,
        ..LedgerRules::default()
    });
    let mut player = known(&mut rig, "甲");

    // Act
    for count in 1..=4 {
        change(&mut player, Kind::Pickup.into(), |player| {
            player.inventory.bag[0] = stack("草药", count);
        });
        let save = saved(&mut player);
        rig.save(vec![save]);
    }

    // Assert
    assert_eq!(rig.lines("甲", "草药"), [line(4, 4, 4, "捡起")]);
    assert_eq!(rig.book.totals().1, 3);
}

#[test]
fn the_same_save_twice_counts_once() {
    // Arrange
    let mut rig = Rig::new();
    let mut player = known(&mut rig, "甲");
    change(&mut player, Kind::Mail.into(), |player| player.gold += 7);
    let steps = saved(&mut player).steps;
    let again = |steps: &Vec<Step>| SavedSteps {
        name: "甲".into(),
        steps: steps.clone(),
        ..SavedSteps::default()
    };

    // Act
    rig.save(vec![again(&steps)]);
    rig.save(vec![again(&steps)]);

    // Assert
    assert_eq!(rig.lines("甲", "仙币")[1..], [line(7, 1, 1_007, "邮件")]);
}

#[test]
fn the_warehouse_is_a_move_and_no_gain() {
    // Arrange
    let mut rig = Rig::new();
    let mut player = known(&mut rig, "甲");
    change(&mut player, Kind::ShopBuy.into(), |player| {
        player.inventory.bag[0] = stack("草药", 8);
    });

    // Act
    change(&mut player, Kind::Warehouse.into(), |player| {
        player.inventory.bag[0] = stack("草药", 3);
        player.inventory.store = vec![stack("草药", 5)].into();
        player.gold -= 100;
        player.store_gold += 100;
    });
    let save = saved(&mut player);
    rig.save(vec![save]);

    // Assert
    let moved = |item: &str| {
        let filter = Filter {
            item: Some(item.into()),
            source: Some("仓库".into()),
            ..Filter::default()
        };
        let found = rig.find(filter);
        let lines = found.lines.iter();
        lines
            .map(|line| (line.amount, line.moved, line.balance))
            .collect::<Vec<_>>()
    };
    assert_eq!(moved("草药"), [(0, 5, 8)]);
    assert_eq!(moved("仙币"), [(0, 100, 1_000)]);
}

#[test]
fn one_piece_keeps_its_number_when_it_is_traded_and_enhanced() {
    // Arrange
    let mut rig = Rig::new();
    let (mut giver, mut taker) = (known(&mut rig, "甲"), known(&mut rig, "乙"));
    change(
        &mut giver,
        Cause::of(Kind::Kill, "剑魔@剑冢"),
        |player| {
            player.inventory.bag[2] = sword(7, 0);
        },
    );
    change(&mut giver, Kind::Forge.into(), |player| {
        player.inventory.bag[2] = sword(7, 9);
    });

    // Act: one piece of work, with the giver saved second. The taker's save
    // gives the sword another number.
    item_ledger::work_starts("甲", Cause::with(Kind::Trade, "乙"));
    taker.inventory.bag[0] = sword(31, 9);
    taker.end_step(Some(&Bag::default()));
    giver.inventory.bag[2] = None;
    giver.end_step(Some(&Bag::default()));
    item_ledger::work_is_done();
    let saves = vec![saved(&mut taker), saved(&mut giver)];
    rig.save(saves);

    // Assert
    let of_giver = rig.find(Filter {
        character: Some("甲".into()),
        item: Some("青锋剑".into()),
        ..Filter::default()
    });
    let instance = of_giver.lines[0].instance;
    let life = rig.find(Filter {
        instance,
        ..Filter::default()
    });
    let life: Vec<_> = life
        .lines
        .iter()
        .map(|line| {
            (
                &*line.who,
                line.amount,
                &*line.source,
                line.other.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        life,
        [
            ("甲", 1, "击杀：剑魔@剑冢", None),
            ("甲", 0, "强化", None),
            ("甲", -1, "交易", Some("乙")),
            ("乙", 1, "交易", Some("甲")),
        ]
    );
    let now = rig.reader().instance(instance.unwrap()).unwrap().unwrap();
    assert_eq!((now.owner.as_deref(), &*now.look), (Some("乙"), "+9"));
}

#[test]
fn what_the_ledger_missed_in_a_crash_is_a_gap_at_the_next_login() {
    // Arrange: this save got into storage, but not into the ledger.
    let mut rig = Rig::new();
    let mut player = known(&mut rig, "甲");
    change(&mut player, Kind::Trade.into(), |player| player.gold += 50);
    drop(saved(&mut player));
    rig.restart();

    // Act
    let mut back = PlayerState {
        trail: Default::default(),
        ..player.clone()
    };
    back.end_step(Some(&Bag::default()));
    change(&mut back, Kind::Login.into(), |player| player.gold += 1);
    let save = saved(&mut back);
    rig.save(vec![save]);

    // Assert
    assert_eq!(
        rig.lines("甲", "仙币")[1..],
        [
            line(50, 1, 1_050, "账本缺口（上线时发现）"),
            line(1, 1, 1_051, "登录")
        ]
    );
}

#[test]
fn nothing_is_written_when_the_file_already_agrees() {
    // Arrange
    let mut rig = Rig::new();
    let mut player = known(&mut rig, "甲");
    change(&mut player, Kind::Pickup.into(), |player| {
        player.inventory.bag[0] = stack("草药", 2);
        player.inventory.bag[1] = sword(7, 3);
    });
    let save = saved(&mut player);
    rig.save(vec![save]);
    let before = rig.find(Filter::default()).all;
    rig.restart();

    // Act
    player.trail = Default::default();
    player.end_step(Some(&Bag::default()));
    let save = saved(&mut player);
    rig.save(vec![save]);

    // Assert
    assert_eq!(rig.find(Filter::default()).all, before);
}

#[test]
fn a_new_character_with_an_old_name_is_somebody_else() {
    // Arrange
    let mut rig = Rig::new();
    known(&mut rig, "甲");

    // Act
    rig.book.write(vec![Note::Created("甲".into())]).unwrap();
    known(&mut rig, "甲");

    // Assert
    let who = |line: Line| (line.who, line.source);
    let lines = rig.find(Filter {
        character: Some("甲".into()),
        ..Filter::default()
    });
    let lines: Vec<_> = lines.lines.into_iter().map(who).collect();
    assert_eq!(
        lines,
        [
            ("甲#1".into(), "账本开始时已有".into()),
            ("甲".into(), "新角色".into())
        ]
    );
}

#[test]
fn a_renamed_character_keeps_its_entries() {
    // Arrange
    let mut rig = Rig::new();
    let mut player = known(&mut rig, "甲");
    player.name = "丙".into();
    change(&mut player, Kind::UseItem.into(), |player| {
        player.gold -= 10
    });

    // Act
    let renamed = Note::Renamed {
        old: "甲".into(),
        new: "丙".into(),
    };
    let save = saved(&mut player);
    rig.book
        .write(vec![renamed, Note::Saved(vec![save])])
        .unwrap();

    // Assert
    assert_eq!(rig.lines("甲", "仙币"), []);
    assert_eq!(
        rig.lines("丙", "仙币"),
        [
            line(1_000, 1, 1_000, "账本开始时已有"),
            line(-10, 1, 990, "使用物品")
        ]
    );
}

#[test]
fn everything_older_than_90_days_goes_in_small_steps() {
    // Arrange: 甲 was deleted long ago, and 乙 is still playing.
    const DAY: u64 = 86_400;
    let mut rig = Rig::with(LedgerRules {
        delete_at_once: 2,
        ..LedgerRules::default()
    });
    known(&mut rig, "甲");
    let mut player = known(&mut rig, "乙");
    for count in 1..=5 {
        let cause = Cause::of(Kind::Pickup, count.to_string());
        change(&mut player, cause, |player| {
            player.inventory.bag[0] = stack("草药", count);
        });
    }
    let save = saved(&mut player);
    rig.save(vec![save]);
    let now_ms = now_ms();
    let old = now_ms / 1_000 - 90 * DAY;
    rig.sql(&format!(
        "UPDATE entry SET at = {} WHERE id <= 6; UPDATE entry SET at = {} WHERE id = 7;
         UPDATE who SET used_day = {} WHERE name = '甲';",
        old - 60,
        old + 60,
        old / DAY - 1
    ));
    let mut left = Vec::new();

    // Act
    while rig.book.delete_old(now_ms).unwrap() {
        left.push(rig.find(Filter::default()).all);
    }

    // Assert
    assert_eq!(left[..3], [5, 3, 1]);
    assert_eq!(rig.lines("乙", "草药"), [line(1, 1, 5, "捡起：5")]);
    assert!(!rig.reader().knows_character("甲").unwrap());
    assert!(rig.reader().knows_character("乙").unwrap());
}

#[test]
fn the_days_most_successful_come_first_with_their_sources() {
    // Arrange
    let mut rig = Rig::new();
    let (mut few, mut many) = (known(&mut rig, "甲"), known(&mut rig, "乙"));
    let herbs = |count| {
        move |player: &mut PlayerState| {
            player.inventory.bag[0] = stack("草药", count);
        }
    };
    change(&mut few, Kind::Pickup.into(), herbs(2));
    change(&mut many, Kind::Mail.into(), herbs(3));
    change(&mut many, Kind::Gather.into(), herbs(9));
    change(&mut many, Kind::Craft.into(), herbs(8));
    let saves = vec![saved(&mut few), saved(&mut many)];
    rig.save(saves);

    // Act
    let top = rig.reader().top(&Filter {
        item: Some("草药".into()),
        ..Filter::default()
    });

    // Assert
    let top = top.unwrap();
    let totals: Vec<_> = top
        .iter()
        .map(|it| (&*it.who, it.gained, it.lost))
        .collect();
    assert_eq!(totals, [("乙", 9, 1), ("甲", 2, 0)]);
    let sources: Vec<_> = top[0].sums.iter().map(|sum| &*sum.source).collect();
    assert_eq!(sources, ["采集", "邮件", "制造"]);
}

#[test]
fn a_full_queue_waits_for_nobody_and_shows_as_a_gap() {
    // Arrange: a ledger whose thread does nothing.
    let (queue, notes) = mpsc::sync_channel(1);
    let ledger = ItemLedger {
        path: PathBuf::new(),
        queue,
        left: Mutex::default(),
        counts: Arc::default(),
    };
    let batch = |gold| {
        let mut player = PlayerState {
            name: "甲".into(),
            gold,
            ..PlayerState::default()
        };
        let rows = crate::storage_snapshot::CharacterRows {
            account: "account-a".into(),
            revision_hint: 1,
            steps: player.take_steps(None),
            player,
            v3_record: None,
        };
        let mut batch = SnapshotBatch::default();
        let key = ("account-a".to_owned(), "甲".to_owned());
        batch.characters.insert(key, rows);
        batch
    };

    // Act
    for gold in 1..=3 {
        ledger.saved(&batch(gold));
    }
    let first = notes.try_recv();
    ledger.saved(&batch(4));
    let after = notes.try_recv();

    // Assert
    let missed = |message| match message {
        Ok(Message::Note(Note::Saved(saves))) => saves[0].missed,
        _ => panic!("no save came"),
    };
    assert_eq!(ledger.lost(), 2);
    assert!(!missed(first));
    assert!(missed(after));
}

#[test]
fn the_thread_writes_what_was_saved_and_ends_with_the_ledger() {
    // Arrange
    let rig = Rig::new();
    let url = format!("sqlite://{}/save.sqlite3", rig.folder.display());
    let ledger = start(&url, LedgerRules::default()).unwrap().unwrap();

    // Act
    created(&url, "甲");
    let written = ledger.written(Duration::from_secs(20));

    // Assert
    assert!(written);
    assert!(ledger.path().ends_with("save.item_ledger.sqlite3"));
    let reader = Reader::open(ledger.path()).unwrap();
    assert!(reader.knows_character("甲").unwrap());
    drop(ledger);
    assert!(of(&url).is_none());
}

#[cfg(unix)]
#[test]
fn only_the_user_of_the_server_can_read_the_files() {
    use std::os::unix::fs::PermissionsExt;
    // Arrange
    let rig = Rig::new();

    // Act
    let files: Vec<_> = std::fs::read_dir(&rig.folder)
        .unwrap()
        .map(|file| file.unwrap().metadata().unwrap().permissions().mode())
        .collect();

    // Assert: the ledger, and what SQLite keeps beside it.
    assert!(files.len() >= 2, "{files:?}");
    assert!(files.iter().all(|mode| mode & 0o077 == 0), "{files:?}");
}

#[test]
fn a_save_in_memory_has_no_ledger() {
    // Act
    let ledger = start("sqlite::memory:", LedgerRules::default()).unwrap();

    // Assert
    assert!(ledger.is_none());
}

#[test]
fn every_source_has_a_text_of_its_own() {
    // Act
    let texts: HashSet<_> = Kind::ALL.into_iter().map(labels::kind).collect();

    // Assert
    assert_eq!(texts.len(), Kind::ALL.len());
}
