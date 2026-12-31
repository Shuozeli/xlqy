use super::*;
use crate::items::ItemCatalogue;
use crate::travel_scrolls::LAND;
use std::path::Path;
use xlqy3_shared::i18n::{outbound::localize_frame, text::contains_cjk, Locale};
use xlqy3_shared::mailbox::{codec, MailboxAction, MailboxResult};

const NOW: u64 = 1_798_800_000_000;

fn items() -> ItemCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    ItemCatalogue::load(&data).expect("items")
}

fn old_player() -> PlayerState {
    PlayerState {
        name: "老玩家".into(),
        ..PlayerState::default()
    }
}

fn login(player: &mut PlayerState) -> bool {
    mail_on_login(player, TravelRules::default(), NOW).unwrap()
}

fn mails(player: &PlayerState) -> usize {
    let mails = player.mailbox.mails.iter();
    mails.filter(|mail| mail.source == SOURCE).count()
}

fn held(player: &PlayerState) -> Vec<(&str, u16, bool)> {
    let bag = player.inventory.bag.iter().flatten();
    bag.map(|item| (item.name.as_str(), item.quantity, item.bound))
        .collect()
}

#[test]
fn an_old_character_gets_one_mail_and_two_bound_scrolls() {
    // Arrange
    let items = items();
    let mut player = old_player();

    // Act
    let sent = [login(&mut player), login(&mut player)];
    let claim = MailboxAction::ClaimAll;
    crate::mailbox::perform(&mut player, &items, claim, 0, 0, NOW as i64);
    let after_claim = login(&mut player);

    // Assert
    assert_eq!(sent, [true, false]);
    assert!(!after_claim);
    assert_eq!(mails(&player), 1);
    assert_eq!(held(&player), [(TOWN, 1, true), (RANDOM, 1, true)]);
}

#[test]
fn a_closed_starter_pack_brings_them_instead_of_a_mail() {
    // Arrange
    let mut player = old_player();
    let pack = items().new_slot(crate::starter_pack::PACK_ITEM, 1).unwrap();
    player.inventory.store[3] = Some(pack);

    // Act
    let sent = login(&mut player);

    // Assert: gone without being opened, the mail comes.
    assert!(!sent && !had(&player));
    player.inventory.store[3] = None;
    assert!(login(&mut player));
}

#[test]
fn a_pack_opened_after_the_mail_holds_no_second_pair() {
    // Arrange
    let items = items();
    let contents = crate::starter_pack::open::contents_for_items(&items).unwrap();
    let names =
        |pack: &[ItemSlot]| -> Vec<String> { pack.iter().map(|item| item.name.clone()).collect() };
    let mut had_them = old_player();
    login(&mut had_them);
    let (mut full, mut rest) = (contents.clone(), contents);

    // Act
    leave_out_a_second_time(&old_player(), &mut full);
    leave_out_a_second_time(&had_them, &mut rest);

    // Assert
    let (full, rest) = (names(&full), names(&rest));
    assert!([LAND, TOWN, RANDOM]
        .iter()
        .all(|name| full.iter().any(|it| it == name)));
    assert!(rest.iter().any(|name| name == LAND));
    assert_eq!(full.len() - rest.len(), 2);
}

#[test]
fn a_full_mailbox_gets_it_when_there_is_room() {
    // Arrange
    let mut player = old_player();
    let reward = RewardEntry::Gold { amount: 1 };
    for _ in 0..MAX_MAILS {
        let rewards = std::slice::from_ref(&reward);
        let text = || "满".to_owned();
        crate::mailbox::send_rewards(&mut player, text(), text(), text(), rewards, NOW as i64);
    }

    // Act
    let sent = login(&mut player);
    player.mailbox.mails.pop();
    let later = login(&mut player);

    // Assert
    assert!(!sent && later);
}

/// What a server from before these scrolls does with a save: it reads the
/// fields it knows and writes them. The note must be among those, and not in
/// a field of its own.
#[test]
fn the_note_is_where_older_servers_keep_what_they_read() {
    // Arrange
    let mut player = old_player();
    let before = serde_json::to_value(&player).unwrap();
    login(&mut player);

    // Act
    let after = serde_json::to_value(&player).unwrap();
    let kept: PlayerState = serde_json::from_value(after.clone()).unwrap();

    // Assert
    let fields = |save: &serde_json::Value| -> Vec<String> {
        save.as_object().unwrap().keys().cloned().collect()
    };
    assert_eq!(fields(&before), fields(&after));
    assert_eq!(after["task_state"]["source_values"][SECTION][GIVEN], 1);
    assert!(had(&kept));
}

#[test]
fn neither_an_ascension_nor_a_new_day_forgets_them() {
    // Arrange
    let mut player = old_player();
    login(&mut player);

    // Act
    crate::task_state::clear_source_task_data(&mut player).unwrap();
    let again = login(&mut player);

    // Assert
    assert!(!again);
}

#[test]
fn the_letter_fits_the_window_and_is_english_for_english_players() {
    // Arrange
    let mut player = old_player();
    login(&mut player);
    let frame = crate::mailbox::status_frame(&player, MailboxResult::Ok, String::new());

    // Act
    let english = codec::decode_status_frame(&localize_frame(Locale::En, frame)).unwrap();

    // Assert
    let letter = &player.mailbox.mails[0].body;
    assert!(crate::holiday_gifts::tests::rows(letter) <= 7, "{letter}");
    let shown = &english.mails[0];
    assert!(
        crate::holiday_gifts::tests::rows(&shown.body) <= 7,
        "{}",
        shown.body
    );
    let names = shown.rewards.iter().map(|reward| &reward.name);
    for text in [&shown.title, &shown.body].into_iter().chain(names) {
        assert!(!contains_cjk(text), "{text}");
    }
}
