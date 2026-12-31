use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use xlqy3_shared::i18n::{outbound::localize_frame, text::contains_cjk, Locale};
use xlqy3_shared::mailbox::codec;
use xlqy3_shared::models::{AscClass, ItemSlot};

use super::code::{generate, hash_typed};
use super::*;
use crate::db;
use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| ItemCatalogue::load(&data()).expect("items"))
}

fn rules() -> GiftRules {
    GiftRules::load(&data(), items()).expect("the rules of this repository")
}

/// Someone who opened the starter pack of 2.0 and left.
fn newcomer(name: &str) -> PlayerState {
    let mut player = PlayerState {
        name: name.into(),
        level: 80,
        asc_class: AscClass::Third,
        gold: 1_000_000,
        item_gold: 100_000,
        online_time_secs: 1_800,
        ..PlayerState::default()
    };
    player.inventory.equip[8] = Some(ItemSlot {
        name: "灵风".into(),
        kind: crate::pet_mount::MOUNT_KIND,
        enchant: 14,
        quantity: 1,
        ..ItemSlot::default()
    });
    player
}

fn veteran(name: &str) -> PlayerState {
    PlayerState {
        level: 95,
        asc_class: AscClass::Fourth,
        online_time_secs: 3_600 * 200,
        ..newcomer(name)
    }
}

struct Saves {
    directory: PathBuf,
}

