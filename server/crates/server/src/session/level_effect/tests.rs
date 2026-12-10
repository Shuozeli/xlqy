use std::collections::HashMap;

use xlqy3_shared::models::{EntityKind, NpcView, PlayerState, S2cMsg, SkillPresentationKind};

use super::{player_level_effect, publish_player_level_effect, LEVEL_EFFECT_VARIANTS};
use crate::world::{player_entity_id, MapInstance, SessionVisibility, SharedWorld, World};

const MAP: &str = "杭州城";

fn leveled_player() -> PlayerState {
    PlayerState {
        name: "升级者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 1_000,
            y: 1_000,
            move_direction: 3,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 11,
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

fn view_of(id: &str, kind: EntityKind, x: u16, y: u16) -> NpcView {
    NpcView {
        id: id.into(),
        entity_kind: kind,
        x,
        y,
        ..NpcView::default()
    }
}

fn level_effect_skill(message: &S2cMsg) -> Option<(&str, &str)> {
    match message {
        S2cMsg::SkillPresentation {
            kind: SkillPresentationKind::ActorEffect,
            actor_id,
            skill_id,
            ..
        } if skill_id.starts_with("效果/升级/") => Some((actor_id.as_str(), skill_id.as_str())),
        _ => None,
    }
}

#[test]
fn player_level_effect_names_the_source_upgrade_txt_at_the_actor() {
    // Arrange
    let player = leveled_player();

    // Act
    let message = player_level_effect(&player, 4).message();

    // Assert
    assert!(matches!(
        message,
        S2cMsg::SkillPresentation {
            kind: SkillPresentationKind::ActorEffect,
            ref cast_id,
            ref actor_id,
            ref skill_id,
            actor_x: 1_000,
            actor_y: 1_000,
            direction: 3,
            duration_ms: 0,
            ref map_id,
            ..
        } if cast_id == "level-up/升级者/11/4"
            && actor_id == &player_entity_id("升级者")
            && skill_id == "效果/升级/004"
            && map_id == MAP
    ));
}

#[tokio::test]
async fn level_up_effect_reaches_the_actor_privately_and_nearby_players_by_map() {
    // Arrange
    let player = leveled_player();
    let world = shared_world_with_map();
    let mut map_events = world.lease().await.maps[MAP].observe();
    let actor_view = view_of(
        &player_entity_id(&player.name),
        EntityKind::Player,
        1_000,
        1_000,
    );
    let mut nearby = SessionVisibility::new("旁观者", MAP, 1_100, 1_050, &[actor_view.clone()]);
    let mut distant = SessionVisibility::new("远方客", MAP, 6_000, 6_000, &[actor_view]);
    let mut own = SessionVisibility::new(&player.name, MAP, 1_000, 1_000, &[]);

    // Act
    let private = publish_player_level_effect(&player, &world).await;

    // Assert
    let (actor_id, skill_id) = level_effect_skill(&private).expect("private level effect");
    assert_eq!(actor_id, player_entity_id("升级者"));
    let variant: u8 = skill_id["效果/升级/".len()..].parse().unwrap();
    assert!(LEVEL_EFFECT_VARIANTS.contains(&variant));
    let public = map_events.try_recv().expect("one map publication");
    assert_eq!(
        format!("{public:?}"),
        format!("{private:?}"),
        "observers and actor see the same variant"
    );
    assert!(map_events.try_recv().is_err());
    assert_eq!(
        format!(
            "{:?}",
            nearby.filter_map_event(public.clone(), MAP, 1_100, 1_050)
        ),
        format!("{:?}", Some(&private))
    );
    assert!(distant
        .filter_map_event(public.clone(), MAP, 6_000, 6_000)
        .is_none());
    assert!(
        own.filter_map_event(public, MAP, 1_000, 1_000).is_none(),
        "the map copy is filtered for the actor, so the private copy is required"
    );
}

#[tokio::test]
async fn task_level_up_messages_carry_level_and_effect_and_broadcast_it() {
    // Arrange
    let mut player = leveled_player();
    let world = shared_world_with_map();
    let mut map_events = world.lease().await.maps[MAP].observe();
    let effects = crate::task_ir::TaskMutationEffects {
        leveled_up: true,
        ..Default::default()
    };

    // Act
    let messages = super::super::task_mutation_messages(&mut player, &world, &effects).await;

    // Assert
    let level_index = messages
        .iter()
        .position(|message| matches!(message, S2cMsg::LevelUp { level: 11, .. }))
        .expect("private LevelUp");
    let effect_index = messages
        .iter()
        .position(|message| level_effect_skill(message).is_some())
        .expect("private level effect");
    assert_eq!(effect_index, level_index + 1);
    assert_eq!(
        format!("{:?}", map_events.try_recv().ok()),
        format!("{:?}", Some(&messages[effect_index]))
    );
}

#[test]
fn pet_level_effect_passes_the_owner_and_nearby_map_filters() {
    // Arrange
    let mut player = leveled_player();
    player.inventory.equip[9] = Some(xlqy3_shared::models::ItemSlot {
        source_instance_id: 9_001,
        pet_level: 5,
        ..Default::default()
    });
    let pet_view = view_of("entity/pet/升级者", EntityKind::Pet, 1_020, 1_010);
    let mut owner = SessionVisibility::new(&player.name, MAP, 1_000, 1_000, &[pet_view.clone()]);
    let mut nearby = SessionVisibility::new("旁观者", MAP, 1_100, 1_050, &[pet_view]);

    // Act
    let message = crate::pets::level_effect_message(&player, 2);

    // Assert
    for visibility in [&mut owner, &mut nearby] {
        assert!(matches!(
            visibility.filter_map_event(message.clone(), MAP, 1_000, 1_000),
            Some(S2cMsg::SkillPresentation {
                kind: SkillPresentationKind::ActorEffect,
                ref actor_id,
                ref skill_id,
                ..
            }) if actor_id == "entity/pet/升级者" && skill_id == "效果/升级/002"
        ));
    }
}

#[tokio::test]
async fn every_level_up_sends_the_source_congratulation_to_nearby_players() {
    // Arrange
    let player = leveled_player();
    let world = shared_world_with_map();
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    let (far_sender, mut far_receiver) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut world = world.lease().await;
        world.online.insert(player.name.clone(), player.clone());
        world.mailboxes.messages.attach(player.name.clone(), sender);
        let far = PlayerState {
            name: "远方客".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: MAP.into(),
                x: 6_000,
                y: 6_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        world.online.insert(far.name.clone(), far.clone());
        world.mailboxes.messages.attach(far.name, far_sender);
    }

    // Act
    publish_player_level_effect(&player, &world).await;

    // Assert
    assert!(matches!(
        receiver.try_recv(),
        Ok(S2cMsg::Chat { channel, ref text, .. })
            if channel == xlqy3_shared::chat_channel::SYSTEM && text == "恭喜『升级者』升到了11级"
    ));
    assert!(far_receiver.try_recv().is_err());
}
