use std::collections::HashMap;
use std::time::Duration;

use super::*;

fn shared_world() -> SharedWorld {
    crate::world::share(crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ))
}

async fn keyed_lease_waits(world: &SharedWorld, key: &str) -> bool {
    tokio::time::timeout(Duration::from_millis(100), world.lease_for(&key.to_owned()))
        .await
        .is_err()
}

#[tokio::test]
async fn a_request_gates_its_keys_until_the_hold_drops() {
    // Arrange
    let world = shared_world();

    // Act
    let (result, hold) = request(&world, vec!["甲".to_owned()], || Ok(7)).await;
    let waited_while_held = keyed_lease_waits(&world, "甲").await;
    drop(hold);
    let waited_after = keyed_lease_waits(&world, "甲").await;

    // Assert
    assert_eq!(result.unwrap(), 7);
    assert!(waited_while_held);
    assert!(!waited_after);
}

#[tokio::test]
async fn the_holder_and_other_characters_are_not_held() {
    // Arrange
    let world = shared_world();
    let (_, _hold) = request(&world, vec!["甲".to_owned()], || Ok(())).await;

    // Act
    let plain = tokio::time::timeout(Duration::from_millis(100), world.lease())
        .await
        .is_ok();
    let other_waits = keyed_lease_waits(&world, "乙").await;

    // Assert: plain world jobs (the holder's own) and other keys go on.
    assert!(plain);
    assert!(!other_waits);
}

#[tokio::test]
async fn a_request_waits_for_every_key_it_shares_with_a_held_one() {
    // Arrange: 甲 and 乙 are held.
    let world = shared_world();
    let (_, first) = request(&world, vec!["甲".to_owned(), "乙".to_owned()], || Ok(())).await;

    // Act: a request for 乙 and 丙 waits; 丙 is not gated meanwhile.
    let second = tokio::spawn({
        let world = world.clone();
        async move {
            let (_, hold) =
                request(&world, vec!["乙".to_owned(), "丙".to_owned()], || Ok(())).await;
            hold
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    let third_free_while_waiting = !keyed_lease_waits(&world, "丙").await;
    drop(first);
    let second = tokio::time::timeout(Duration::from_secs(2), second)
        .await
        .expect("the second request runs once the first is released")
        .unwrap();
    let third_gated_after = keyed_lease_waits(&world, "丙").await;
    drop(second);

    // Assert
    assert!(third_free_while_waiting);
    assert!(third_gated_after);
}

#[tokio::test]
async fn the_write_runs_on_the_storage_writer_thread() {
    // Arrange
    let world = shared_world();

    // Act
    let (thread, _hold) = request(&world, vec!["甲".to_owned()], || {
        Ok(std::thread::current().name().map(str::to_owned))
    })
    .await;

    // Assert
    assert_eq!(thread.unwrap().as_deref(), Some("xlqy-storage"));
}

#[tokio::test]
async fn a_failed_write_still_hands_back_the_hold() {
    // Arrange
    let world = shared_world();

    // Act
    let (result, hold) = request::<()>(&world, vec!["甲".to_owned()], || {
        anyhow::bail!("revision moved")
    })
    .await;
    let waited_while_held = keyed_lease_waits(&world, "甲").await;
    drop(hold);

    // Assert
    assert!(result.is_err());
    assert!(waited_while_held);
}

#[tokio::test]
async fn a_holder_re_enters_its_own_keys_and_keeps_them() {
    // Arrange: a holder holds 甲.
    let world = shared_world();
    let (outer, inner_result) = acting_for(new_holder(), async {
        let outer = gate_keys(&world, vec!["甲".to_owned()]).await;

        // Act: a request of the same holder for 甲 and 乙, then its end.
        let (result, inner) =
            request(&world, vec!["甲".to_owned(), "乙".to_owned()], || Ok(1)).await;
        drop(inner);
        (outer, result)
    })
    .await;
    let first_waits = keyed_lease_waits(&world, "甲").await;
    let second_waits = keyed_lease_waits(&world, "乙").await;
    drop(outer);

    // Assert: the inner hold released only the key it gated.
    assert_eq!(inner_result.unwrap(), 1);
    assert!(first_waits);
    assert!(!second_waits);
}

#[tokio::test]
async fn another_holder_waits_for_a_held_key() {
    // Arrange
    let world = shared_world();
    let first = acting_for(new_holder(), gate_keys(&world, vec!["甲".to_owned()])).await;

    // Act
    let second = tokio::spawn({
        let world = world.clone();
        acting_for(new_holder(), async move {
            gate_keys(&world, vec!["甲".to_owned()]).await
        })
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    let waiting = !second.is_finished();
    drop(first);
    let second = tokio::time::timeout(Duration::from_secs(2), second)
        .await
        .expect("the key passes to the second holder")
        .unwrap();
    drop(second);

    // Assert
    assert!(waiting);
}

#[tokio::test]
async fn a_held_character_takes_the_world_s_copy_and_the_newer_revision() {
    // Arrange: the world changed the character and its revision meanwhile.
    let world = shared_world();
    let mut cached = xlqy3_shared::models::PlayerState {
        name: "甲".into(),
        progress: xlqy3_shared::models::PlayerProgress {
            level: 1,
            ..Default::default()
        },
        ..Default::default()
    };
    {
        let mut lease = world.lease().await;
        let mut current = cached.clone();
        current.progress.level = 2;
        lease.online.insert("甲".into(), current);
        lease.storage_revisions.insert("甲".into(), 9);
    }
    let mut revision = 4;

    // Act
    let hold = acting_for(
        new_holder(),
        hold_character(&world, &mut cached, &mut revision),
    )
    .await;
    let revision_while_held = revision;
    revision = 12;
    settle_character(&world, "甲", &mut revision, hold).await;

    // Assert
    assert_eq!(cached.progress.level, 2);
    assert_eq!(revision_while_held, 9);
    assert_eq!(world.lease().await.storage_revisions["甲"], 12);
    assert!(!keyed_lease_waits(&world, "甲").await);
}

#[test]
fn an_offline_character_keeps_no_revision() {
    // Arrange
    let world = shared_world();
    let mut lease = world.blocking_lease();
    let mut revision = 3;

    // Act
    sync_revision_in(&mut lease, "无人", &mut revision);

    // Assert
    assert!(lease.storage_revisions.is_empty());
    assert_eq!(revision, 3);
}
