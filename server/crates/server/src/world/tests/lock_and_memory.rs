//! G01 regression tests: World lock hold latency (< 2s) and bounded memory
//! queues (`MapInstance::undelivered`, dead `map_events` mailbox pruning, and
//! bounded NPC catch-up after a stall).

use super::*;

#[test]
fn g01_map_undelivered_broadcast_queue_stays_bounded_under_flood() {
    let map = MapInstance::new("杭州城".to_string());
    for i in 0..25_000_u32 {
        map.broadcast(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: format!("flood-{i}"),
        });
    }
    let len = map
        .undelivered
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .len();
    assert!(len <= 8_192, "undelivered queue grew unboundedly: {len}");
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
