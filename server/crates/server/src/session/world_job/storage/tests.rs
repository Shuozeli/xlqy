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
