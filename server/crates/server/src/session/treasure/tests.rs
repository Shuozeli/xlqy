//! Source `TMainForm::OpenTreasure` (GameServer GameMain.cpp:14054-14090):
//! a completed opening consumes the key, marks the exact chest `NPC_DIE`
//! with its relive timer and broadcasts `SendNpcDie` to the map.
use super::*;
use std::path::Path;

const MAP: &str = "开箱状态测试";

fn opening_world(chest_name: &str) -> (SharedWorld, String, PlayerState) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates = crate::world::load_npc_templates(&data).unwrap();
    let (template_id, _) = templates
        .iter()
        .find(|(_, template)| template.name == chest_name)
        .expect("source chest template");
    let template_id = template_id.clone();
    let mut world = crate::world::World::new(
        templates,
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
    world.data_mut().task_ir = Some(crate::task_ir::TaskIrCatalogue::load(&data).unwrap());
    world.data_mut().task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).unwrap();
    world.source_drops = crate::loot::SourceDropCatalogue::load(&data).unwrap();
    world.spawn_map(MAP, &[(template_id, 1, 1_024, 1_024)]);
    let chest = world.maps[MAP].npcs[0].clone();
    let mut player = PlayerState {
        name: "开箱状态测试者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: chest.x,
            y: chest.y,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 80,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Gather,
            ..Default::default()
        },
        ..Default::default()
    };
    player.inventory.bag[0] = Some(
        world
            .data
            .items
            .new_slot(&format!("{chest_name}钥匙"), 1)
            .unwrap(),
    );
    player.inventory.normalize_source_item_order();
    player.pending.pending_resource_action = Some(PendingResourceAction {
        treasure: true,
        interaction: EntityInteraction::Item,
        npc_id: chest.id.clone(),
        map_id: MAP.into(),
        resource_name: chest.template.name.clone(),
        skill_id: String::new(),
        target_x: chest.x,
        target_y: chest.y,
        ticks_remaining: 0,
    });
    (crate::world::share(world), chest.id, player)
}

#[tokio::test]
async fn completed_opening_broadcasts_the_source_die_state_for_every_elemental_chest() {
    for chest_name in ["土宝箱", "金宝箱", "木宝箱", "水宝箱", "火宝箱"] {
        // Arrange
        let (world, chest_id, mut player) = opening_world(chest_name);
        let mut events = world.lease().await.maps[MAP].observe();
        let mut revision = 0;
        let mut writer = crate::session::Out::new();

        // Act
        complete(
            "treasure-state",
            &mut revision,
            &mut player,
            &world,
            &mut writer,
        )
        .await
        .unwrap();

        // Assert
        let w = world.lease().await;
        let chest = w.maps[MAP].find_npc(&chest_id).unwrap();
        assert_eq!(chest.state, EntityState::Dead, "{chest_name}");
        assert_eq!(
            chest.relive_timer, chest.template.respawn_secs,
            "{chest_name}"
        );
        let mut died = false;
        while let Ok(event) = events.try_recv() {
            if let S2cMsg::NpcDied { id, .. } = event {
                died |= id == chest_id;
            }
        }
        assert!(died, "{chest_name} opening must broadcast NpcDied");
        assert!(player
            .inventory
            .bag
            .iter()
            .flatten()
            .all(|item| item.name != format!("{chest_name}钥匙")));
    }
}

#[tokio::test]
async fn an_opened_chest_cannot_be_opened_again_until_it_relives() {
    // Arrange
    let (world, chest_id, mut player) = opening_world("土宝箱");
    let mut revision = 0;
    complete(
        "treasure-state",
        &mut revision,
        &mut player,
        &world,
        &mut crate::session::Out::new(),
    )
    .await
    .unwrap();
    let w = world.lease().await;
    let chest = w.maps[MAP].find_npc(&chest_id).unwrap().clone();
    drop(w);
    player.inventory.bag[0] = Some(
        world
            .lease()
            .await
            .data
            .items
            .new_slot("土宝箱钥匙", 1)
            .unwrap(),
    );

    // Act
    let result = crate::treasure::authorize(&player, &target(MAP, &chest), 0);

    // Assert
    assert_eq!(result.unwrap_err(), "宝箱已经打开");
}
