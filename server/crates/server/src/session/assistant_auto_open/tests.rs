use super::*;
use crate::{assistant, skills::SkillCatalogue, world::World};
use std::collections::HashMap;
use xlqy3_shared::models::*;

#[tokio::test]
async fn active_auto_open_attempt_uses_ordinary_item_authority_and_statistics() {
    // Arrange
    let mut player = PlayerState {
        name: "自动开包测试".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "测试地图".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    player.inventory.bag[6] = Some(ItemSlot {
        name: "小破包".into(),
        quantity: 1,
        source_instance_id: 61,
        ..Default::default()
    });
    player.inventory.normalize_source_item_order();
    player.effects.item_use_cooldown = 1;
    let mut runtime = assistant::Runtime::default();
    runtime
        .start_at(
            4,
            0,
            assistant::Config {
                activities: Vec::new(),
                attack_skills: Vec::new(),
                support_skills: Vec::new(),
            },
            0,
        )
        .unwrap();
    let run_id = runtime.run_id;
    let runtime_revision = runtime.revision;
    let mut world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    let world = crate::world::share(world);
    let mut revision = 0;
    let mut bytes = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(&player.name, &player.location.map, 0, 0, &[]);
    let selection = assistant::auto_open::select(true, &player.inventory).unwrap();

    // Act
    execute(
        "auto-open-test",
        &mut revision,
        &mut player,
        &world,
        "invalid://native-world-without-storage",
        &mut bytes,
        &mut None,
        &mut visibility,
        run_id,
        runtime_revision,
        selection,
    )
    .await
    .unwrap();

    // Assert: cooldown rejection comes from ordinary UseItem; source counts
    // the attempted call and does not fabricate consumption.
    assert_eq!(player.inventory.bag[6].as_ref().unwrap().quantity, 1);
    assert!(matches!(
        crate::session::outgoing::game_messages(&bytes).remove(0),
        S2cMsg::ActionResult {
            kind: ActionKind::ItemUse,
            result: ActionResultKind::Rejected,
            reason,
            ..
        } if reason == "item-cooldown"
    ));
    assert_eq!(
        world.lease().await.assistant_runtimes[&player.name]
            .item_use_attempts
            .get("小破包"),
        Some(&1)
    );
}
