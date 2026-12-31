//! Map events are delivered by the world (stage 3c): after an access, each
//! event a map broadcast goes to every connected player on that map, on its
//! `map_events` lane; a session keeps the events at or after its
//! subscription.

use std::collections::HashMap;

use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::*;

fn world_with_maps() -> SharedWorld {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    for map in ["送达甲图", "送达乙图"] {
        world.maps.insert(map.into(), MapInstance::new(map.into()));
    }
    share(world)
}

fn connect(
    world: &mut World,
    name: &str,
    map: &str,
) -> tokio::sync::mpsc::Receiver<MapEventDelivery> {
    let player = PlayerState {
        name: name.into(),
        map: map.into(),
        ..PlayerState::default()
    };
    world.online.insert(name.into(), player);
    world.mailboxes.map_events.open(name);
    world.mailboxes.map_events.take_receiver(name).unwrap()
}

fn chat(text: &str) -> S2cMsg {
    xlqy3_shared::chat_channel::system_text(text)
}

fn text_of(message: &S2cMsg) -> &str {
    match message {
        S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } => text,
        other => panic!("not a chat line: {other:?}"),
    }
}

#[tokio::test]
async fn a_map_event_reaches_the_players_on_that_map_after_the_access() {
    // Arrange: one player on each map.
    let world = world_with_maps();
    let (mut here, mut elsewhere) = {
        let mut world = world.lease().await;
        (
            connect(&mut world, "在甲", "送达甲图"),
            connect(&mut world, "在乙", "送达乙图"),
        )
    };

    // Act: broadcast inside one access; delivery happens when it ends.
    let during = {
        let world_access = world.lease().await;
        world_access.maps["送达甲图"].broadcast(chat("甲图事件"));
        here.try_recv().is_ok()
    };

    // Assert
    assert!(!during, "nothing is delivered while the access lasts");
    let delivered = here.try_recv().expect("the player on the map gets it");
    assert_eq!(&*delivered.map_id, "送达甲图");
    assert_eq!(text_of(&delivered.event), "甲图事件");
    assert!(
        elsewhere.try_recv().is_err(),
        "a player on another map does not"
    );
}

#[tokio::test]
async fn a_subscription_keeps_only_events_from_its_start() {
    // Arrange: an event, then a subscription, then another event.
    let world = world_with_maps();
    let mut lane = connect(&mut *world.lease().await, "订阅者", "送达甲图");
    world.lease().await.maps["送达甲图"].broadcast(chat("订阅前"));
    let subscription = world.lease().await.maps["送达甲图"].subscribe();
    world.lease().await.maps["送达甲图"].broadcast(chat("订阅后"));

    // Act
    let kept = std::iter::from_fn(|| lane.try_recv().ok())
        .filter(|delivery| subscription.accepts(delivery))
        .map(|delivery| text_of(&delivery.event).to_owned())
        .collect::<Vec<_>>();

    // Assert
    assert_eq!(kept, ["订阅后"]);
}

#[tokio::test]
async fn a_map_nobody_is_on_drops_its_events() {
    // Arrange
    let world = world_with_maps();
    world.lease().await.maps["送达乙图"].broadcast(chat("无人"));

    // Act: someone arrives later.
    let mut lane = connect(&mut *world.lease().await, "后来者", "送达乙图");
    drop(world.lease().await);

    // Assert
    assert!(lane.try_recv().is_err());
}

#[tokio::test]
async fn coalesced_delivery_waits_for_the_frame_flush() {
    // Arrange
    let world = world_with_maps();
    let mut lane = {
        let mut world = world.lease().await;
        world.tick_coalesces_map_events = true;
        connect(&mut world, "合批甲", "送达甲图")
    };

    // Act
    {
        let w = world.lease().await;
        w.maps["送达甲图"].broadcast(chat("帧内一"));
        w.maps["送达甲图"].broadcast(chat("帧内二"));
    }
    let before_flush = lane.try_recv().ok();
    world.lease().await.deliver_map_events_now();

    // Assert
    assert!(before_flush.is_none());
    let first = lane.try_recv().expect("first coalesced event");
    let second = lane.try_recv().expect("second coalesced event");
    assert_eq!(text_of(&first.event), "帧内一");
    assert_eq!(text_of(&second.event), "帧内二");
}

#[tokio::test]
async fn everyone_on_the_map_gets_the_same_event_encoded_once() {
    // Arrange: two players on one map.
    let world = world_with_maps();
    let (mut first, mut second) = {
        let mut world = world.lease().await;
        (
            connect(&mut world, "同图甲", "送达甲图"),
            connect(&mut world, "同图乙", "送达甲图"),
        )
    };

    // Act
    world.lease().await.maps["送达甲图"].broadcast(chat("同一条"));
    let first = first.try_recv().unwrap().event;
    let second = second.try_recv().unwrap().event;

    // Assert
    assert!(Arc::ptr_eq(&first, &second));
    assert!(std::ptr::eq(first.frame(), second.frame()));
    assert_eq!(
        first.frame(),
        xlqy3_shared::encode::encode_s2c(&chat("同一条"))
    );
}

#[tokio::test]
async fn an_event_is_shared_unless_it_means_something_else_to_the_viewer() {
    // Arrange: a player the viewer has not met yet walks into view.
    let world = world_with_maps();
    let world = &mut *world.lease().await;
    for (name, x) in [("观者", 1_000), ("来者", 1_100)] {
        let player = PlayerState {
            name: name.into(),
            map: "送达甲图".into(),
            x,
            y: 1_000,
            ..PlayerState::default()
        };
        world.online.insert(name.into(), player);
    }
    let npc = player_view(&world.online["来者"], &world.data);
    let changed = S2cMsg::NpcChanged { npc };
    let mut view = SessionVisibility::new("观者", "送达甲图", 1_000, 1_000, &[]);

    // Act
    let mut told = || {
        view.filter_map_event_in(&changed, "送达甲图", 1_000, 1_000, world)
            .expect("in view")
    };
    let (met, seen) = (told(), told());

    // Assert
    assert!(matches!(met, Cow::Owned(S2cMsg::NpcSpawned { .. })));
    assert!(matches!(seen, Cow::Borrowed(event) if std::ptr::eq(event, &changed)));
}
