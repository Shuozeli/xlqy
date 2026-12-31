//! One team: who is in it, who of them is online, and who leads it.
//!
//! A member who goes offline stays in the team, in the same place of the
//! list. [`Party::members`] are the ones who are online: everything that
//! counts heads or names teammates asks for them, so that somebody who is
//! away neither gives nor takes anything. [`Party::everybody`] is for the
//! list that players see, the save and the places that are taken.

use std::time::Duration;

use super::{PartyMember, PartyPolicy, MAX_PARTY_SIZE};

/// Who a team is as long as the server runs. A new leader or name does not
/// change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PartyId(pub(super) u64);

#[derive(Debug, Clone)]
pub struct Slot {
    pub id: String,
    pub meta: PartyMember,
    pub online: bool,
}

#[derive(Debug, Clone)]
pub struct Party {
    id: PartyId,
    leader: String,
    slots: Vec<Slot>,
    pub policy: PartyPolicy,
    /// Who gets the next thing when loot goes round.
    loot_turn: String,
    /// Once this time has come, the lead of an absent leader goes to somebody
    /// who is online.
    pub(super) lead_goes_at_ms: Option<u64>,
    /// Since when nobody of the team is online.
    pub(super) empty_since_ms: Option<u64>,
}

/// What time does to a team.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Passed {
    Nothing,
    /// Nobody is online any more. It has to be saved since when.
    Emptied,
    /// Nobody has been online for so long that the team is given up.
    GivenUp,
    /// The lead went from the absent leader of this name to somebody else.
    LeadWentOn(String),
}

impl Party {
    pub(super) fn new(id: PartyId, leader: PartyMember, online: bool) -> Self {
        Self {
            id,
            leader: leader.name.clone(),
            loot_turn: leader.name.clone(),
            slots: vec![Slot::new(leader, online)],
            policy: PartyPolicy::default(),
            lead_goes_at_ms: None,
            empty_since_ms: None,
        }
    }

    pub(super) const fn id(&self) -> PartyId {
        self.id
    }

    pub fn same_as(&self, other: &Self) -> bool {
        self.id == other.id
    }

    /// Who leads, also while away.
    pub fn leader(&self) -> &String {
        &self.leader
    }

    pub fn leader_is_online(&self) -> bool {
        self.member(&self.leader).is_some()
    }

    /// The members who are online, in the order of the list.
    pub fn members(&self) -> Vec<&Slot> {
        self.slots.iter().filter(|slot| slot.online).collect()
    }

    /// Everybody, whether online or not, in the order of the list.
    pub fn everybody(&self) -> &[Slot] {
        &self.slots
    }

    pub fn offline_count(&self) -> usize {
        self.slots.iter().filter(|slot| !slot.online).count()
    }

    /// Somebody who is away takes a place too.
    pub fn is_full(&self) -> bool {
        self.slots.len() >= MAX_PARTY_SIZE
    }

    /// The names of the members who are online, in the order of the list.
    pub fn present_ids(&self) -> Vec<String> {
        self.members().iter().map(|slot| slot.id.clone()).collect()
    }

    /// Somebody who is online.
    pub fn member(&self, name: &str) -> Option<&Slot> {
        self.slot(name).filter(|slot| slot.online)
    }

    pub fn member_mut(&mut self, name: &str) -> Option<&mut Slot> {
        self.slot_mut(name).filter(|slot| slot.online)
    }

    /// Somebody of the team, whether online or not.
    pub fn slot(&self, name: &str) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.id == name)
    }

    pub(super) fn slot_mut(&mut self, name: &str) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.id == name)
    }

    pub(super) fn add(&mut self, member: PartyMember, online: bool) {
        self.slots.push(Slot::new(member, online));
    }

    /// Take `name` out. The lead and the turn for loot go on to the next one
    /// in the list. A team without anybody is left empty.
    pub(super) fn remove(&mut self, name: &str) {
        let Some(at) = self.slots.iter().position(|slot| slot.id == name) else {
            return;
        };
        self.slots.remove(at);
        let next = self.next_from(at).map(|slot| slot.id.clone());
        let Some(next) = next else {
            return;
        };
        if self.leader == name {
            self.leader.clone_from(&next);
        }
        if self.loot_turn == name {
            self.loot_turn = next;
        }
    }

    pub(super) fn rename(&mut self, old: &str, new: &str) {
        if let Some(slot) = self.slot_mut(old) {
            new.clone_into(&mut slot.id);
            new.clone_into(&mut slot.meta.name);
        }
        for name in [&mut self.leader, &mut self.loot_turn] {
            if name == old {
                new.clone_into(name);
            }
        }
    }

    pub(super) fn set_leader(&mut self, name: &str) {
        name.clone_into(&mut self.leader);
        self.lead_goes_at_ms = None;
    }

    /// Whose turn it is for loot; it is the next one's after this. Whoever is
    /// away is passed over.
    pub fn next_round_robin(&mut self) -> Option<String> {
        let at = self.position_of_the_turn();
        let winner = self.next_from(at)?.id.clone();
        let after = self.slots.iter().position(|slot| slot.id == winner)? + 1;
        self.loot_turn = self.next_from(after)?.id.clone();
        Some(winner)
    }

    pub(super) fn loot_turn(&self) -> &str {
        &self.loot_turn
    }

    pub(super) fn set_loot_turn(&mut self, name: &str) {
        name.clone_into(&mut self.loot_turn);
    }

    fn position_of_the_turn(&self) -> usize {
        let turn = |slot: &Slot| slot.id == self.loot_turn;
        self.slots.iter().position(turn).unwrap_or(0)
    }

    /// The first one from `at` on, round the list, who is online, or else the
    /// one at `at`.
    fn next_from(&self, at: usize) -> Option<&Slot> {
        let round = || {
            let slots = self.slots.iter().cycle().skip(at);
            slots.take(self.slots.len())
        };
        round().find(|slot| slot.online).or_else(|| round().next())
    }

    /// It is `now_ms`. The lead of an absent leader goes on after `wait`, but
    /// not before `not_before_ms`; the time counts from when somebody else is
    /// there to take it.
    pub(super) fn pass_time(
        &mut self,
        now_ms: u64,
        wait: Duration,
        not_before_ms: u64,
        keep_empty: Duration,
    ) -> Passed {
        if self.members().is_empty() {
            self.lead_goes_at_ms = None;
            let Some(since) = self.empty_since_ms else {
                self.empty_since_ms = Some(now_ms);
                return Passed::Emptied;
            };
            let given_up = now_ms.saturating_sub(since) >= millis(keep_empty);
            return if given_up {
                Passed::GivenUp
            } else {
                Passed::Nothing
            };
        }
        self.empty_since_ms = None;
        if self.leader_is_online() {
            self.lead_goes_at_ms = None;
            return Passed::Nothing;
        }
        let at = *self.lead_goes_at_ms.get_or_insert(now_ms + millis(wait));
        if now_ms < at.max(not_before_ms) {
            return Passed::Nothing;
        }
        let was = self.leader.clone();
        let place = self.slots.iter().position(|slot| slot.id == was);
        let next = self
            .next_from(place.unwrap_or(0))
            .map(|slot| slot.id.clone());
        self.set_leader(&next.unwrap_or_else(|| was.clone()));
        Passed::LeadWentOn(was)
    }
}

impl Slot {
    fn new(meta: PartyMember, online: bool) -> Self {
        let id = meta.name.clone();
        Self { id, meta, online }
    }
}

fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}
