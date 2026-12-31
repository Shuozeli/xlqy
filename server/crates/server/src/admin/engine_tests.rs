//! One character is changed once, wherever it is, and many are looked at.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use xlqy3_shared::models::S2cMsg;

use super::edit::{give, remove, Gift};
use super::engine::{Applied, Work};
use super::places::Place;
use super::rig_tests::{
    account, after, assert_logged_once, full_character, take, who, Rig, ITEM, NAME, NOW_MS,
};
use crate::db::admin_log;

#[tokio::test]
async fn an_online_character_changes_in_the_world_and_is_told() {
    // Arrange
    let mut rig = Rig::new().await;
    rig.store(NAME, 9);
    rig.login(NAME).await;
    let mut messages = {
        let mut world = rig.world.open();
        world.mailboxes.messages.open_owned(NAME)
    };
    let change = rig.change();

    // Act
    let applied = rig.engine.change(change, &who(), &take(4)).await.unwrap();

    // Assert
    assert!(matches!(applied, Applied::Done { online: true, .. }));
    assert_eq!(rig.online(NAME), Some(5));
    assert_eq!(rig.stored(NAME).await, 5);
    assert_logged_once(&rig, change, 9, 5, true);
    let told = std::iter::from_fn(|| messages.try_recv().ok())
        .any(|message| matches!(message, S2cMsg::Inventory { .. }));
    assert!(told, "the client shows the old bag");
}

#[tokio::test]
async fn an_offline_character_changes_in_the_save() {
    // Arrange
    let rig = Rig::new().await;
    rig.store(NAME, 9);
    let change = rig.change();

    // Act
    let applied = rig.engine.change(change, &who(), &take(4)).await.unwrap();

    // Assert
    assert!(matches!(applied, Applied::Done { online: false, .. }));
    assert_eq!((rig.online(NAME), rig.stored(NAME).await), (None, 5));
    assert_logged_once(&rig, change, 9, 5, false);
}

#[tokio::test]
async fn a_save_that_comes_in_between_is_kept_and_the_change_done_once() {
    // Arrange: after the tool has read the save, the character earns gold.
    let rig = Rig::new().await;
    let mut richer = rig.store(NAME, 9);
    richer.gold = 5_000;
    let url = rig.url();
    let (work, tries) = after(
        move || crate::db::save_player(&url, &account(NAME), &richer).unwrap(),
        take(4),
    );
    let change = rig.change();

    // Act
    rig.engine.change(change, &who(), &work).await.unwrap();

    // Assert
    assert_eq!(tries.load(Ordering::SeqCst), 2);
    assert_eq!(rig.stored(NAME).await, 5);
    assert_eq!(rig.stored_character(NAME).player.gold, 5_000);
    assert_logged_once(&rig, change, 9, 5, false);
}

#[tokio::test]
async fn whatever_is_taken_is_in_the_log_with_all_its_properties() {
    // Arrange
    let rig = Rig::new().await;
    let mut character = full_character();
    character.player.name = NAME.into();
    crate::db::save_player(&rig.url(), &account(NAME), &character.player).unwrap();
    let record = crate::v3_store::encode(&character.record.unwrap()).unwrap();
    rusqlite::Connection::open(rig.url().strip_prefix("sqlite:").unwrap())
        .unwrap()
        .execute("UPDATE characters SET v3 = ?1", [record])
        .unwrap();
    let mut stored = rig.stored_character(NAME);
    let expected = remove(&mut stored, ITEM, u64::MAX).parts;
    let change = rig.change();

    // Act
    rig.engine
        .change(change, &who(), &take(u64::MAX))
        .await
        .unwrap();

    // Assert
    let logged = admin_log::open_parts(&rig.url(), change).unwrap();
    let logged: Vec<_> = logged.into_iter().map(|open| open.part).collect();
    assert_eq!(logged.len(), 15);
    assert_eq!(logged, expected);
}

#[tokio::test]
async fn a_deleted_character_is_reported() {
    // Arrange
    let rig = Rig::new().await;
    rig.store(NAME, 9);
    let connection =
        rusqlite::Connection::open(rig.url().strip_prefix("sqlite:").unwrap()).unwrap();
    connection
        .execute("UPDATE characters SET deleted = 1", [])
        .unwrap();
    let change = rig.change();

    // Act
    let applied = rig.engine.change(change, &who(), &take(4)).await.unwrap();

    // Assert
    assert!(matches!(applied, Applied::Gone));
}

