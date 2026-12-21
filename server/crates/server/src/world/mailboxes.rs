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
use std::sync::{Arc, RwLock};

use tokio::sync::mpsc;
use xlqy3_shared::models::S2cMsg;

use super::{
    CombatSessionEvent, FriendListSessionEvent, GoldUpdateSessionEvent, NpcAggroHit,
    RemoteRecallSessionEvent, StorageResult,
};

/// Bounded capacity for every per-character mailbox lane so a stalled or slow
/// session can never cause unbounded server memory growth.
pub(crate) const LANE_CAPACITY: usize = 512;

/// A character's address on one lane, kept to post after the world lock is
/// released (a two-step exchange that waits for the owner's answer, or a
/// fan-out built under the lock and sent outside it).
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

#[derive(Debug)]
struct LaneInner<T> {
    senders: HashMap<String, mpsc::Sender<T>>,
    receivers: HashMap<String, mpsc::Receiver<T>>,
}

impl<T> Default for LaneInner<T> {
    fn default() -> Self {
        Self {
            senders: HashMap::new(),
            receivers: HashMap::new(),
        }
    }
}

/// One kind of delivery for every character: the posting side, and the
/// receiving side until the owner takes it. Bounded to `LANE_CAPACITY` and
/// backed by an independent per-lane `RwLock` so cross-map posts never need
/// `world.lease()`.
#[derive(Debug)]
pub(crate) struct Lane<T> {
    inner: Arc<RwLock<LaneInner<T>>>,
}

impl<T> Clone for Lane<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T> Default for Lane<T> {
    fn default() -> Self {
        Self {
            inner: Arc::new(RwLock::new(LaneInner::default())),
        }
    }
}

impl<T> Lane<T> {
    /// Open `name`'s lane; the receiver waits here until its owner takes it
    /// ([`Self::take_receiver`]). Reopening replaces the previous lane.
    pub(crate) fn open(&self, name: &str) {
        let (sender, receiver) = mpsc::channel(LANE_CAPACITY);
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.senders.insert(name.to_string(), sender);
        guard.receivers.insert(name.to_string(), receiver);
    }

    /// Open `name`'s lane and hand the receiver straight to the caller, its
    /// owner.
    pub(crate) fn open_owned(&self, name: &str) -> mpsc::Receiver<T> {
        let (sender, receiver) = mpsc::channel(LANE_CAPACITY);
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.senders.insert(name.to_string(), sender);
        receiver
    }

    /// The receiver [`Self::open`] left for `name`'s owner, once.
    pub(crate) fn take_receiver(&self, name: &str) -> Option<mpsc::Receiver<T>> {
        self.inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .receivers
            .remove(name)
    }

    /// Close `name`'s lane: nothing can be posted to it any more.
    pub(crate) fn close(&self, name: &str) {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.senders.remove(name);
        guard.receivers.remove(name);
    }

    /// Post `item` to `name`. False when the lane is closed, its owner has
    /// gone, or the bounded lane is full.
    pub(crate) fn post(&self, name: &str, item: T) -> bool {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .senders
            .get(name)
            .is_some_and(|sender| sender.try_send(item).is_ok())
    }

    /// `name`'s address, to post after the world lock is released.
    pub(crate) fn address(&self, name: &str) -> Option<Address<T>> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .senders
            .get(name)
            .cloned()
            .map(Address)
    }

    pub(crate) fn is_open(&self, name: &str) -> bool {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .senders
            .contains_key(name)
    }

    pub(crate) fn is_closed(&self, name: &str) -> bool {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .senders
            .get(name)
            .is_some_and(mpsc::Sender::is_closed)
    }

    /// Every character this lane is open for.
    pub(crate) fn names(&self) -> impl Iterator<Item = String> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .senders
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// Every open lane's character and address.
    pub(crate) fn addresses(&self) -> impl Iterator<Item = (String, Address<T>)> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .senders
            .iter()
            .map(|(name, sender)| (name.clone(), Address(sender.clone())))
            .collect::<Vec<_>>()
            .into_iter()
    }

    fn rekey(&self, old_name: &str, new_name: &str) {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        super::rekey_name_entry(&mut guard.senders, old_name, new_name);
        super::rekey_name_entry(&mut guard.receivers, old_name, new_name);
    }

    /// Attach a lane whose receiver the test keeps.
    #[cfg(test)]
    pub(crate) fn attach(&self, name: String, sender: mpsc::Sender<T>) {
        self.inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .senders
            .insert(name, sender);
    }

    /// Leave a receiver for `name`'s owner to take, as [`Self::open`] does.
    #[cfg(test)]
    pub(crate) fn leave_receiver(&self, name: String, receiver: mpsc::Receiver<T>) {
        self.inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .receivers
            .insert(name, receiver);
    }

    /// How many characters this lane is open for.
    #[cfg(test)]
    pub(crate) fn open_count(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .senders
            .len()
    }

    #[cfg(test)]
    pub(crate) fn has_receiver(&self, name: &str) -> bool {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .receivers
            .contains_key(name)
    }
}

/// Every character's mailbox. Every lane is bounded (`LANE_CAPACITY`).
#[derive(Debug, Default, Clone)]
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
    /// a per-session channel subscription. Bounded to `LANE_CAPACITY`
    /// so a stalled session cannot accumulate unbounded memory. Open only
    /// while a link is attached.
    pub map_events: Lane<super::MapEventDelivery>,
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
        let lane = Lane::<S2cMsg>::default();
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
        let lane = Lane::<u32>::default();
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
        let lane = Lane::<S2cMsg>::default();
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
        let lane = Lane::<S2cMsg>::default();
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
        let lane = Lane::<S2cMsg>::default();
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
