use std::collections::HashMap;

use xlqy3_shared::models::{EntityKind, NpcView, PlayerState, S2cMsg, SkillPresentationKind};

use super::{player_spawn_effect, publish_login_spawn_effect, SPAWN_EFFECT_VARIANTS};
use crate::world::{player_entity_id, MapInstance, SessionVisibility, SharedWorld, World};

const MAP: &str = "杭州城";

fn admitted_player() -> PlayerState {
    PlayerState {
        name: "新来者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 2_000,
            y: 1_500,
            move_direction: 5,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 3,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn shared_world_with_map() -> SharedWorld {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    crate::world::share(world)
}

fn spawn_skill(message: &S2cMsg) -> Option<(&str, &str)> {
    match message {
        S2cMsg::SkillPresentation {
            kind: SkillPresentationKind::ActorEffect,
            actor_id,
            skill_id,
            ..
        } if skill_id.starts_with("效果/出生/") => Some((actor_id.as_str(), skill_id.as_str())),
        _ => None,
    }
}

#[test]
fn spawn_effect_names_the_source_birth_txt_at_the_admitted_point() {
    // Arrange
    let player = admitted_player();

    // Act
    let message = player_spawn_effect(&player, 3).message();

    // Assert
    assert!(matches!(
        message,
        S2cMsg::SkillPresentation {
            kind: SkillPresentationKind::ActorEffect,
            ref cast_id,
            ref actor_id,
            ref skill_id,
            actor_x: 2_000,
            actor_y: 1_500,
            direction: 5,
            duration_ms: 0,
            ref map_id,
            ..
        } if cast_id == "login-spawn/新来者/3"
            && actor_id == &player_entity_id("新来者")
            && skill_id == "效果/出生/003"
            && map_id == MAP
    ));
}

#[tokio::test]
async fn login_spawn_effect_reaches_the_player_privately_and_nearby_players_by_map() {
    // Arrange
    let player = admitted_player();
    let world = shared_world_with_map();
    let mut map_events = world.lease().await.maps[MAP].observe();
    let actor_view = NpcView {
        id: player_entity_id(&player.name),
        entity_kind: EntityKind::Player,
        x: 2_000,
        y: 1_500,
        ..NpcView::default()
    };
    let mut nearby = SessionVisibility::new("旁观者", MAP, 2_050, 1_520, &[actor_view.clone()]);
    let mut own = SessionVisibility::new(&player.name, MAP, 2_000, 1_500, &[]);

    // Act
    let private = publish_login_spawn_effect(&player, &world).await;

    // Assert
    let (actor_id, skill_id) = spawn_skill(&private).expect("private spawn effect");
    assert_eq!(actor_id, player_entity_id("新来者"));
    let variant: u8 = skill_id["效果/出生/".len()..].parse().unwrap();
    assert!(SPAWN_EFFECT_VARIANTS.contains(&variant));
    let public = map_events.try_recv().expect("one map publication");
    assert_eq!(format!("{public:?}"), format!("{private:?}"));
    assert!(map_events.try_recv().is_err());
    assert_eq!(
        format!(
            "{:?}",
            nearby.filter_map_event(public.clone(), MAP, 2_050, 1_520)
        ),
        format!("{:?}", Some(&private))
    );
    assert!(
        own.filter_map_event(public, MAP, 2_000, 1_500).is_none(),
        "the map copy is filtered for the player, so the private copy is required"
    );
}

#[tokio::test]
async fn login_spawn_effect_on_an_unloaded_map_is_still_returned_privately() {
    // Arrange
    let player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation {
            map: "无此地图".into(),
            ..admitted_player().location
        },
        ..admitted_player()
    };
    let world = shared_world_with_map();

    // Act
    let private = publish_login_spawn_effect(&player, &world).await;

    // Assert
    assert!(spawn_skill(&private).is_some());
}
