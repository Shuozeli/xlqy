use std::path::PathBuf;
use std::sync::OnceLock;

use xlqy3_shared::i18n::{outbound::localize_frame, text::contains_cjk, Locale};
use xlqy3_shared::mailbox::{MailboxAction, MailboxResult};
use xlqy3_shared::models::{ItemSlot, PlayerState, SourceReceiptContext};

use super::rules::{load, parse};
use super::*;
use crate::mailbox::{perform, send_rewards};

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| ItemCatalogue::load(&data()).expect("items"))
}

fn day(text: &str) -> i32 {
    crate::inventory::day_number(text.parse().unwrap())
}

/// Noon of a day of the server's calendar.
fn noon(text: &str) -> u64 {
    let date: chrono::NaiveDate = text.parse().unwrap();
    let noon = date.and_hms_opt(12, 0, 0).unwrap();
    let noon = noon.and_local_timezone(chrono::Local).unwrap();
    noon.timestamp_millis() as u64
}

fn gift() -> Gift {
    load(&data(), items()).expect("the gifts of this repository")[0].clone()
}

/// A character with the mail of the gift, which came on `came`.
fn mailed(came: &str) -> PlayerState {
    let gift = gift();
    let last_day = gift.last_day(day(came));
    let terms = ItemTerms {
        bound: gift.bound,
        last_day,
    };
    let mut player = PlayerState {
        name: "甲".into(),
        level: 60,
        ..PlayerState::default()
    };
    send_rewards(
        &mut player,
        gift.title.clone(),
        letter(&gift, last_day),
        source(&gift.id, terms),
        &gift.rewards(),
        noon(came) as i64,
    );
    player
}

fn claim(player: &mut PlayerState, on: &str) -> MailboxResult {
    let now = noon(on) as i64;
    perform(player, items(), MailboxAction::Claim, 1, day(on), now).result
}

fn pills(player: &PlayerState) -> Vec<&ItemSlot> {
    player.inventory.bag.iter().flatten().collect()
}

#[test]
fn the_gift_of_the_new_year_is_what_was_decided() {
    // Arrange
    let gift = gift();

    // Act
    let days: Vec<&str> = ["2026-12-31", "2027-01-01", "2027-01-03", "2027-01-04"]
        .into_iter()
        .filter(|date| gift.runs_on(day(date)))
        .collect();
    let rewards = gift.rewards();

    // Assert
    assert_eq!(days, ["2027-01-01", "2027-01-03"]);
    assert_eq!(gift.last_day(day("2027-01-01")), day("2027-01-08"));
    assert!(gift.bound);
    let item = |name: &str, count| crate::reward_grant::RewardEntry::Item {
        name: name.into(),
        count,
    };
    let four = ["嗜血丹", "聚力丹", "强命丹", "钢体丹"].map(|name| item(name, 10));
    assert_eq!(rewards[..4], four);
    assert_eq!(rewards[4..], [item("免死丹", 3)]);
}

#[test]
fn a_wrong_file_is_refused() {
    // Arrange
    let right = std::fs::read_to_string(data().join(rules::PATH)).unwrap();
    let wrong = [
        ("\"嗜血丹\"", "\"没有这种丹\""),
        ("\"嗜血丹\"", "\"聚力丹\""),
        ("\"嗜血丹\"", "\"虎影刀\""),
        ("\"count\": 3", "\"count\": 0"),
        ("\"count\": 3", "\"count\": 65535"),
        ("\"2027-01-03\"", "\"2026-01-03\""),
        ("\"2027-01-03\"", "\"2027-02-30\""),
        ("\"2027-01-03\"", "\"2027-1-3\""),
        ("\"usable_days\": 7", "\"usable_days\": 0"),
        ("\"new_year_2027\"", "\"new year\""),
        ("\"元旦礼物\"", "\" \""),
        ("\"bound\": true", "\"bound\": true, \"extra\": 1"),
        ("\"version\": 1", "\"version\": 2"),
    ];

    // Act
    let accepted: Vec<_> = wrong
        .iter()
        .filter(|(from, to)| {
            assert!(right.contains(from), "{from}");
            parse(right.replacen(from, to, 1).as_bytes(), items()).is_ok()
        })
        .collect();

    // Assert
    assert!(parse(right.as_bytes(), items()).is_ok());
    assert!(accepted.is_empty(), "{accepted:?}");
}

