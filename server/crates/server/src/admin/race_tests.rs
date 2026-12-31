//! A character that comes or goes while it is changed.

use std::sync::atomic::Ordering;
use std::time::Duration;

use super::engine::Applied;
use super::rig_tests::{
    account, after, assert_logged_once, enter, full_character, take, who, Rig, NAME,
};

#[tokio::test]
async fn a_character_that_logs_in_in_between_is_changed_in_the_world() {
    // Arrange: after the tool has read the save, the character logs in.
    let rig = Rig::new().await;
    let player = rig.store(NAME, 9);
    let (runtime, world, url) = (
        tokio::runtime::Handle::current(),
        rig.world.clone(),
        rig.url(),
    );
    let (keep, links) = std::sync::mpsc::channel();
    let keep = std::sync::Mutex::new(keep);
    let (work, tries) = after(
        move || {
            let save = rusqlite::Connection::open(url.strip_prefix("sqlite:").unwrap()).unwrap();
            let read = "SELECT data, v3, revision FROM characters";
            let (data, v3, revision): (String, Option<String>, i64) = save
                .query_row(read, [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .unwrap();
            let entering = enter(world.clone(), url.clone(), NAME, player.clone(), revision);
            let (entered, wait) = std::sync::mpsc::channel();
            let saving = world.clone();
            runtime.spawn(async move {
                let link = entering.await;
                saving.saves_written().await.unwrap();
                let _ = entered.send(link);
            });
            let link = wait.recv().unwrap();
            keep.lock().unwrap().send(link).unwrap();
            // As if entering had saved nothing: the save itself does not
            // show that somebody is there.
            save.execute(
                "UPDATE characters SET data = ?1, v3 = ?2, revision = ?3",
                rusqlite::params![data, v3, revision],
            )
            .unwrap();
        },
        take(4),
    );
    let change = rig.change();

    // Act
    let applied = rig.engine.change(change, &who(), &work).await.unwrap();

    // Assert
    assert!(matches!(applied, Applied::Done { online: true, .. }));
    assert_eq!(tries.load(Ordering::SeqCst), 2);
    assert_eq!((rig.online(NAME), rig.stored(NAME).await), (Some(5), 5));
    assert_logged_once(&rig, change, 9, 5, true);
    drop(links);
}

#[tokio::test]
async fn a_login_that_has_read_the_old_save_enters_with_the_new_one() {
    // Arrange
    let mut rig = Rig::new().await;
    rig.store(NAME, 9);
    let read = rig.read_for_login(NAME);
    let change = rig.change();
    rig.engine.change(change, &who(), &take(4)).await.unwrap();

    // Act
    rig.enter(NAME, read).await;

    // Assert: it is right in the world, and its next save does not go back.
    assert_eq!(rig.online(NAME), Some(5));
    {
        let mut world = rig.world.open();
        let rows = world.changed_rows(NAME).unwrap();
        world.save_characters(vec![rows]);
    }
    assert_eq!(rig.stored(NAME).await, 5);
}

#[tokio::test]
async fn a_character_that_has_just_left_is_changed_after_its_last_save() {
    // Arrange: its last save is still on the way.
    let mut rig = Rig::new().await;
    rig.store(NAME, 9);
    rig.login(NAME).await;
    {
        let mut world = rig.world.open();
        world.online.get_mut(NAME).unwrap().gold = 5_000;
        let rows = world.changed_rows(NAME).unwrap();
        world.save_characters(vec![rows]);
        world.online.remove(NAME);
        world.storage_revisions.remove(NAME);
    }
    let change = rig.change();

    // Act
    let applied = rig.engine.change(change, &who(), &take(4)).await.unwrap();

    // Assert
    assert!(matches!(applied, Applied::Done { online: false, .. }));
    assert_eq!(rig.stored(NAME).await, 5);
    assert_eq!(rig.stored_character(NAME).player.gold, 5_000);
}

#[tokio::test]
async fn items_of_the_3_0_bag_stay_away_after_the_next_login() {
    // Arrange: the server still remembers the 3.0 bag of who has left.
    let mut rig = Rig::new().await;
    rig.store(NAME, 0);
    rig.login(NAME).await;
    {
        let mut world = rig.world.open();
        let mut record = full_character().record.unwrap();
        record.player_name = NAME.into();
        record.bag.stalled_equips.clear();
        world.v3.players.insert(NAME.into(), record);
        let rows = world.changed_rows(NAME).unwrap();
        world.save_characters(vec![rows]);
        world.online.remove(NAME);
        world.storage_revisions.remove(NAME);
        world.owners = Default::default();
    }
    let before = rig.stored(NAME).await;
    let change = rig.change();

    // Act
    rig.engine
        .change(change, &who(), &take(u64::MAX))
        .await
        .unwrap();
    rig.login(NAME).await;

    // Assert
    assert_eq!(before, 70_002);
    assert_eq!((rig.online(NAME), rig.stored(NAME).await), (Some(0), 0));
}

#[tokio::test]
async fn a_login_that_read_the_old_3_0_bag_enters_with_the_new_one() {
    // Arrange: it read the character and its 3.0 bag before the change, and
    // the bag reaches the world after it.
    let mut rig = Rig::new().await;
    rig.store(NAME, 0);
    let mut record = full_character().record.unwrap();
    record.player_name = NAME.into();
    record.bag.stalled_equips.clear();
    rusqlite::Connection::open(rig.url().strip_prefix("sqlite:").unwrap())
        .unwrap()
        .execute(
            "UPDATE characters SET v3 = ?1",
            [crate::v3_store::encode(&record).unwrap()],
        )
        .unwrap();
    let read = rig.read_for_login(NAME);
    let before = rig.stored(NAME).await;
    let change = rig.change();
    let all = take(u64::MAX);
    rig.engine.change(change, &who(), &all).await.unwrap();
    let mut world = rig.world.open();
    world.v3.install_player(&account(NAME), NAME, Some(record));
    drop(world);

    // Act
    rig.enter(NAME, read).await;

    // Assert
    assert_eq!(before, 70_002);
    assert_eq!((rig.online(NAME), rig.stored(NAME).await), (Some(0), 0));
}

#[tokio::test]
async fn a_character_is_left_alone_until_its_session_has_taken_over() {
    // Arrange: it is in the world, but its session does not play yet.
    let mut rig = Rig::new().await;
    rig.store(NAME, 9);
    rig.login(NAME).await;
    let revision = rig.world.open().storage_revisions.remove(NAME).unwrap();
    let change = rig.change();
    let (who, work) = (who(), take(4));
    let mut changing = std::pin::pin!(rig.engine.change(change, &who, &work));
    let early = tokio::time::timeout(Duration::from_millis(200), &mut changing).await;
    let meanwhile = rig.online(NAME);

    // Act: now it does.
    let mut world = rig.world.open();
    world.storage_revisions.insert(NAME.into(), revision);
    drop(world);
    changing.await.unwrap();

    // Assert
    assert!(early.is_err());
    assert_eq!(meanwhile, Some(9));
    assert_eq!((rig.online(NAME), rig.stored(NAME).await), (Some(5), 5));
    assert_logged_once(&rig, change, 9, 5, true);
}
