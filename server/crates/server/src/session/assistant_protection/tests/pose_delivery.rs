use super::fixture::Fixture;
use crate::world::{player_entity_id, SessionVisibility};
use xlqy3_shared::models::{EntityState, S2cMsg};

#[tokio::test]
async fn assistant_sit_reaches_owner_even_when_map_broadcast_excludes_self() {
    // Arrange: actual MainLoop entry, with a real map subscriber for the owner.
    let mut f = Fixture::new().await;
    let mut receiver = f.world.lease().await.maps[&f.player.location.map].observe();
    let mut visibility = SessionVisibility::new(
        &f.player.name,
        &f.player.location.map,
        f.player.location.x,
        f.player.location.y,
        &[],
    );
    f.step(0).await;
    f.step(1000).await;
    let life_before = f.player.pools.life;

    // Act: OnSiting executes the ordinary, authenticated Sit transaction.
    let direct = f.step(1000).await;

    // Assert: server pose alone is insufficient; the owner needs binary delivery.
    assert_eq!(f.player.actor.entity_state, EntityState::Sit);
    assert_eq!(
        f.player.pools.life, life_before,
        "Sit must not fabricate recovery"
    );
    let id = player_entity_id(&f.player.name);
    let mut broadcast_count = 0;
    while let Ok(message) = receiver.try_recv() {
        if matches!(&message, S2cMsg::PlayerSit { id: actor } if actor == &id) {
            broadcast_count += 1;
            assert!(
                visibility
                    .filter_map_event(
                        message,
                        &f.player.location.map,
                        f.player.location.x,
                        f.player.location.y,
                    )
                    .is_none(),
                "do not relax the ordinary self-broadcast filter"
            );
        }
    }
    assert_eq!(
        broadcast_count, 1,
        "other viewers still receive the source pose"
    );
    assert_eq!(
        direct
            .iter()
            .filter(|message| {
                matches!(message, S2cMsg::PlayerSit { id: actor } if actor == &id)
            })
            .count(),
        1,
        "assistant owner never predicted Sit locally"
    );
}

#[tokio::test]
async fn rejected_assistant_sit_does_not_publish_a_successful_owner_pose() {
    // Arrange
    let mut f = Fixture::new().await;
    f.player.effects.timers[crate::effects::TIMER_FAINT] = 3;
    f.step(0).await;
    f.step(1000).await;

    // Act
    let direct = f.step(1000).await;

    // Assert
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    assert!(!direct.iter().any(|m| matches!(m, S2cMsg::PlayerSit { .. })));
}
