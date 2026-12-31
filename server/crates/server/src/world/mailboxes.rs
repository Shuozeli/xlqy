//! Where messages and events for one online character go.
//!
//! Every character with an owner (a connected session or a parked character's
//! loop) has a mailbox: one typed lane per kind of delivery. Code that wants
//! to reach a character names it and posts to the lane, resolved at the time
//! of the post; the owner drains the lanes it holds the receivers of
//! (`session::SessionChannels`). This is the single entry point for the
//! design's `Send` / `Event` effects (docs/design/engine-framework.md §4.2):
//! when characters move into a world owner (stage 3a), only this module
//! changes, not its callers.
//!
//! The lanes and their priority are unchanged from the per-kind sender and
//! receiver maps they replace.

use std::cell::RefCell;
use std::collections::HashMap;

use tokio::sync::mpsc;
use xlqy3_shared::models::S2cMsg;

use super::{
    CombatSessionEvent, FriendListSessionEvent, GoldUpdateSessionEvent, LaterStep, NpcAggroHit,
    RemoteRecallSessionEvent,
};

/// How much may wait for one character on one lane. A session that reads
/// never comes near it: a crowded map's burst is a few thousand events. One
/// that fell this far behind is disconnected ([`Mailboxes::hang_up_stalled`])
/// so it can log in again to a complete picture; nothing is dropped from the
/// middle of a session that goes on. An empty lane costs no memory for it.
pub(crate) const LANE_CAPACITY: usize = 32_768;

/// A character's address on one lane, kept to post after the world is
/// closed (a two-step exchange that waits for the owner's answer, or a
/// fan-out built first and sent later).
#[derive(Debug)]
pub(crate) struct Address<T>(mpsc::Sender<T>);

impl<T> Clone for Address<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Address<T> {
    /// Post `item`; an error when the owner has gone or the bounded lane is full.
    pub(crate) fn send(&self, item: T) -> Result<(), mpsc::error::TrySendError<T>> {
        self.0.try_send(item)
    }
}

/// One kind of delivery for every character: the posting side, and the
/// receiving side until the owner takes it.
#[derive(Debug)]
pub(crate) struct Lane<T> {
    senders: HashMap<String, mpsc::Sender<T>>,
    receivers: HashMap<String, mpsc::Receiver<T>>,
    /// Characters whose lane was full.
    stalled: RefCell<Vec<String>>,
}

impl<T> Default for Lane<T> {
    fn default() -> Self {
        Self {
            senders: HashMap::new(),
            receivers: HashMap::new(),
            stalled: RefCell::default(),
        }
    }
}

impl<T> Lane<T> {
    /// Open `name`'s lane; the receiver waits here until its owner takes it
    /// ([`Self::take_receiver`]). Reopening replaces the previous lane.
    pub(crate) fn open(&mut self, name: &str) {
        let (sender, receiver) = mpsc::channel(LANE_CAPACITY);
        self.senders.insert(name.to_string(), sender);
        self.receivers.insert(name.to_string(), receiver);
    }

    /// Open `name`'s lane and hand the receiver straight to the caller, its
    /// owner.
    pub(crate) fn open_owned(&mut self, name: &str) -> mpsc::Receiver<T> {
        let (sender, receiver) = mpsc::channel(LANE_CAPACITY);
        self.senders.insert(name.to_string(), sender);
        receiver
    }

    /// The receiver [`Self::open`] left for `name`'s owner, once.
    pub(crate) fn take_receiver(&mut self, name: &str) -> Option<mpsc::Receiver<T>> {
        self.receivers.remove(name)
    }

    /// Close `name`'s lane: nothing can be posted to it any more.
    pub(crate) fn close(&mut self, name: &str) {
        self.senders.remove(name);
        self.receivers.remove(name);
    }

