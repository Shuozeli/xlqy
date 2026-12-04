//! Ordering across a session's private channels.
//!
//! A direct trade's committer sends the partner its "committing" TradeState on
//! the session-message channel and only then the PrepareDirectTrade request on
//! the vending channel; the partner's reply ends with the terminal
//! "completed" state. Picking the vending event first left the browser on the
//! stale "committing" window after a completed trade (trade_negative_two).

use super::{SessionChannelEvent, SessionChannels};
use tokio::sync::mpsc::unbounded_channel;
use xlqy3_shared::models::S2cMsg;

fn channels_with_message_then_gold() -> SessionChannels {
    let (_npc_tx, npc_hit_rx) = unbounded_channel();
    let (_reward_tx, combat_reward_rx) = unbounded_channel();
    let (_vending_tx, vending_rx) = unbounded_channel();
    let (gold_tx, gold_update_rx) = unbounded_channel();
    let (_recall_tx, remote_recall_rx) = unbounded_channel();
    let (_friends_tx, friend_list_rx) = unbounded_channel();
    let (message_tx, session_message_rx) = unbounded_channel();
    message_tx
        .send(S2cMsg::Chat {
            channel: 0,
            from: String::new(),
            to: String::new(),
            text: "first".into(),
        })
        .unwrap();
    gold_tx
        .send(crate::world::GoldUpdateSessionEvent {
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
        _vending_tx,
        gold_tx,
        _recall_tx,
        _friends_tx,
        message_tx,
    ));
    SessionChannels {
        npc_hit_rx,
        combat_reward_rx,
        vending_rx,
        gold_update_rx,
        remote_recall_rx,
        friend_list_rx,
        session_message_rx,
        storage_rx: unbounded_channel().1,
        map_event_rx: unbounded_channel().1,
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