#[test]
fn the_letter_names_the_last_day_and_the_places() {
    // Arrange
    let gift = gift();

    // Act
    let letter = letter(&gift, day("2027-01-08"));

    // Assert
    assert!(letter.contains("2027年1月8日24点前"), "{letter}");
    assert!(
        letter.ends_with("桐柏山、巫山、洞庭湖、武当山、衡山、泰山山洞、滇池、苗疆竹林、万邪岭"),
        "{letter}"
    );
}

/// Rows of `text` in the mail window of the desktop clients: 52 half cells
/// wide, a hanzi takes two of them. English is broken between words
/// (`the_letters_of_a_holiday_gift_fit_the_window` measures it in the client).
pub(crate) fn rows(text: &str) -> usize {
    let cells = |text: &str| -> usize {
        text.chars()
            .map(|one| 1 + usize::from(!one.is_ascii()))
            .sum()
    };
    let rows_of = |line: &str| {
        if line.chars().any(|one| !one.is_ascii()) {
            return cells(line).div_ceil(52);
        }
        let (mut rows, mut used) = (1, 0);
        for word in line.split(' ') {
            if used > 0 && used + 1 + word.len() > 52 {
                (rows, used) = (rows + 1, 0);
            }
            used += usize::from(used > 0) + word.len();
        }
        rows
    };
    text.lines().map(rows_of).sum()
}

/// The window shows seven rows and cuts off the rest.
#[test]
fn every_letter_of_the_file_fits_the_window_in_both_languages() {
    // Arrange
    let gifts = load(&data(), items()).unwrap();

    // Act
    let letters = gifts.iter().flat_map(|gift| {
        let chinese = letter(gift, day("2027-12-28"));
        let mut player = mailed("2027-01-01");
        player.mailbox.mails[0].body = chinese.clone();
        let frame = crate::mailbox::status_frame(&player, MailboxResult::Ok, String::new());
        let english = localize_frame(Locale::En, frame);
        let shown = xlqy3_shared::mailbox::codec::decode_status_frame(&english).unwrap();
        [chinese, shown.mails[0].body.clone()]
    });

    // Assert
    for letter in letters {
        assert!(rows(&letter) <= 7, "{} rows: {letter}", rows(&letter));
    }
}

#[test]
fn an_english_player_reads_all_of_it_in_english() {
    // Arrange
    let player = mailed("2027-01-01");
    let frame = crate::mailbox::status_frame(&player, MailboxResult::Ok, String::new());

    // Act
    let english = localize_frame(Locale::En, frame);

    // Assert
    let shown = xlqy3_shared::mailbox::codec::decode_status_frame(&english).unwrap();
    let mail = &shown.mails[0];
    let rewards = mail.rewards.iter().map(|reward| &reward.name);
    for text in [&mail.title, &mail.body, &mail.sender]
        .into_iter()
        .chain(rewards)
    {
        assert!(!contains_cjk(text), "{text}");
    }
    assert!(
        mail.body.contains("by the end of 2027-1-8"),
        "{}",
        mail.body
    );
}

#[test]
fn a_place_stands_for_what_belongs_to_it_unless_that_allows_the_pill() {
    // Arrange
    let maps = [
        ("巫山", false),
        ("巫山秘道", false),
        ("衡山", false),
        ("衡山山洞", false),
        ("衡山山顶", true),
        ("太湖", true),
    ];

    // Act
    let places = places_without(&maps);

    // Assert
    assert_eq!(places, ["巫山", "衡山", "衡山山洞"]);
}

#[test]
fn the_terms_of_a_mail_can_be_read_again() {
    // Arrange
    let terms = ItemTerms {
        bound: true,
        last_day: 20_827,
    };

    // Act
    let read = terms_of(&source("new_year_2027", terms));
    let other = terms_of("gift_code:old_friend");
    let broken = ["holiday_gift:x", "holiday_gift:x bound=yes last_day=1"].map(terms_of);

    // Assert
    assert_eq!(read.unwrap(), Some(terms));
    assert_eq!(other.unwrap(), None);
    assert!(broken.iter().all(Result::is_err));
}

