//! Where messages and events for one online character go.
//!
//! Every character with an owner (a connected session or the offline-trust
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

use std::collections::HashMap;

use tokio::sync::mpsc;
use xlqy3_shared::models::S2cMsg;

use super::{
    CombatSessionEvent, FriendListSessionEvent, GoldUpdateSessionEvent, NpcAggroHit,
    RemoteRecallSessionEvent, StorageResult,
};

/// A character's address on one lane, kept to post after the world lock is
/// released (a two-step exchange that waits for the owner's answer, or a
/// fan-out built under the lock and sent outside it).
#[derive(Debug)]
pub(crate) struct Address<T>(mpsc::UnboundedSender<T>);

impl<T> Clone for Address<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Address<T> {
    /// Post `item`; an error when the owner has gone.
    pub(crate) fn send(&self, item: T) -> Result<(), mpsc::error::SendError<T>> {
        self.0.send(item)
    }
}

/// One kind of delivery for every character: the posting side, and the
/// receiving side until the owner takes it.
#[derive(Debug)]
pub(crate) struct Lane<T> {
    senders: HashMap<String, mpsc::UnboundedSender<T>>,
    receivers: HashMap<String, mpsc::UnboundedReceiver<T>>,
}

impl<T> Default for Lane<T> {
    fn default() -> Self {
        Self {
            senders: HashMap::new(),
            receivers: HashMap::new(),
        }
    }
}

impl<T> Lane<T> {
    /// Open `name`'s lane; the receiver waits here until its owner takes it
    /// ([`Self::take_receiver`]). Reopening replaces the previous lane.
    pub(crate) fn open(&mut self, name: &str) {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.senders.insert(name.to_string(), sender);
        self.receivers.insert(name.to_string(), receiver);
    }

    /// Open `name`'s lane and hand the receiver straight to the caller, its
    /// owner.
    pub(crate) fn open_owned(&mut self, name: &str) -> mpsc::UnboundedReceiver<T> {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.senders.insert(name.to_string(), sender);
        receiver
    }

    /// The receiver [`Self::open`] left for `name`'s owner, once.
    pub(crate) fn take_receiver(&mut self, name: &str) -> Option<mpsc::UnboundedReceiver<T>> {
        self.receivers.remove(name)
    }

    /// Close `name`'s lane: nothing can be posted to it any more.
    pub(crate) fn close(&mut self, name: &str) {
        self.senders.remove(name);
        self.receivers.remove(name);
    }

    /// Post `item` to `name`. False when the lane is closed or its owner has
    /// gone.
    pub(crate) fn post(&self, name: &str, item: T) -> bool {
        self.senders
            .get(name)
            .is_some_and(|sender| sender.send(item).is_ok())
    }

    /// `name`'s address, to post after the world lock is released.
    pub(crate) fn address(&self, name: &str) -> Option<Address<T>> {
        self.senders.get(name).cloned().map(Address)
    }

    pub(crate) fn is_open(&self, name: &str) -> bool {
        self.senders.contains_key(name)
    }

    /// Every character this lane is open for.
    pub(crate) fn names(&self) -> impl Iterator<Item = &String> {
        self.senders.keys()
    }

    /// Every open lane's character and address.
    pub(crate) fn addresses(&self) -> impl Iterator<Item = (&String, Address<T>)> {
        self.senders
            .iter()
            .map(|(name, sender)| (name, Address(sender.clone())))
    }

    fn rekey(&mut self, old_name: &str, new_name: &str) {
        super::rekey_name_entry(&mut self.senders, old_name, new_name);
        super::rekey_name_entry(&mut self.receivers, old_name, new_name);
    }

    /// Attach a lane whose receiver the test keeps.
    #[cfg(test)]
    pub(crate) fn attach(&mut self, name: String, sender: mpsc::UnboundedSender<T>) {
        self.senders.insert(name, sender);
    }

