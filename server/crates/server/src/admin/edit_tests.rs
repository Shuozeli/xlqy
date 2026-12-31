//! What a command does to one character.

use xlqy3_shared::mailbox::{MailAttachment, NewMail, MAX_MAILS};
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::edit::{give, remove, undo, Gift, Outcome};
use super::places::{Character, Place};
use super::rig_tests::{full_character, items, open_parts, ITEM, NOW_MS};

const ALL: u64 = u64::MAX;

fn plain(quantity: u16) -> ItemSlot {
    items().new_slot(ITEM, quantity).unwrap()
}

/// Everything a character has, to compare. The order of the bag of 3.0 and
/// the counter for new numbers do not matter to anybody.
fn belongings(character: &Character) -> String {
    let mut character = Character {
        player: character.player.clone(),
        record: character.record.clone(),
    };
    if let Some(record) = &mut character.record {
        record.bag.equip_bag.sort_by_key(|piece| piece.item_uid);
        record.bag.item_bag.sort_by_key(|stack| stack.item_uid);
        record.bag.next_uid = 0;
    }
    let bag = character.record.as_ref().map(|record| &record.bag);
    let (inventory, mailbox) = (&character.player.inventory, &character.player.mailbox);
    format!("{inventory:#?}\n{mailbox:#?}\n{bag:#?}")
}

fn undone(character: &mut Character, done: &Outcome) -> Outcome {
    let open = open_parts(done);
    undo(character, ITEM, &open, items(), 2, NOW_MS)
}

fn gift(count: u32) -> Gift {
    Gift {
        change: 1,
        item: ITEM.into(),
        count,
        title: "补发".into(),
        text: String::new(),
    }
}

/// Take every attachment of the mail `id`, as a player does.
fn claim(player: &mut PlayerState, id: u64, stack: ItemSlot) {
    player.mailbox.mail_mut(id).unwrap().claimed = true;
    assert!(crate::inventory::add_to_bag(&mut player.inventory, items(), stack).is_ok());
}

#[test]
fn every_place_is_found_and_emptied() {
    // Arrange
    let mut character = full_character();
    let mut places: Vec<Place> = character.spots(ITEM).iter().map(|s| s.place).collect();
    places.dedup();
    let before = character.count(ITEM);

    // Act
    let outcome = remove(&mut character, ITEM, ALL);

    // Assert
    assert_eq!(places, Place::ALL);
    assert_eq!((outcome.before, outcome.after), (before, 0));
    assert_eq!(character.count(ITEM), 0);
}

#[test]
fn taking_everything_away_and_back_leaves_no_trace() {
    // Arrange
    let mut character = full_character();
    character.player.inventory.trade[0] = None;
    character.player.inventory.pending_pick_items.clear();
    let before = belongings(&character);

    // Act
    let removed = remove(&mut character, ITEM, ALL);
    let between = belongings(&character);
    let back = undone(&mut character, &removed);

    // Assert
    assert_ne!(between, before);
    assert_eq!(belongings(&character), before);
    assert_eq!((back.short, back.no_room), (0, 0));
    assert_eq!(back.after, removed.before);
}

#[test]
fn what_was_in_a_trade_or_not_received_yet_comes_back_to_the_bag() {
    // Arrange
    let mut character = full_character();
    let inventory = &character.player.inventory;
    let offered = inventory.trade[0].clone().unwrap();
    let waiting = inventory.pending_pick_items[0].clone();
    let removed = remove(&mut character, ITEM, ALL);

    // Act
    let back = undone(&mut character, &removed);

    // Assert
    let inventory = &character.player.inventory;
    assert_eq!(back.after, removed.before);
    assert!(inventory.trade[0].is_none() && inventory.pending_pick_items.is_empty());
    for item in [offered, waiting] {
        assert!(inventory.bag.contains(&Some(item)));
    }
}

#[test]
fn a_limit_takes_that_many_and_what_is_worn_last() {
    // Arrange
    let mut character = full_character();
    let before = character.count(ITEM);
    let worn = |c: &Character| c.player.inventory.equip[7].is_some();

    // Act
    let all_but_one = remove(&mut character, ITEM, before - 1);
    let still_worn = worn(&character);
    let last = remove(&mut character, ITEM, 5);

    // Assert
    assert_eq!(all_but_one.after, 1);
    assert!(still_worn);
    assert_eq!((last.before, last.after), (1, 0));
    assert!(!worn(&character));
}

#[test]
fn a_part_of_a_stack_comes_back_to_its_stack() {
    // Arrange
    let mut character = Character {
        player: PlayerState::default(),
        record: None,
    };
    character.player.inventory.bag[4] = Some(plain(10));
    // As every character that is read from storage.
    character.player.inventory.normalize_source_item_order();
    let before = belongings(&character);

    // Act
    let removed = remove(&mut character, ITEM, 4);
    let kept = character.player.inventory.bag[4].as_ref().unwrap().quantity;
    undone(&mut character, &removed);

    // Assert
    assert_eq!(kept, 6);
    assert_eq!(belongings(&character), before);
}

#[test]
fn an_item_never_joins_a_stack_that_differs_from_it() {
    // Arrange: a bound stack is taken, and an unbound one takes its slot.
    let mut character = Character {
        player: PlayerState::default(),
        record: None,
    };
    let mut bound = plain(3);
    bound.bound = true;
    character.player.inventory.bag[0] = Some(bound.clone());
    let removed = remove(&mut character, ITEM, ALL);
    character.player.inventory.bag[0] = Some(plain(2));

    // Act
    let back = undone(&mut character, &removed);

    // Assert
    let bag = &character.player.inventory.bag;
    assert_eq!(bag[0].as_ref().unwrap().quantity, 2);
    assert!(!bag[0].as_ref().unwrap().bound);
    let returned = bag[1].as_ref().unwrap();
    assert_eq!((returned.quantity, returned.bound), (3, true));
    assert_eq!(back.parts[0].slot, 1);
}

