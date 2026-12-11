//! A session's view rests in the world between its handlers (stage 3c,
//! [`SessionView`]): the session takes it for a handler and puts it back, so
//! a change the world makes meanwhile becomes the session's; it goes when the
//! session gives the character up.

use std::collections::HashMap;

use xlqy3_shared::models::PlayerState;

use super::*;

fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "视野图".into(),
            x: 10,
            y: 12,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn connected_world(viewer: &PlayerState, token: &str) -> World {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.online.insert(viewer.name.clone(), viewer.clone());
    world.owners.linked.insert(
        viewer.name.clone(),
        engine_session::online::Linked {
            account: "视野账号".into(),
            token: token.into(),
            link: ActiveCharacterSession {
                screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                dialogue_selection: 0,
                takeover: Default::default(),
                locale: Default::default(),
            },
        },
    );
    world
}

fn resting_view(viewer: &PlayerState) -> SessionView {
    let mut visibility = SessionVisibility::new_with_items(
        &viewer.name,
        &viewer.location.map,
        ClientView::player_centred(viewer.location.x, viewer.location.y),
        &[],
        &[],
    );
    let mut subscription = Some(MapSubscription {
        map_id: viewer.location.map.clone(),
        from_seq: 0,
    });
    SessionView::rest(viewer, &mut visibility, &mut subscription)
}

#[test]
fn resting_moves_the_view_out_of_the_handler() {
    // Arrange
    let viewer = player("视野甲");
    let mut visibility = SessionVisibility::new_with_items(
        &viewer.name,
        &viewer.location.map,
        ClientView::player_centred(viewer.location.x, viewer.location.y),
        &[],
        &[],
    );
    visibility.visible_ids.introduce("entity/npc/视野怪".into());
    let mut subscription = Some(MapSubscription {
        map_id: viewer.location.map.clone(),
        from_seq: 7,
    });

    // Act
    let view = SessionView::rest(&viewer, &mut visibility, &mut subscription);

    // Assert
    assert!(view.visibility.visible_ids.knows("entity/npc/视野怪"));
    assert_eq!(
        view.subscription,
        Some(MapSubscription {
            map_id: "视野图".into(),
            from_seq: 7,
        })
    );
    assert!(
        visibility.visible_ids.is_empty(),
        "the handler keeps only a placeholder"
    );
    assert_eq!(subscription, None);
}

#[test]
fn leaving_drops_the_resting_view() {
    // Arrange
    let viewer = player("视野乙");
    let mut world = connected_world(&viewer, "当前令牌");
    let view = resting_view(&viewer);
    world.session_views.insert(viewer.name.clone(), view);

    // Act
    let left =
        crate::session::unregister_online_player_in(&mut world, "视野账号", &viewer, "当前令牌");

    // Assert
    assert!(left);
    assert!(!world.session_views.contains_key(&viewer.name));
}

#[test]
fn a_replaced_session_leaving_keeps_the_new_sessions_view() {
    // Arrange: a newer session owns the character and has parked its view.
    let viewer = player("视野丙");
    let mut world = connected_world(&viewer, "新令牌");
    let view = resting_view(&viewer);
    world.session_views.insert(viewer.name.clone(), view);

    // Act
    let left =
        crate::session::unregister_online_player_in(&mut world, "视野账号", &viewer, "旧令牌");

    // Assert
    assert!(!left);
    assert!(world.session_views.contains_key(&viewer.name));
}

#[test]
fn a_view_the_world_set_while_the_handler_ran_wins() {
    // Arrange: the handler took its view; meanwhile the world gave the
    // character a view on another map.
    let viewer = player("视野丁");
    let mut world = connected_world(&viewer, "令牌");
    world.rest_session_view(&viewer.name, resting_view(&viewer));
    let handlers = world.take_session_view(&viewer.name).unwrap();
    let mut moved = viewer.clone();
    moved.location.map = "新视野图".into();
    world.rest_session_view(&moved.name, resting_view(&moved));

    // Act
    world.rest_session_view(&viewer.name, handlers);

    // Assert
    let view = world.take_session_view(&viewer.name).unwrap();
    assert_eq!(view.visibility.map_id, "新视野图");
    assert_eq!(view.subscription.unwrap().map_id, "新视野图");
}
