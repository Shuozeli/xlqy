use std::collections::HashMap;

use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::*;
use crate::world::{MapInstance, World};

const MAP: &str = "杭州城";

fn player(name: &str, level: u8) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: level,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn world() -> World {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    world.data_mut().pk_rules.allow_feud = true;
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    world
}

#[tokio::test]
async fn a_job_runs_on_the_world_copy_and_the_session_takes_it_back() {
    // Arrange: the world holds the player; the session's copy is an older
    // cache of it (another player's job changed the world's copy since).
    let mut world = world();
    world.online.insert("甲".into(), player("甲", 11));
    let world = crate::world::share(world);
    let mut session_copy = player("甲", 10);

    // Act
    let seen = run(&world, &mut session_copy, |world, name| {
        let player = world.online.get_mut(name).unwrap();
        let seen = player.progress.level;
        player.wallet.gold = 77;
        seen
    })
    .await;

    // Assert
    assert_eq!(seen, 11, "the job sees the world's copy");
    assert_eq!(
        session_copy.progress.level, 11,
        "the session's cache is refreshed"
    );
    assert_eq!(
        session_copy.wallet.gold, 77,
        "the session takes the result back"
    );
    assert_eq!(world.lease().await.online["甲"].wallet.gold, 77);
}

#[tokio::test]
async fn a_player_who_was_not_online_is_not_left_in_the_world() {
    // Arrange
    let world = crate::world::share(world());
    let mut session_copy = player("乙", 10);

    // Act
    run(&world, &mut session_copy, |world, name| {
        world.online.get_mut(name).unwrap().wallet.gold = 5;
    })
    .await;

    // Assert
    assert_eq!(session_copy.wallet.gold, 5);
    assert!(!world.lease().await.online.contains_key("乙"));
}

#[test]
fn switching_pk_mode_answers_the_player_and_shows_the_map() {
    // Arrange
    let mut world = world();
    world.online.insert("甲".into(), player("甲", 40));
    let mut map_events = world.maps[MAP].observe();
    let now = world.simulation_clock.now();

    // Act
    let replies = set_pk_mode(&mut world, "甲", crate::social::PK_MODE_DUEL, now);

    // Assert
    assert_eq!(world.online["甲"].standing.pk, crate::social::PK_MODE_DUEL);
    assert!(matches!(replies[0], S2cMsg::PkUpdate { pk, .. } if pk == crate::social::PK_MODE_DUEL));
    assert!(matches!(&replies[1], S2cMsg::Chat { text, .. } if text.contains("切磋")));
    assert!(matches!(
        map_events.try_recv(),
        Ok(S2cMsg::NpcChanged { .. })
    ));
}

#[test]
fn a_refused_switch_only_explains_why() {
    // Arrange: level 29 may not choose 仇杀.
    let mut world = world();
    world.online.insert("甲".into(), player("甲", 29));
    let mut map_events = world.maps[MAP].observe();
    let now = world.simulation_clock.now();

    // Act
    let replies = set_pk_mode(&mut world, "甲", crate::social::PK_MODE_FEUD, now);

    // Assert
    assert_eq!(world.online["甲"].standing.pk, crate::social::PK_MODE_PEACE);
    assert!(matches!(&replies[..], [S2cMsg::Chat { text, .. }] if text.contains("30级")));
    assert!(map_events.try_recv().is_err());
}