impl Saves {
    /// A 2.0 save with `characters`, and room for the one of 3.0.
    fn with(characters: &[(&str, PlayerState)]) -> Self {
        let directory = std::env::temp_dir().join(format!("xlqy-gift-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let saves = Self { directory };
        for (account, player) in characters {
            db::save_player(&saves.url("old"), account, player).unwrap();
        }
        let old = rusqlite::Connection::open(saves.path("old.sqlite3")).unwrap();
        old.pragma_update(None, "user_version", 3).unwrap();
        saves
    }

    fn path(&self, file: &str) -> PathBuf {
        self.directory.join(file)
    }

    fn url(&self, save: &str) -> String {
        format!("sqlite:{}", self.path(&format!("{save}.sqlite3")).display())
    }

    fn make(&self, dry_run: bool) -> anyhow::Result<String> {
        issue::make(
            &self.url("new"),
            &rules(),
            &self.path("old.sqlite3"),
            issue::Files {
                codes: &self.path("codes.csv"),
                claims: &self.path("claims.txt"),
            },
            dry_run,
        )
    }

    /// The password column of an account of 2.0, as it is given.
    fn set_password(&self, account: &str, stored: &str) {
        let old = rusqlite::Connection::open(self.path("old.sqlite3")).unwrap();
        old.execute(
            "INSERT INTO accounts (account, password) VALUES (?1, ?2)
             ON CONFLICT (account) DO UPDATE SET password = excluded.password",
            [account, stored],
        )
        .unwrap();
    }

    fn stored(&self) -> Vec<StoredCode> {
        db::gift_codes::load(&self.url("new")).unwrap()
    }
}

impl Drop for Saves {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn a_code_is_read_however_it_is_typed() {
    // Arrange
    let expected = hash_typed("0123-4567-89AB-CDEF");

    // Act
    let typed = [
        "0123456789abcdef",
        " 0123 4567 89ab cdef\n",
        "O123－4567－89AB－CDEF",
        "oI23-4567-89ab-cdef",
    ]
    .map(hash_typed);

    // Assert
    assert!(expected.is_some());
    assert!(typed.iter().all(|hash| *hash == expected), "{typed:?}");
}

#[test]
fn what_cannot_be_a_code_is_refused() {
    let flood = "0".repeat(100_000);
    for typed in ["", "0123", "0123-4567-89AB-CDEF-0", "仙侣奇缘", &flood] {
        assert_eq!(hash_typed(typed), None, "{typed:.20}");
    }
}

#[test]
fn a_new_code_can_be_read_back_and_is_new() {
    // Arrange
    let mut rng = rand::thread_rng();

    // Act
    let codes: HashSet<String> = (0..1_000).map(|_| generate(&mut rng)).collect();

    // Assert
    assert_eq!(codes.len(), 1_000);
    assert!(codes
        .iter()
        .all(|code| code.len() == 19 && hash_typed(code).is_some()));
}

#[test]
fn who_only_looked_in_gets_no_code() {
    // Arrange: two characters, each with what 2.0 gave everybody.
    let rules = rules();
    let characters = [newcomer("甲"), newcomer("乙")];

    // Act
    let past = Past::of(&characters, rules.free_money_per_character);

    // Assert
    assert_eq!(
        past,
        Past {
            online_hours: 1,
            ..Past::default()
        }
    );
    let alone = Past::of(&characters[..1], rules.free_money_per_character);
    assert!(!rules.deserves(&alone));
}

#[test]
fn the_past_is_read_from_all_characters() {
    // Arrange: one played long and climbed, the other saved and enhanced.
    let mut climber = veteran("甲");
    climber.tower.all_time_best_floor = 21;
    let mut saver = newcomer("乙");
    saver.store_gold = 5_000_000;
    let slot = |kind, enchant, pet_aptitude| ItemSlot {
        kind,
        enchant,
        pet_aptitude,
        quantity: 1,
        ..ItemSlot::default()
    };
    saver.inventory.equip[0] = Some(slot(1, 7, 0));
    saver.inventory.equip[1] = Some(slot(2, 5, 0));
    saver.inventory.equip[9] = Some(slot(crate::pet_mount::PET_KIND, 9, 6));

    // Act
    let past = Past::of(&[climber, saver], 1_000_000);

    // Assert: 14 stars of the mount and 9 of the pet do not count.
    assert_eq!(
        past,
        Past {
            online_hours: 200,
            tower_floor: 21,
            enhance_stars: 12,
            pet_aptitude: 6,
            saved_wan: 500,
        }
    );
}

fn gold_and(rules: &GiftRules, past: Past) -> (u64, HashMap<String, u32>) {
    let mut gold = 0;
    let mut items = HashMap::new();
    for reward in rules.gift(&past) {
        match reward {
            RewardEntry::Gold { amount } => gold += amount,
            RewardEntry::Item { name, count } => assert_eq!(items.insert(name, count), None),
            other => panic!("{other:?}"),
        }
    }
    (gold, items)
}

#[test]
fn different_pasts_get_different_gifts() {
    // Arrange
    let rules = rules();
    let nobody = Past::default();
    let climber = Past {
        tower_floor: 21,
        ..nobody
    };
    let smith = Past {
        enhance_stars: 54,
        ..nobody
    };

    // Act
    let [base, climber, smith] = [nobody, climber, smith].map(|past| gold_and(&rules, past));

    // Assert: each gets more of what they did.
    assert_eq!(base, (200_000, HashMap::from([("天兽令".to_owned(), 1)])));
    assert_eq!(climber.1, HashMap::from([("天兽令".to_owned(), 8)]));
    assert_eq!(
        smith.1,
        HashMap::from([("天兽令".to_owned(), 1), ("强化宝石".to_owned(), 18)])
    );
}

#[test]
fn a_gift_has_a_limit() {
    // Arrange
    let rules = rules();
    let everything = Past {
        online_hours: u32::MAX,
        tower_floor: u32::MAX,
        enhance_stars: u32::MAX,
        pet_aptitude: u32::MAX,
        saved_wan: u32::MAX,
    };

    // Act
    let (gold, items) = gold_and(&rules, everything);

    // Assert
    assert_eq!(gold, 200_000 + 3_000_000 + 2_000_000);
    assert_eq!(items["天兽令"], 1 + 20 + 10 + 5);
    assert_eq!(items["强化宝石"], 30);
}

#[test]
fn the_letter_tells_only_what_there_is_to_tell() {
    // Arrange
    let past = Past {
        online_hours: 47,
        tower_floor: 20,
        ..Past::default()
    };

    // Act
    let letter = past.letter();

    // Assert
    let lines: Vec<&str> = letter.lines().collect();
    assert_eq!(lines[1..3], ["在线47小时", "通天塔到过第20层"]);
    assert_eq!(lines.len(), 4);
}

#[test]
fn the_letter_is_read_in_english() {
    // Arrange: every line there can be.
    let past = Past {
        online_hours: 47,
        tower_floor: 20,
        enhance_stars: 21,
        pet_aptitude: 10,
        saved_wan: 1_162,
    };
    let mut status = codec::MailboxStatus::default();
    status.mails.push(codec::MailView {
        title: "老玩家回归礼".into(),
        body: past.letter(),
        ..Default::default()
    });

    // Act
    let sent = localize_frame(Locale::En, codec::status_frame(&status));

    // Assert
    let mail = codec::decode_status_frame(&sent).unwrap().mails.remove(0);
    let text = format!("{}\n{}", mail.title, mail.body);
    assert!(!contains_cjk(&text), "{text}");
    assert_eq!(mail.body.lines().count(), 7, "{text}");
    assert!(text.contains("47") && text.contains("1162"), "{text}");
}

#[test]
fn rules_that_make_no_sense_are_refused() {
    // Arrange
    let good = std::fs::read_to_string(data().join("operations/old_player_gifts.json")).unwrap();
    let cases = [
        ("\"强化宝石\"", "\"没有这个\"", "a gift that does not exist"),
        ("\"old_friend\"", "\"nobody\"", "an unknown title"),
        ("\"every\": 15", "\"every\": 0", "one for nothing"),
        ("\"max\": 2000", "\"max\": 0", "a line without effect"),
        ("\"max\": 2000", "\"most\": 2000", "a misspelt field"),
    ];
    for (from, to, what) in cases {
        let bad = good.replace(from, to);
        assert_ne!(bad, good, "{what}");

        // Act
        let read = GiftRules::parse(bad.as_bytes(), items());

        // Assert
        assert!(read.is_err(), "{what}");
    }
}

#[test]
fn codes_are_made_once_and_the_old_save_stays_as_it_is() {
    // Arrange: one account with two characters, and one that only looked in.
    let saves = Saves::with(&[
        ("old-a", veteran("甲")),
        ("old-a", newcomer("乙")),
        ("old-b", newcomer("丙")),
    ]);
    let old = std::fs::read(saves.path("old.sqlite3")).unwrap();

    // Act
    let summary = saves.make(false).unwrap();
    let again = saves.make(false);

    // Assert
    assert!(summary.contains("accounts=2 codes=1"), "{summary}");
    assert!(!summary.contains("old-a") && !summary.contains('甲'));
    assert!(again.is_err());
    assert_eq!(std::fs::read(saves.path("old.sqlite3")).unwrap(), old);

    let table = std::fs::read_to_string(saves.path("codes.csv")).unwrap();
    let row: Vec<&str> = table.lines().nth(1).unwrap().split(',').collect();
    assert_eq!(row[..2], ["\"old-a\"", "\"甲\""]);
    let stored = saves.stored();
    assert_eq!(stored.len(), 1);
    assert_eq!(Some(&stored[0].hash), hash_typed(row[2]).as_ref());
    assert_eq!(stored[0].past.online_hours, 200);
    assert_eq!(stored[0].redeemed_by, None);
}

#[test]
fn a_dry_run_writes_nothing() {
    // Arrange
    let saves = Saves::with(&[("old-a", veteran("甲"))]);

    // Act
    let summary = saves.make(true).unwrap();

    // Assert
    assert!(summary.contains("DRY RUN"), "{summary}");
    assert!(!saves.path("codes.csv").exists());
    assert!(!saves.path("new.sqlite3").exists());
}

#[test]
fn codes_nobody_could_read_do_not_count() {
    // Arrange: the file is there already, perhaps with codes in it.
    let saves = Saves::with(&[("old-a", veteran("甲"))]);
    std::fs::write(saves.path("codes.csv"), "keep me").unwrap();

    // Act
    let made = saves.make(false);

    // Assert
    assert!(made.is_err());
    assert_eq!(saves.stored(), []);
    let kept = std::fs::read_to_string(saves.path("codes.csv")).unwrap();
    assert_eq!(kept, "keep me");
}

#[test]
fn a_name_is_never_a_formula() {
    // Arrange
    let saves = Saves::with(&[("=1+1", veteran("a\"b"))]);

    // Act
    saves.make(false).unwrap();

    // Assert
    let table = std::fs::read_to_string(saves.path("codes.csv")).unwrap();
    let row = table.lines().nth(1).unwrap();
    assert!(row.starts_with("\"'=1+1\",\"a\"\"b\","), "{row}");
}

#[test]
fn an_old_player_gets_his_code_for_his_old_password() {
    // Arrange: one played long, one only looked in; one password was stored
    // before 2.0 hashed them.
    let saves = Saves::with(&[("old-a", veteran("甲")), ("old-b", newcomer("乙"))]);
    saves.set_password(
        "old-a",
        &engine_persist::password::hash("his secret").unwrap(),
    );
    saves.set_password("old-b", "plain");
    saves.make(false).unwrap();
    let claims = Claims::load(&saves.path("claims.txt")).unwrap();

    // Act
    let answer = claims.ask("old-a", "his secret");
    let others = [
        ("old-a", "guess"),
        ("nobody", "his secret"),
        ("old-b", "plain"),
    ]
    .map(|(account, password)| claims.ask(account, password));

    // Assert
    let Answer::Code { code, gift } = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(hash_typed(&code).as_ref(), Some(&saves.stored()[0].hash));
    assert!(gift.contains("钱×2200000"), "{gift}");
    assert_eq!(
        others,
        [Answer::WrongLogin, Answer::WrongLogin, Answer::NoGift]
    );
    let file = std::fs::read_to_string(saves.path("claims.txt")).unwrap();
    assert!(!file.contains("his secret") && !file.contains("plain"));
}

#[test]
fn a_list_that_is_broken_is_refused() {
    // Arrange
    let saves = Saves::with(&[("old-a", veteran("甲"))]);
    saves.set_password(
        "old-a",
        &engine_persist::password::hash("his secret").unwrap(),
    );
    saves.make(false).unwrap();
    let good = std::fs::read_to_string(saves.path("claims.txt")).unwrap();
    let line = good.lines().nth(1).unwrap();
    let broken = [
        String::new(),
        format!("{good}{line}\n"),
        format!("{good}old-c\tplain password\t\t\n"),
        format!("{good}old-c\n"),
    ];

    // Act
    let read = broken.map(|text| {
        std::fs::write(saves.path("claims.txt"), text).unwrap();
        Claims::load(&saves.path("claims.txt")).is_ok()
    });

    // Assert
    assert_eq!(read, [false; 4]);
}

#[test]
fn a_list_that_cannot_be_written_leaves_no_codes_behind() {
    // Arrange
    let saves = Saves::with(&[("old-a", veteran("甲"))]);
    std::fs::write(saves.path("claims.txt"), "keep me").unwrap();

    // Act
    let made = saves.make(false);

    // Assert
    assert!(made.is_err());
    assert_eq!(saves.stored(), []);
    assert!(!saves.path("codes.csv").exists());
}

fn past(online_hours: u32) -> Past {
    Past {
        online_hours,
        ..Past::default()
    }
}

fn stored(code: &str, hours: u32, redeemed_by: Option<&str>) -> StoredCode {
    StoredCode {
        hash: hash_typed(code).unwrap(),
        batch: "2.0".into(),
        past: past(hours),
        redeemed_by: redeemed_by.map(str::to_owned),
    }
}

const FIRST: &str = "0000-0000-0000-0001";
const SECOND: &str = "0000-0000-0000-0002";
const THIRD: &str = "0000-0000-0000-0003";

#[test]
fn a_code_is_used_once_and_an_account_uses_one() {
    // Arrange: "a" used its code before the server started.
    let rows = vec![
        stored(FIRST, 10, Some("a")),
        stored(SECOND, 10, None),
        stored(THIRD, 20, None),
    ];
    let mut codes = GiftCodes::new(rules(), rows);
    let mut take = |code: &str, account: &str| codes.take(&hash_typed(code).unwrap(), account);

    // Act
    let results = [
        take(FIRST, "b"),
        take(SECOND, "a"),
        take(SECOND, "b"),
        take(SECOND, "c"),
        take(THIRD, "b"),
        take("0000-0000-0000-0009", "c"),
        take(THIRD, "c"),
    ];

    // Assert
    assert_eq!(
        results,
        [
            Err(Refusal::Used),
            Err(Refusal::AccountServed),
            Ok(past(10)),
            Err(Refusal::Used),
            Err(Refusal::AccountServed),
            Err(Refusal::Unknown),
            Ok(past(20)),
        ]
    );
}