    /// Post `item` to `name`. False when the lane is closed, its owner has
    /// gone, or the bounded lane is full.
    pub(crate) fn post(&self, name: &str, item: T) -> bool {
        let Some(sender) = self.senders.get(name) else {
            return false;
        };
        match sender.try_send(item) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Closed(_)) => false,
            Err(mpsc::error::TrySendError::Full(_)) => {
                self.stalled.borrow_mut().push(name.to_owned());
                false
            }
        }
    }

    /// `name`'s address, to post after the world is closed.
    pub(crate) fn address(&self, name: &str) -> Option<Address<T>> {
        self.senders.get(name).cloned().map(Address)
    }

    pub(crate) fn is_open(&self, name: &str) -> bool {
        self.senders.contains_key(name)
    }

    pub(crate) fn is_closed(&self, name: &str) -> bool {
        self.senders.get(name).is_some_and(mpsc::Sender::is_closed)
    }

    /// Every character this lane is open for.
    pub(crate) fn names(&self) -> impl Iterator<Item = String> {
        self.senders.keys().cloned().collect::<Vec<_>>().into_iter()
    }

    /// Every open lane's character and address.
    pub(crate) fn addresses(&self) -> impl Iterator<Item = (String, Address<T>)> {
        self.senders
            .iter()
            .map(|(name, sender)| (name.clone(), Address(sender.clone())))
            .collect::<Vec<_>>()
            .into_iter()
    }

    fn rekey(&mut self, old_name: &str, new_name: &str) {
        super::rekey_name_entry(&mut self.senders, old_name, new_name);
        super::rekey_name_entry(&mut self.receivers, old_name, new_name);
    }

    /// Attach a lane whose receiver the test keeps.
    #[cfg(test)]
    pub(crate) fn attach(&mut self, name: String, sender: mpsc::Sender<T>) {
        self.senders.insert(name, sender);
    }

    /// Leave a receiver for `name`'s owner to take, as [`Self::open`] does.
    #[cfg(test)]
    pub(crate) fn leave_receiver(&mut self, name: String, receiver: mpsc::Receiver<T>) {
        self.receivers.insert(name, receiver);
    }

    /// How many characters this lane is open for.
    #[cfg(test)]
    pub(crate) fn open_count(&self) -> usize {
        self.senders.len()
    }

    #[cfg(test)]
    pub(crate) fn has_receiver(&self, name: &str) -> bool {
        self.receivers.contains_key(name)
    }
}

/// Every character's mailbox. Every lane is bounded (`LANE_CAPACITY`).
#[derive(Debug, Default)]
pub(crate) struct Mailboxes {
    /// Private world-tick intents. The owning authenticated session applies
    /// and persists each hit before any public combat event is released.
    /// Open only while a link is attached.
    pub npc_hits: Lane<NpcAggroHit>,
    pub combat: Lane<CombatSessionEvent>,
    /// Open only while a link is attached.
    pub gold_updates: Lane<GoldUpdateSessionEvent>,
    /// Shared-player task operations and process-player rewards are prepared
    /// and adopted by each character's owning session, with the initiating
    /// command or world timer coordinating the durable commit.
    pub remote_recall: Lane<RemoteRecallSessionEvent>,
    /// Open only while a link is attached.
    pub friend_list: Lane<FriendListSessionEvent>,
    /// Private transport delivery (scoped chat, direct trade, team and
    /// friend projections). Unlike map broadcasts, these messages are never
    /// exposed to unrelated clients. Open exactly while a client is attached,
    /// so it is also the connected-character population.
    pub messages: Lane<S2cMsg>,
    /// Step two of what the session asked storage (`World::ask_storage`) or
    /// a worker (`World::ask_worker`). Open only while a link is attached.
    pub later: Lane<LaterStep>,
    /// The events of the map the character is on, delivered by the world
    /// after every access (stage 3c, `World::deliver_map_events`) instead of
    /// a per-session channel subscription. Bounded to `LANE_CAPACITY`
    /// so a stalled session cannot accumulate unbounded memory. Open only
    /// while a link is attached.
    pub map_events: Lane<super::MapEventDelivery>,
}

