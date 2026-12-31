//! Map event queues: nothing a map broadcasts within one frame is lost, and a
//! closed session's mailbox does not stay behind.

use super::*;

#[test]
fn a_flood_within_one_frame_keeps_every_event_in_order() {
    let map = MapInstance::new("杭州城".to_string());
    for i in 0..25_000_u32 {
        map.broadcast(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: format!("flood-{i}"),
        });
    }
    let waiting = map.undelivered.borrow();
    assert_eq!(waiting.len(), 25_000);
    assert!(waiting.iter().map(|(seq, _)| *seq).eq(0..25_000));
}

#[test]
fn g01_deliver_map_events_prunes_closed_mailboxes() {
    let mut world = World::new(
        Default::default(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    let rx = world.mailboxes.map_events.open_owned("断线玩家");
    let mut p = xlqy3_shared::models::PlayerState::default();
    p.name = "断线玩家".into();
    p.map = "杭州城".into();
    world.online.insert("断线玩家".into(), p);
    world
        .maps
        .insert("杭州城".into(), MapInstance::new("杭州城".to_string()));
    drop(rx); // simulate disconnected receiver
    world.maps["杭州城"].broadcast(S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: "tick".into(),
    });
    world.deliver_map_events();
    assert!(
        !world.mailboxes.map_events.is_open("断线玩家"),
        "closed map_events mailbox must be pruned automatically"
    );
}
