use super::fixture::Fixture;
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, EntityInteraction, EntityState, PendingResourceAction, S2cMsg,
};

#[tokio::test]
async fn stopping_resource_preparation_confirms_cancellation_to_its_owner() {
    for (interaction, skill_id, treasure) in [
        (EntityInteraction::Item, "生活/剥取", false),
        (EntityInteraction::Gather, "生活/采集", false),
        (EntityInteraction::Dig, "生活/挖矿", false),
        (EntityInteraction::Item, "", true),
    ] {
        // Arrange: resource already accepted; stopping must retire that exact bar.
        let mut f = Fixture::new(true).await;
        f.player.actor.entity_state = EntityState::Gather;
        f.player.pending.pending_resource_action = Some(PendingResourceAction {
            interaction,
            skill_id: skill_id.into(),
            treasure,
            npc_id: "entity/resource/in-progress".into(),
            map_id: f.player.location.map.clone(),
            ticks_remaining: 4,
            ..PendingResourceAction::default()
        });
        let stop = f.toggle(true).await;

        // Act
        let direct = f.send(stop).await;

        // Assert: map broadcasts alone do not reach the action's own client.
        assert!(f.player.pending.pending_resource_action.is_none());
        assert_eq!(f.player.actor.entity_state, EntityState::Stand);
        assert_eq!(
            direct
                .iter()
                .filter(|m| matches!(m,
                    S2cMsg::ActionResult { kind: ActionKind::Interact,
                        result: ActionResultKind::Rejected, target_id, skill_id: actual,
                        reason, .. }
                    if target_id == "entity/resource/in-progress" && actual == skill_id
                        && reason == "interrupted-by-action"
                ))
                .count(),
            1,
            "owner must receive one correlated cancellation: {direct:?}"
        );
    }
}

#[tokio::test]
async fn stopping_seated_assistant_confirms_stand_to_its_owner() {
    // Arrange
    let mut f = Fixture::new(true).await;
    f.player.actor.entity_state = EntityState::Sit;
    f.player.location.move_direction = 7;
    let stop = f.toggle(true).await;

    // Act
    let direct = f.send(stop).await;

    // Assert: clear the owner's persistent sit loop, not just the server state.
    assert_eq!(f.player.actor.entity_state, EntityState::Stand);
    let id = crate::world::player_entity_id(&f.player.name);
    assert_eq!(
        direct
            .iter()
            .filter(|m| matches!(m,
                S2cMsg::PlayerStand { id: actor, x: 100, y: 100, direction: 7,
                    appearance_action: 0, contact_name } if actor == &id && contact_name.is_empty()
            ))
            .count(),
        1
    );
}