impl Mailboxes {
    /// Disconnect every character whose session no longer takes what is sent
    /// to it: its link lanes close, which ends the session
    /// (`SessionChannelEvent::Stalled`).
    pub(crate) fn hang_up_stalled(&mut self) {
        let mut stalled = self.npc_hits.stalled.take();
        stalled.append(&mut self.combat.stalled.take());
        stalled.append(&mut self.gold_updates.stalled.take());
        stalled.append(&mut self.remote_recall.stalled.take());
        stalled.append(&mut self.friend_list.stalled.take());
        stalled.append(&mut self.messages.stalled.take());
        stalled.append(&mut self.later.stalled.take());
        stalled.append(&mut self.map_events.stalled.take());
        stalled.sort();
        stalled.dedup();
        for name in stalled {
            tracing::error!(
                character = %name,
                waiting = LANE_CAPACITY,
                "a session no longer takes its events; disconnecting it"
            );
            self.close_link_lanes(&name);
        }
    }

    /// Whether a session or a parked character's actor owns `name`: the owner lanes
    /// (combat, remote recall) are open exactly while one does.
    pub(crate) fn has_owner(&self, name: &str) -> bool {
        self.combat.is_open(name)
    }

    /// Open every lane of a character whose session just took ownership.
    pub(crate) fn open_all(&mut self, name: &str) {
        self.npc_hits.open(name);
        self.combat.open(name);
        self.gold_updates.open(name);
        self.remote_recall.open(name);
        self.friend_list.open(name);
        self.messages.open(name);
        self.later.open(name);
        self.map_events.open(name);
    }

    /// Close the lanes that exist only while a client is attached; the
    /// parked character's loop keeps combat and remote recall.
    pub(crate) fn close_link_lanes(&mut self, name: &str) {
        self.npc_hits.close(name);
        self.gold_updates.close(name);
        self.friend_list.close(name);
        self.messages.close(name);
        self.later.close(name);
        self.map_events.close(name);
    }

    /// Close every lane of a character that has no owner any more.
    pub(crate) fn close_all(&mut self, name: &str) {
        self.close_link_lanes(name);
        self.combat.close(name);
        self.remote_recall.close(name);
    }

