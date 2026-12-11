use super::fixture::{items, Fixture};
use xlqy3_shared::models::*;

#[tokio::test]
async fn stopped_assistant_uses_real_bag_medicine_and_recovers_on_effect_tick() {
    // Arrange: default runtime is Idle; configure the ordinary source potion.
    let mut fixture = Fixture::new().await;
    fixture.step(0).await;
    fixture.step(1_000).await;
    let definition = items().definition("小还丹").unwrap();
    let maxima = [
        fixture.player.derived.life_max,
        fixture.player.derived.thew_max,
        fixture.player.derived.mana_max,
    ];
    let heal = items().restore_amounts(definition, maxima)[0];
    let rate = heal / definition.behavior.duration_seconds.max(1);
    // Act: the real session tick invokes ordinary authenticated UseItem.
    let messages = fixture.step(1_000).await;
    // Assert
    assert_eq!(
        fixture.player.inventory.bag[0].as_ref().unwrap().quantity,
        1
    );
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::ItemUse,
            result: ActionResultKind::Accepted,
            ..
        }
    )));
    assert_eq!(
        fixture.player.pools.life, 1,
        "food is timed, not instant healing"
    );
    crate::effects::tick_player_effects_with_item_catalogue(
        &mut fixture.player,
        &crate::skills::SkillCatalogue::default(),
        items(),
        1,
    );
    assert_eq!(fixture.player.pools.life, 1 + rate);
    assert_eq!(
        fixture.world.lease().await.assistant_runtimes[&fixture.player.name].phase,
        crate::assistant::Phase::Idle
    );
    assert!(
        fixture.world.lease().await.assistant_runtimes[&fixture.player.name]
            .item_use_attempts
            .is_empty()
    );
}

#[tokio::test]
async fn medicine_session_clock_does_not_repeat_use_between_one_second_callbacks() {
    // Arrange
    let mut fixture = Fixture::new().await;
    fixture.step(0).await;
    fixture.step(2_000).await; // One callback only, not elapsed-second replay.
    fixture.step(1_000).await; // Second callback uses once.
                               // Act
    let messages = fixture.step(100).await;
    // Assert
    assert!(messages.is_empty());
    assert_eq!(
        fixture.player.inventory.bag[0].as_ref().unwrap().quantity,
        1
    );
}

#[tokio::test]
async fn normal_medicine_does_not_dismount_and_obeys_the_existing_rejection() {
    // Arrange
    let mut fixture = Fixture::new().await;
    fixture.player.mount_active = true;
    fixture.player.derived.mount_id = 1;
    let mount = items()
        .definitions()
        .filter(|item| item.kind.source_id == 7)
        .min_by(|a, b| a.name.cmp(&b.name))
        .unwrap();
    fixture.player.inventory.equip[8] = Some(items().new_slot(&mount.name, 1).unwrap());
    fixture.step(0).await;
    fixture.step(1_000).await;
    // Act
    let messages = fixture.step(1_000).await;
    // Assert
    assert!(fixture.player.is_mounted());
    assert_eq!(
        fixture.player.inventory.bag[0].as_ref().unwrap().quantity,
        2
    );
    assert!(messages
        .iter()
        .any(|message| matches!(message, S2cMsg::ActionResult {
        result: ActionResultKind::Rejected, reason, ..
    } if reason == "item-use-mounted")));
}

#[tokio::test]
async fn dead_player_and_missing_item_do_not_emit_fabricated_use_or_consumption() {
    for dead in [false, true] {
        // Arrange
        let mut fixture = Fixture::new().await;
        fixture.player.actor.dead = dead;
        if !dead {
            fixture.player.inventory.bag[0] = None;
        }
        fixture.step(0).await;
        fixture.step(1_000).await;
        // Act
        let messages = fixture.step(1_000).await;
        // Assert
        assert!(messages.is_empty());
        assert_eq!(fixture.player.effects.food_total, [0; 3]);
    }
}

#[tokio::test]
async fn disconnect_removes_protection_clock_and_reconnect_initializes_a_fresh_one() {
    // Arrange
    let mut fixture = Fixture::new().await;
    fixture.step(0).await;
    fixture.step(1_000).await;
    // Act
    let removed = crate::session::unregister_online_player(
        &fixture.world,
        "medicine-test",
        &fixture.player,
        &fixture.token,
    )
    .await;
    // Assert
    assert!(removed);
    assert!(!fixture
        .world
        .lease()
        .await
        .assistant_runtimes
        .contains_key(&fixture.player.name));
    crate::session::register_online_player(&fixture.world, "medicine-test", &fixture.player)
        .await
        .unwrap();
    assert!(fixture.step(1_000).await.is_empty());
    assert!(fixture.step(1_000).await.is_empty());
    fixture.step(1_000).await;
    assert_eq!(
        fixture.player.inventory.bag[0].as_ref().unwrap().quantity,
        1
    );
}
