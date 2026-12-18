//! Ordering across a session's private channels.
//!
//! A producer that sends a player a private message and then an event on
//! another channel must have them arrive in that order: a direct trade once
//! sent "committing" on the session-message channel before the request that
//! ended in "completed", and picking the later event first left the browser
//! on the stale "committing" window (trade_negative_two). A remote recall's
//! EnterMap, sent on the message channel, likewise precedes the new map's
//! events.

use super::{SessionChannelEvent, SessionChannels};
use tokio::sync::mpsc::channel;
use xlqy3_shared::models::S2cMsg;

fn channels_with_message_then_gold() -> SessionChannels {
    let (_npc_tx, npc_hit_rx) = channel(crate::world::mailboxes::LANE_CAPACITY);
    let (_reward_tx, combat_reward_rx) = channel(crate::world::mailboxes::LANE_CAPACITY);
    let (gold_tx, gold_update_rx) = channel(crate::world::mailboxes::LANE_CAPACITY);
    let (_recall_tx, remote_recall_rx) = channel(crate::world::mailboxes::LANE_CAPACITY);
    let (_friends_tx, friend_list_rx) = channel(crate::world::mailboxes::LANE_CAPACITY);
    let (message_tx, session_message_rx) = channel(crate::world::mailboxes::LANE_CAPACITY);
    message_tx
        .try_send(S2cMsg::Chat {
            channel: 0,
            from: String::new(),
            to: String::new(),
            text: "first".into(),
        })
        .unwrap();
    gold_tx
        .try_send(crate::world::GoldUpdateSessionEvent {
            gold: 1,
            store_gold: 0,
            item_gold: 0,
            reason: String::new(),
        })
        .unwrap();
    // Keep the senders alive for the receive below.
    std::mem::forget((
        _npc_tx,
        _reward_tx,
        gold_tx,
        _recall_tx,
        _friends_tx,
        message_tx,
    ));
    SessionChannels {
        npc_hit_rx,
        combat_reward_rx,
        gold_update_rx,
        remote_recall_rx,
        friend_list_rx,
        session_message_rx,
        storage_rx: tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY).1,
        map_event_rx: tokio::sync::mpsc::channel(crate::world::mailboxes::MAP_EVENTS_CAPACITY).1,
        checkpoint_rx: tokio::sync::mpsc::unbounded_channel().1,
    }
}

#[tokio::test]
async fn queued_session_messages_are_delivered_before_later_channel_events() {
    for _ in 0..64 {
        // Arrange
        let mut channels = channels_with_message_then_gold();

        // Act
        let first = channels.recv().await;

        // Assert
        assert!(matches!(
            first,
            Some(SessionChannelEvent::SessionMessage(_))
        ));
    }
}