    /// Move every lane of a renamed character to its new name.
    pub(crate) fn rekey(&mut self, old_name: &str, new_name: &str) {
        self.npc_hits.rekey(old_name, new_name);
        self.combat.rekey(old_name, new_name);
        self.gold_updates.rekey(old_name, new_name);
        self.remote_recall.rekey(old_name, new_name);
        self.friend_list.rekey(old_name, new_name);
        self.messages.rekey(old_name, new_name);
        self.later.rekey(old_name, new_name);
        self.map_events.rekey(old_name, new_name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(text: &str) -> S2cMsg {
        xlqy3_shared::chat_channel::system_text(text)
    }

    #[test]
    fn a_post_reaches_the_owner_that_took_the_receiver() {
        // Arrange
        let mut lane = Lane::<S2cMsg>::default();
        lane.open("甲");
        let mut receiver = lane.take_receiver("甲").unwrap();

        // Act
        let posted = lane.post("甲", chat("hi"));

        // Assert
        assert!(posted);
        assert!(receiver.try_recv().is_ok());
        assert!(lane.take_receiver("甲").is_none());
    }

    #[test]
    fn bounded_map_events_lane_refuses_overflow_without_unbounded_growth() {
        // Arrange
        let mut lane = Lane::<u32>::default();
        lane.open("甲");
        let _receiver = lane.take_receiver("甲").unwrap();

        // Act: fill to capacity, then post one more
        for i in 0..LANE_CAPACITY as u32 {
            assert!(lane.post("甲", i), "post {i} should succeed");
        }
        let overflow = lane.post("甲", LANE_CAPACITY as u32);

        // Assert: bounded channel rejects overflow cleanly instead of growing RAM
        assert!(!overflow);
    }

    #[test]
    fn a_session_that_stopped_reading_is_disconnected_and_others_stay() {
        // Arrange
        let mut mailboxes = Mailboxes::default();
        mailboxes.open_all("甲");
        mailboxes.open_all("乙");
        let mut stuck = mailboxes.messages.take_receiver("甲").unwrap();
        let mut events = mailboxes.map_events.take_receiver("甲").unwrap();

        // Act
        while mailboxes.messages.post("甲", chat("hi")) {}
        mailboxes.hang_up_stalled();

        // Assert: what was sent before is still there, in order, then the end.
        let mut waiting = 0;
        while stuck.try_recv().is_ok() {
            waiting += 1;
        }
        assert_eq!(waiting, LANE_CAPACITY);
        assert!(matches!(
            events.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        assert!(!mailboxes.messages.is_open("甲") && mailboxes.combat.is_open("甲"));
        assert!(mailboxes.messages.is_open("乙"));
    }

    #[test]
    fn mailboxes_module_never_uses_unbounded_channels() {
        let source = include_str!("mailboxes.rs");
        let code = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(
            !code.contains("unbounded_channel"),
            "mailboxes.rs must use bounded channels only"
        );
        assert!(
            !code.contains("UnboundedSender"),
            "mailboxes.rs must use bounded Sender"
        );
        assert!(
            !code.contains("UnboundedReceiver"),
            "mailboxes.rs must use bounded Receiver"
        );
    }

    #[test]
    fn a_post_to_a_closed_lane_is_refused() {
        // Arrange
        let mut lane = Lane::<S2cMsg>::default();
        lane.open("甲");
        lane.close("甲");

        // Act
        let posted = lane.post("甲", chat("hi"));

        // Assert
        assert!(!posted);
        assert!(lane.address("甲").is_none());
    }

    #[test]
    fn a_post_after_the_owner_left_is_refused() {
        // Arrange
        let mut lane = Lane::<S2cMsg>::default();
        let receiver = lane.open_owned("甲");
        drop(receiver);

        // Act
        let posted = lane.post("甲", chat("hi"));

        // Assert
        assert!(!posted);
        assert!(lane.is_open("甲"));
    }

    #[test]
    fn an_address_kept_for_later_still_delivers() {
        // Arrange
        let mut lane = Lane::<S2cMsg>::default();
        let mut receiver = lane.open_owned("甲");
        let address = lane.address("甲").unwrap();

        // Act
        let sent = address.send(chat("later"));

        // Assert
        assert!(sent.is_ok());
        assert!(receiver.try_recv().is_ok());
    }

    #[test]
    fn parking_keeps_only_the_owner_lanes() {
        // Arrange
        let mut mailboxes = Mailboxes::default();
        mailboxes.open_all("甲");

        // Act
        mailboxes.close_link_lanes("甲");

        // Assert
        let open = [
            mailboxes.npc_hits.is_open("甲"),
            mailboxes.combat.is_open("甲"),
            mailboxes.gold_updates.is_open("甲"),
            mailboxes.remote_recall.is_open("甲"),
            mailboxes.friend_list.is_open("甲"),
            mailboxes.messages.is_open("甲"),
        ];
        assert_eq!(open, [false, true, false, true, false, false]);
        assert!(!mailboxes.later.is_open("甲"));
    }

    #[test]
    fn a_rename_moves_every_lane_and_its_waiting_receiver() {
        // Arrange
        let mut mailboxes = Mailboxes::default();
        mailboxes.open_all("旧名");

        // Act
        mailboxes.rekey("旧名", "新名");

        // Assert
        assert!(!mailboxes.messages.is_open("旧名"));
        assert!(mailboxes.messages.is_open("新名"));
        assert!(mailboxes.remote_recall.take_receiver("新名").is_some());
        assert!(mailboxes.combat.take_receiver("旧名").is_none());
    }
}