#[test]
fn a_full_bag_is_reported_and_the_rest_can_be_undone_later() {
    // Arrange
    let mut character = Character {
        player: PlayerState::default(),
        record: None,
    };
    character.player.inventory.bag[0] = Some(plain(3));
    let removed = remove(&mut character, ITEM, ALL);
    let other = items().new_slot("土地符", 1).unwrap();
    for slot in character.player.inventory.bag.iter_mut() {
        *slot = Some(other.clone());
    }

    // Act
    let full = undone(&mut character, &removed);
    let count_when_full = character.count(ITEM);
    character.player.inventory.bag[9] = None;
    let later = undone(&mut character, &removed);

    // Assert
    assert_eq!((full.no_room, count_when_full), (3, 0));
    assert!(!full.changed(), "nothing may count as undone");
    assert_eq!(later.no_room, 0);
    assert_eq!(character.count(ITEM), 3);
}

#[test]
fn a_number_that_is_in_use_again_is_not_given_twice() {
    // Arrange
    let mut character = Character {
        player: PlayerState::default(),
        record: None,
    };
    let mut first = plain(1);
    first.source_instance_id = 77;
    character.player.inventory.bag[0] = Some(first.clone());
    let removed = remove(&mut character, ITEM, ALL);
    first.bound = true;
    character.player.inventory.bag[5] = Some(first);

    // Act
    undone(&mut character, &removed);

    // Assert
    let bag = &character.player.inventory.bag;
    let numbers = [&bag[0], &bag[5]].map(|slot| slot.as_ref().unwrap().source_instance_id);
    assert_eq!(numbers[1], 77);
    assert_ne!(numbers[0], 77);
}

#[test]
fn an_unclaimed_gift_goes_with_its_mail() {
    // Arrange
    let mut character = full_character();
    let before = belongings(&character);
    let given = give(&mut character, &gift(5), NOW_MS);
    let with_gift = character.count(ITEM);

    // Act
    let back = undone(&mut character, &given);

    // Assert
    assert_eq!(given.after - given.before, 5);
    assert_eq!(with_gift, given.after);
    assert_eq!((back.short, back.after), (0, given.before));
    // Only the number of the next mail has moved on.
    character.player.mailbox.next_id -= 1;
    assert_eq!(belongings(&character), before);
}

#[test]
fn of_a_claimed_gift_only_what_is_left_comes_back() {
    // Arrange: 5 are claimed, 3 used.
    let mut character = Character {
        player: PlayerState::default(),
        record: None,
    };
    let given = give(&mut character, &gift(5), NOW_MS);
    let mail = given.parts[0].slot;
    claim(&mut character.player, mail, plain(2));

    // Act
    let back = undone(&mut character, &given);

    // Assert
    assert_eq!((back.before, back.after, back.short), (2, 0, 3));
    assert_eq!(
        back.undone,
        [(1, 5)],
        "settled: a second undo takes nothing"
    );
}

#[test]
fn undoing_a_gift_spares_what_the_player_has_worked_on() {
    // Arrange
    let mut character = Character {
        player: PlayerState::default(),
        record: None,
    };
    let given = give(&mut character, &gift(1), NOW_MS);
    let mut improved = plain(1);
    improved.enchant = 9;
    claim(&mut character.player, given.parts[0].slot, improved);

    // Act
    let back = undone(&mut character, &given);

    // Assert
    assert_eq!((back.short, back.after), (1, 1));
}

#[test]
fn a_full_mailbox_is_refused() {
    // Arrange
    let mut character = Character {
        player: PlayerState::default(),
        record: None,
    };
    for _ in 0..MAX_MAILS {
        character.player.mailbox.deliver(mail(1), NOW_MS);
    }

    // Act
    let outcome = give(&mut character, &gift(1), NOW_MS);

    // Assert
    assert!(outcome.refused.is_some());
    assert!(!outcome.changed());
    assert_eq!(character.player.mailbox.mails.len(), MAX_MAILS);
}

#[test]
fn an_attachment_comes_back_by_a_new_mail_when_its_mail_is_gone() {
    // Arrange
    let mut character = Character {
        player: PlayerState::default(),
        record: None,
    };
    let id = character.player.mailbox.deliver(mail(4), NOW_MS);
    let removed = remove(&mut character, ITEM, ALL);
    let emptied = character.player.mailbox.mail(id).unwrap().clone();
    character.player.mailbox.mails.clear();

    // Act
    let back = undone(&mut character, &removed);

    // Assert
    assert!(emptied.claimed && emptied.attachments.is_empty());
    let new = &character.player.mailbox.mails[0];
    assert_ne!(new.id, id);
    assert_eq!((new.claimable(), back.after), (true, 4));
    assert!(character.player.mailbox.validate().is_ok());
}

#[test]
fn what_is_claimed_already_is_not_counted_in_the_mail() {
    // Arrange
    let mut character = Character {
        player: PlayerState::default(),
        record: None,
    };
    let id = character.player.mailbox.deliver(mail(4), NOW_MS);
    character.player.mailbox.mail_mut(id).unwrap().claimed = true;

    // Act
    let outcome = remove(&mut character, ITEM, ALL);

    // Assert
    assert_eq!((outcome.before, outcome.changed()), (0, false));
}

fn mail(count: u32) -> NewMail {
    NewMail {
        title: "奖励".into(),
        body: String::new(),
        sender: "系统".into(),
        source: "test".into(),
        attachments: vec![MailAttachment::Item {
            name: ITEM.into(),
            count,
        }],
    }
}