    /// Leave a receiver for `name`'s owner to take, as [`Self::open`] does.
    #[cfg(test)]
    pub(crate) fn leave_receiver(&mut self, name: String, receiver: mpsc::UnboundedReceiver<T>) {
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

/// Bounded delivery lane for high-frequency map broadcasts so a stalled or
/// slow session can never cause unbounded server memory growth.
pub(crate) const MAP_EVENTS_CAPACITY: usize = 512;

#[derive(Debug)]
pub(crate) struct BoundedLane<T> {
    senders: HashMap<String, mpsc::Sender<T>>,
    receivers: HashMap<String, mpsc::Receiver<T>>,
}

impl<T> Default for BoundedLane<T> {
    fn default() -> Self {
        Self {
            senders: HashMap::new(),
            receivers: HashMap::new(),
        }
    }
}

impl<T> BoundedLane<T> {
    pub(crate) fn open(&mut self, name: &str) {
        let (sender, receiver) = mpsc::channel(MAP_EVENTS_CAPACITY);
        self.senders.insert(name.to_string(), sender);
        self.receivers.insert(name.to_string(), receiver);
    }

    pub(crate) fn take_receiver(&mut self, name: &str) -> Option<mpsc::Receiver<T>> {
        self.receivers.remove(name)
    }

    pub(crate) fn close(&mut self, name: &str) {
        self.senders.remove(name);
        self.receivers.remove(name);
    }

    pub(crate) fn post(&self, name: &str, item: T) -> bool {
        self.senders
            .get(name)
            .is_some_and(|sender| sender.try_send(item).is_ok())
    }

    pub(crate) fn is_open(&self, name: &str) -> bool {
        self.senders.contains_key(name)
    }

    pub(crate) fn rekey(&mut self, old_name: &str, new_name: &str) {
        if let Some(sender) = self.senders.remove(old_name) {
            self.senders.insert(new_name.to_string(), sender);
        }
        if let Some(receiver) = self.receivers.remove(old_name) {
            self.receivers.insert(new_name.to_string(), receiver);
        }
    }
}

/// Every character's mailbox.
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
    /// Results of storage jobs the session submitted to the storage writer
    /// (`World::storage_writer`). Open only while a link is attached.
    pub storage: Lane<StorageResult>,
    /// The events of the map the character is on, delivered by the world
    /// after every access (stage 3c, `World::deliver_map_events`) instead of
    /// a per-session channel subscription. Bounded to `MAP_EVENTS_CAPACITY`
    /// so a stalled session cannot accumulate unbounded memory. Open only
    /// while a link is attached.
    pub map_events: BoundedLane<super::MapEventDelivery>,
}

impl Mailboxes {
    /// Whether a session or offline trust owns `name`: the owner lanes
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
        self.storage.open(name);
        self.map_events.open(name);
    }

    /// Close the lanes that exist only while a client is attached; the
    /// offline-trust loop keeps combat and remote recall.
    pub(crate) fn close_link_lanes(&mut self, name: &str) {
        self.npc_hits.close(name);
        self.gold_updates.close(name);
        self.friend_list.close(name);
        self.messages.close(name);
        self.storage.close(name);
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
        self.storage.rekey(old_name, new_name);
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
        let mut lane = BoundedLane::<u32>::default();
        lane.open("甲");
        let _receiver = lane.take_receiver("甲").unwrap();

        // Act: fill to capacity, then post one more
        for i in 0..MAP_EVENTS_CAPACITY as u32 {
            assert!(lane.post("甲", i), "post {i} should succeed");
        }
        let overflow = lane.post("甲", MAP_EVENTS_CAPACITY as u32);

        // Assert: bounded channel rejects overflow cleanly instead of growing RAM
        assert!(!overflow);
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
    fn an_address_kept_past_the_lock_still_delivers() {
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
    fn leaving_for_offline_trust_keeps_only_the_owner_lanes() {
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
        assert!(!mailboxes.storage.is_open("甲"));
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