#[test]
fn the_pills_come_bound_and_with_their_last_day() {
    // Arrange
    let mut player = mailed("2027-01-02");
    let own = items().new_slot("嗜血丹", 4).unwrap();
    player.inventory.bag[0] = Some(own);
    player.inventory.normalize_source_item_order();

    // Act
    let result = claim(&mut player, "2027-01-05");

    // Assert
    assert_eq!(result, MailboxResult::Claimed);
    let pills = pills(&player);
    assert_eq!(pills.len(), 6, "the own ones stay a stack of their own");
    assert_eq!((pills[0].quantity, pills[0].bound), (4, false));
    for pill in &pills[1..] {
        assert!(pill.bound, "{}", pill.name);
        assert_eq!(pill.expires_at_day, day("2027-01-09"), "{}", pill.name);
    }
}

#[test]
fn a_second_claim_gives_nothing() {
    // Arrange
    let mut player = mailed("2027-01-01");
    claim(&mut player, "2027-01-01");

    // Act
    let again = claim(&mut player, "2027-01-01");

    // Assert
    assert_eq!(again, MailboxResult::NothingToClaim);
    assert_eq!(pills(&player).len(), 5);
}

#[test]
fn without_room_for_all_of_it_the_mail_waits() {
    for assistant_running in [false, true] {
        // Arrange: room for four of the five.
        let mut player = mailed("2027-01-01");
        let bread = items().new_slot("馒头", 1).unwrap();
        let bag = &mut player.inventory.bag;
        let room = bag.len() - 4;
        for (index, slot) in bag.iter_mut().take(room).enumerate() {
            *slot = Some(ItemSlot {
                expires_at_day: 30_000 + index as i32,
                ..bread.clone()
            });
        }
        player.inventory.normalize_source_item_order();
        player.inventory.source_receipt_context = SourceReceiptContext {
            assistant_running,
            ..SourceReceiptContext::default()
        };
        let before = format!("{:?}", player.inventory);

        // Act
        let result = claim(&mut player, "2027-01-01");

        // Assert
        assert_eq!(result, MailboxResult::Failed);
        assert_eq!(format!("{:?}", player.inventory), before);
        assert!(player.mailbox.mail(1).unwrap().claimable());

        // Act: once there is room, it comes.
        player.inventory.bag[0] = None;
        let result = claim(&mut player, "2027-01-01");

        // Assert
        assert_eq!(result, MailboxResult::Claimed);
    }
}

#[test]
fn after_its_last_day_a_mail_gives_nothing() {
    // Arrange
    let mut in_time = mailed("2027-01-01");
    let mut late = mailed("2027-01-01");

    // Act
    let on_the_last_day = claim(&mut in_time, "2027-01-08");
    let a_day_later = claim(&mut late, "2027-01-09");

    // Assert
    assert_eq!(on_the_last_day, MailboxResult::Claimed);
    assert_eq!(a_day_later, MailboxResult::NothingToClaim);
    assert!(pills(&late).is_empty());
    assert!(!late.mailbox.mail(1).unwrap().claimable());
}

#[test]
fn a_pill_works_on_its_last_day_and_can_be_thrown_away_after_it() {
    // Arrange
    let mut player = mailed("2027-01-01");
    claim(&mut player, "2027-01-01");
    let bag = xlqy3_shared::models::ItemContainer::Bag;
    let (last, after) = (day("2027-01-08"), day("2027-01-09"));
    let mut use_on = |today| {
        player.effects.item_use_cooldown = 0;
        crate::inventory::use_item(&mut player.clone(), items(), bag, 0, today)
            .map(drop)
            .map_err(|error| error.0)
    };

    // Act
    let uses = [use_on(last), use_on(after)];
    let destroy = |today| {
        crate::item_commands::destroy_from_menu(
            player.inventory.bag[0].as_ref().unwrap().discard_guard(),
            &mut player.clone(),
            items(),
            bag,
            0,
            today,
        )
    };
    let destroys = [destroy(last), destroy(after)];

    // Assert
    assert_ne!(uses[0], Err("expired"));
    assert_eq!(uses[1], Err("expired"));
    assert_eq!(destroys[0], Err("menu-destroy-bound-item"));
    assert_eq!(destroys[1], Ok(("嗜血丹".to_owned(), 10)));
}

mod game;