#[tokio::test]
async fn a_change_that_cannot_be_saved_is_an_error_and_not_logged() {
    for online in [true, false] {
        // Arrange: storage takes no characters any more.
        let mut rig = Rig::new().await;
        rig.store(NAME, 9);
        if online {
            rig.login(NAME).await;
        }
        rig.engine.saves_written().await.unwrap();
        let connection =
            rusqlite::Connection::open(rig.url().strip_prefix("sqlite:").unwrap()).unwrap();
        connection
            .execute_batch(
                "CREATE TRIGGER refuse BEFORE UPDATE ON characters
                 BEGIN SELECT RAISE(ABORT, 'refused'); END;",
            )
            .unwrap();
        let change = rig.change();

        // Act
        let applied = rig.engine.change(change, &who(), &take(4)).await;

        // Assert
        assert!(applied.is_err());
        assert_eq!(rig.stored_character(NAME).count(ITEM), 9);
        let logged = admin_log::changed_characters(&rig.url(), change).unwrap();
        assert!(logged.is_empty());
    }
}

#[tokio::test]
async fn a_panic_halfway_through_a_change_leaves_the_character_as_it_was() {
    // Arrange: the work has emptied the character when it panics.
    let mut rig = Rig::new().await;
    rig.store(NAME, 9);
    let mut record = full_character().record.unwrap();
    record.player_name = NAME.into();
    record.bag.stalled_equips.clear();
    rig.world
        .open()
        .v3
        .install_player(&account(NAME), NAME, Some(record));
    rig.login(NAME).await;
    let before = in_world(&rig);
    let broken: Work = Arc::new(|character, _| {
        remove(character, ITEM, u64::MAX);
        panic!("a bug in the work");
    });
    let change = rig.change();

    // Act
    let applied = rig.engine.change(change, &who(), &broken).await;

    // Assert
    assert!(applied.is_err());
    assert_eq!(in_world(&rig), before);
    assert!(before.contains("equip_bag") && before.contains(ITEM));
    let logged = admin_log::changed_characters(&rig.url(), change).unwrap();
    assert!(logged.is_empty(), "{logged:?}");
    let next = rig.change();
    rig.engine.change(next, &who(), &take(4)).await.unwrap();
    assert_logged_once(&rig, next, 70_011, 70_007, true);
}

/// The character in the world with its 3.0 record, in full.
fn in_world(rig: &Rig) -> String {
    let world = rig.world.open();
    let (player, record) = (&world.online[NAME], &world.v3.players[NAME]);
    format!("{player:#?}\n{record:#?}")
}

#[tokio::test]
async fn a_mail_reaches_an_online_character_at_once() {
    // Arrange
    let mut rig = Rig::new().await;
    rig.store(NAME, 0);
    rig.login(NAME).await;
    let mut frames = rig.world.open().mailboxes.later.open_owned(NAME);
    let before = rig.world.open().online[NAME].mailbox.unclaimed();
    let change = rig.change();
    let gift = Gift {
        change,
        item: ITEM.into(),
        count: 3,
        title: "补发".into(),
        text: String::new(),
    };
    let work: Work = Arc::new(move |character, _| give(character, &gift, NOW_MS));

    // Act
    rig.engine.change(change, &who(), &work).await.unwrap();

    // Assert
    let unclaimed = rig.world.open().online[NAME].mailbox.unclaimed();
    assert_eq!(unclaimed, before + 1);
    assert!(
        frames.try_recv().is_ok(),
        "the client does not see the new mail"
    );
    let logged = admin_log::open_parts(&rig.url(), change).unwrap();
    assert_eq!((logged[0].part.place, logged[0].left), (Place::Mail, 3));
}

#[tokio::test]
async fn looking_at_many_characters_finds_each_once() {
    // Arrange: more than one page, some of them online.
    let mut rig = Rig::new().await;
    let names: Vec<String> = (0..100).map(|n| format!("角色{n}")).collect();
    for name in &names {
        rig.store(name, 2);
    }
    for name in names.iter().step_by(9) {
        rig.login(name).await;
    }
    let everybody = rig.engine.everybody().await.unwrap();

    // Act
    let looked = rig
        .engine
        .look(&everybody, |seen, _| Some((seen.name, seen.online)))
        .await
        .unwrap();

    // Assert
    let mut found: Vec<String> = looked.found.iter().map(|(name, _)| name.clone()).collect();
    found.sort();
    let mut expected = names;
    expected.sort();
    assert_eq!(found, expected);
    assert_eq!(
        looked.found.iter().filter(|(_, online)| *online).count(),
        12
    );
}

#[tokio::test]
async fn an_unreadable_save_is_named_and_the_others_are_still_seen() {
    // Arrange
    let rig = Rig::new().await;
    rig.store(NAME, 9);
    rig.store("乙角色", 9);
    let connection =
        rusqlite::Connection::open(rig.url().strip_prefix("sqlite:").unwrap()).unwrap();
    connection
        .execute("UPDATE characters SET data = '{' WHERE name = ?1", [NAME])
        .unwrap();
    let everybody = rig.engine.everybody().await.unwrap();

    // Act
    let looked = rig
        .engine
        .look(&everybody, |seen, _| Some(seen.name))
        .await
        .unwrap();

    // Assert
    assert_eq!(looked.unreadable, [NAME]);
    assert_eq!(looked.found, ["乙角色"]);
}
