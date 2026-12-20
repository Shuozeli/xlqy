//! party.rs — Server-authoritative party / group system for xlqy3.
//!
//! Roster membership, leadership, reconnect grace periods, round-robin
//! rotation, and O(1) member lookup are delegated to `mmorpg-party` (from
//! `realmkit`). This module provides the xlqy3-specific member metadata,
//! exp/loot distribution modes, `S2cMsg::TeamUpdate` projection, and source
//! experience formulas.
//!
//! Reference: originalxlqy2/GameServerMySQL/Src/GameMain.cpp::NpcBeKilled

use std::time::{Duration, Instant};

use mmorpg_party::{PartyConfig, PartyId, PartyRegistry};
use xlqy3_shared::models::{PlayerState, S2cMsg, TeamMember};

/// How long a member whose connection dropped keeps their team slot
/// (2026-11-23). A reconnect inside it restores the membership silently.
pub const TEAM_GRACE: Duration = Duration::from_secs(60);

/// One grace period that ran out (see [`PartyList::expire_absent`]).
#[derive(Debug, Clone)]
pub struct ExpiredAbsence {
    pub name: String,
    #[allow(dead_code)]
    pub was_leader: bool,
    /// The team left behind: its update and present members, or `None`
    /// when nobody is present (a sole member's team dissolves silently).
    pub team: Option<(S2cMsg, Vec<String>)>,
}

/// The selected server rejects a join only when the current roster already
/// contains six players (`GameMain.cpp::InviteJoinTeam/AcceptJoinTeam`).
pub const MAX_PARTY_SIZE: usize = 6;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum PartyExpMode {
    /// `m_ExpKind == 0`: the contributor keeps the main reward and nearby
    /// teammates receive a small additional share.
    #[default]
    Exclusive,
    /// `m_ExpKind == 1`: the bonus pool is divided by the full roster.
    Shared,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum PartyItemMode {
    /// `m_ItemKind == 0`: loot belongs to the highest-damage contributor.
    #[default]
    Personal,
    /// `m_ItemKind == 1`: every member of this party can pick it up.
    Free,
    /// `m_ItemKind == 2`: ownership rotates through the source roster order.
    RoundRobin,
}

/// xlqy3-specific distribution settings stored in `mmorpg_party::Party::policy`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PartyPolicy {
    pub exp_mode: PartyExpMode,
    pub item_mode: PartyItemMode,
}

// ── Party member snapshot ─────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct PartyMember {
    pub name: String,
    pub level: u8,
    pub profession: xlqy3_shared::models::Profession,
    pub life: i32,
    pub life_max: i32,
    /// Client the member is connected with (客户端在线/网页端在线).
    pub online_client: xlqy3_shared::models::ClientKind,
    /// `KsSpc::m_Sex`, carried for the source team list frame.
    pub gender: xlqy3_shared::models::Gender,
}

impl PartyMember {
    fn from_player(p: &PlayerState, life_max: i32) -> Self {
        PartyMember {
            name: p.name.clone(),
            level: p.level,
            profession: p.profession,
            life: p.life,
            life_max,
            online_client: p.online_client,
            gender: p.gender,
        }
    }
}

/// Immutable source roster view injected into one task-VM advance.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourcePartySnapshot {
    pub id: String,
    pub leader: String,
    pub members: Vec<String>,
}

/// Runtime party backed by `mmorpg-party`.
pub type Party = mmorpg_party::Party<String, PartyMember, PartyPolicy>;

/// Format a `PartyId` in xlqy3's canonical `"party/{id:016x}"` representation.
pub fn format_party_id(id: PartyId) -> String {
    format!("party/{:016x}", id.0)
}

/// Dissolution message — tells clients the party is gone.
pub fn dissolved_msg() -> S2cMsg {
    S2cMsg::TeamUpdate {
        leader: String::new(),
        members: vec![],
        exp_mode: 0,
        item_mode: 0,
        inspection: None,
    }
}

/// xlqy3 projection and loot-rotation helpers on [`Party`].
pub trait XlqyPartyExt {
    fn id_string(&self) -> String;
    fn member_names(&self) -> Vec<String>;
    fn contains(&self, name: &str) -> bool;
    fn is_full(&self) -> bool;
    #[allow(dead_code)]
    fn exp_mode(&self) -> PartyExpMode;
    #[allow(dead_code)]
    fn item_mode(&self) -> PartyItemMode;
    fn update_member(&mut self, player: &PlayerState, life_max: i32) -> bool;
    fn team_update_msg(&self) -> S2cMsg;
    fn take_loot_owner(&mut self, contributor: &str) -> String;
}

impl XlqyPartyExt for Party {
    fn id_string(&self) -> String {
        format_party_id(self.id())
    }

    fn member_names(&self) -> Vec<String> {
        self.present_ids()
    }

    fn contains(&self, name: &str) -> bool {
        self.members().iter().any(|m| m.id == name)
    }

    fn is_full(&self) -> bool {
        self.occupied_slots() >= MAX_PARTY_SIZE
    }

    fn exp_mode(&self) -> PartyExpMode {
        self.policy.exp_mode
    }

    fn item_mode(&self) -> PartyItemMode {
        self.policy.item_mode
    }

    fn update_member(&mut self, player: &PlayerState, life_max: i32) -> bool {
        if let Some(entry) = self.member_mut(&player.name) {
            let m = &mut entry.meta;
            let changed = m.life != player.life
                || m.life_max != life_max
                || m.level != player.level
                || m.profession != player.profession
                || m.online_client != player.online_client;
            m.life = player.life;
            m.life_max = life_max;
            m.level = player.level;
            m.profession = player.profession;
            m.online_client = player.online_client;
            changed
        } else {
            false
        }
    }

    fn team_update_msg(&self) -> S2cMsg {
        let members: Vec<TeamMember> = self
            .display_roster()
            .into_iter()
            .map(|slot| {
                let m = slot.meta;
                TeamMember {
                    name: slot.id.clone(),
                    level: m.level,
                    profession: m.profession,
                    life: m.life,
                    life_max: m.life_max,
                    online_client: if slot.is_absent {
                        xlqy3_shared::models::ClientKind::Unspecified
                    } else {
                        m.online_client
                    },
                    gender: m.gender,
                }
            })
            .collect();
        S2cMsg::TeamUpdate {
            leader: self.leader().clone(),
            members,
            exp_mode: self.policy.exp_mode as u8,
            item_mode: self.policy.item_mode as u8,
            inspection: None,
        }
    }

    fn take_loot_owner(&mut self, contributor: &str) -> String {
        match self.policy.item_mode {
            PartyItemMode::Personal => contributor.to_string(),
            PartyItemMode::Free => self.id_string(),
            PartyItemMode::RoundRobin => self
                .next_round_robin()
                .unwrap_or_else(|| contributor.to_string()),
        }
    }
}

// ── PartyList ─────────────────────────────────────────────────────────────────

/// Server-wide party registry backed by [`mmorpg_party::PartyRegistry`].
#[derive(Debug)]
pub struct PartyList {
    inner: PartyRegistry<String, PartyMember, PartyPolicy>,
}

impl Default for PartyList {
    fn default() -> Self {
        Self::new()
    }
}

impl PartyList {
    pub fn new() -> Self {
        Self {
            inner: PartyRegistry::new(PartyConfig {
                max_size: MAX_PARTY_SIZE,
                grace_period: TEAM_GRACE,
            }),
        }
    }

    /// Find the party a player is in (by member lookup).
    pub fn find_by_member(&self, name: &str) -> Option<&Party> {
        self.inner.find_by_member(&name.to_string())
    }

    pub fn find_by_member_mut(&mut self, name: &str) -> Option<&mut Party> {
        self.inner.find_by_member_mut(&name.to_string())
    }

    pub fn find_by_leader(&self, leader: &str) -> Option<&Party> {
        self.find_by_member(leader)
            .filter(|party| party.leader() == leader)
    }

    pub fn find_by_member_mut_for_loot(&mut self, name: &str) -> Option<&mut Party> {
        self.find_by_member_mut(name)
    }

    pub(crate) fn source_snapshots(&self) -> Vec<SourcePartySnapshot> {
        let mut snapshots = self
            .inner
            .iter()
            .map(|party| SourcePartySnapshot {
                id: party.id_string(),
                leader: party.leader().clone(),
                members: party.member_names(),
            })
            .collect::<Vec<_>>();
        snapshots.sort_by(|left, right| left.id.cmp(&right.id));
        snapshots
    }

    /// Rekey one source roster node without changing party identity or join
    /// order.
    pub(crate) fn rename_member(
        &mut self,
        old_name: &str,
        new_name: &str,
    ) -> Option<(S2cMsg, Vec<String>)> {
        let party_id = self
            .inner
            .rekey_member(&old_name.to_string(), new_name.to_string())?;
        let party = self.inner.get_mut(party_id)?;
        if let Some(entry) = party.member_mut(&new_name.to_string()) {
            entry.meta.name = new_name.to_string();
        }
        Some((party.team_update_msg(), party.member_names()))
    }

    // ── Mutations that return broadcast payloads ──────────────────────────────

    /// Create a new party with `leader` as founder. Returns None if already in a party.
    pub fn create_with_life_max(&mut self, leader: &PlayerState, life_max: i32) -> Option<S2cMsg> {
        let party_id = self
            .inner
            .create(leader.name.clone(), PartyMember::from_player(leader, life_max))
            .ok()?;
        Some(self.inner.get(party_id)?.team_update_msg())
    }

    #[cfg(test)]
    pub fn create(&mut self, leader: &PlayerState) -> Option<S2cMsg> {
        self.create_with_life_max(leader, leader.life_max)
    }

    /// Accept an invite: `invitee` joins the party led by `leader_name`.
    pub fn accept_invite_with_life_max(
        &mut self,
        leader_name: &str,
        invitee: &PlayerState,
        life_max: i32,
    ) -> Option<(S2cMsg, Vec<String>)> {
        let party_id = self.find_by_leader(leader_name)?.id();
        self.inner
            .add_member(
                party_id,
                invitee.name.clone(),
                PartyMember::from_player(invitee, life_max),
            )
            .ok()?;
        let party = self.inner.get(party_id)?;
        Some((party.team_update_msg(), party.member_names()))
    }

    #[cfg(test)]
    pub fn accept_invite(
        &mut self,
        leader_name: &str,
        invitee: &PlayerState,
    ) -> Option<(S2cMsg, Vec<String>)> {
        if self.find_by_member(leader_name).is_none() {
            let leader = PlayerState {
                name: leader_name.to_string(),
                ..PlayerState::default()
            };
            self.create_with_life_max(&leader, leader.life_max)?;
        }
        self.accept_invite_with_life_max(leader_name, invitee, invitee.life_max)
    }

    /// Remove a player from their party (leave or kick).
    /// Returns (S2cMsg, members_to_notify, party_dissolved).
    pub fn leave(&mut self, name: &str) -> Option<(S2cMsg, Vec<String>, bool)> {
        let old_members = self.find_by_member(name)?.member_names();
        let outcome = self.inner.remove_member(&name.to_string())?;
        if outcome.new_leader.is_none() {
            Some((dissolved_msg(), old_members, true))
        } else {
            let party = self.inner.get(outcome.party_id)?;
            Some((party.team_update_msg(), outcome.remaining_present, false))
        }
    }

    /// The connection of `name` dropped: keep their slot for `grace`.
    pub fn suspend(
        &mut self,
        name: &str,
        now: Instant,
        grace: Duration,
    ) -> Option<(S2cMsg, Vec<String>)> {
        let outcome = self
            .inner
            .mark_absent_with_grace(&name.to_string(), now, grace)?;
        let party = self.inner.get(outcome.party_id)?;
        Some((party.team_update_msg(), outcome.remaining_present))
    }

    /// `player` reconnected inside their grace period: restore the slot and,
    /// when they led the team (or nobody else is present), the leadership.
    pub fn resume(&mut self, player: &PlayerState, life_max: i32) -> Option<(S2cMsg, Vec<String>)> {
        let outcome = self
            .inner
            .restore_absent(&player.name, PartyMember::from_player(player, life_max))?;
        let party = self.inner.get(outcome.party_id)?;
        Some((party.team_update_msg(), outcome.present_members))
    }

    /// Whether `name` holds a slot in their grace period.
    #[allow(dead_code)]
    pub fn is_absent(&self, name: &str) -> bool {
        self.inner.is_absent(&name.to_string())
    }

    /// End every grace period that ran out by `now`.
    pub fn expire_absent(&mut self, now: Instant) -> Vec<ExpiredAbsence> {
        self.inner
            .expire_absent(now)
            .into_iter()
            .map(|entry| {
                let team = if entry.dissolved || entry.remaining_present.is_empty() {
                    None
                } else {
                    self.inner
                        .get(entry.party_id)
                        .map(|party| (party.team_update_msg(), entry.remaining_present))
                };
                ExpiredAbsence {
                    name: entry.id,
                    was_leader: entry.was_leader,
                    team,
                }
            })
            .collect()
    }

    /// Kick a present or absent member — only the leader may do this.
    pub fn kick(&mut self, leader_name: &str, target: &str) -> Option<(S2cMsg, Vec<String>, bool)> {
        let outcome = self
            .inner
            .kick_member(&leader_name.to_string(), &target.to_string())
            .ok()?;
        if outcome.new_leader.is_none() {
            Some((dissolved_msg(), Vec::new(), true))
        } else {
            let party = self.inner.get(outcome.party_id)?;
            Some((party.team_update_msg(), outcome.remaining_present, false))
        }
    }

    /// Transfer source team leadership while preserving party identity and
    /// roster order.
    pub fn transfer_leader(&mut self, actor: &str, target: &str) -> Option<(S2cMsg, Vec<String>)> {
        if actor == target {
            return None;
        }
        let party_id = self
            .inner
            .transfer_leader(&actor.to_string(), &target.to_string())
            .ok()?;
        let party = self.inner.get(party_id)?;
        Some((party.team_update_msg(), party.member_names()))
    }

    /// Change the selected source experience distribution mode.
    pub fn set_exp_mode(
        &mut self,
        actor: &str,
        mode: PartyExpMode,
    ) -> Option<(S2cMsg, Vec<String>)> {
        let party = self.find_by_member_mut(actor)?;
        if party.leader() != actor {
            return None;
        }
        party.policy.exp_mode = mode;
        Some((party.team_update_msg(), party.member_names()))
    }

    /// Change the selected source item distribution mode.
    pub fn set_item_mode(
        &mut self,
        actor: &str,
        mode: PartyItemMode,
    ) -> Option<(S2cMsg, Vec<String>)> {
        let party = self.find_by_member_mut(actor)?;
        if party.leader() != actor {
            return None;
        }
        party.policy.item_mode = mode;
        Some((party.team_update_msg(), party.member_names()))
    }

    /// Update a member's live stats in their party.
    pub fn sync_member(&mut self, player: &PlayerState, life_max: i32) -> Option<S2cMsg> {
        if let Some(party) = self.find_by_member_mut(&player.name) {
            party
                .update_member(player, life_max)
                .then(|| party.team_update_msg())
        } else {
            None
        }
    }
}

// ── EXP split helper ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyExpShares {
    pub contributor: i64,
    pub each_teammate: i64,
}

/// Return the source `Exp` local after the party bonus but before delivery.
pub fn source_exp_pool(base_exp: i64, member_count: usize, mode: PartyExpMode) -> i64 {
    if member_count <= 1 {
        return base_exp;
    }
    let teammates = i64::try_from(member_count - 1).unwrap_or(i64::MAX);
    match mode {
        PartyExpMode::Exclusive => base_exp + base_exp * teammates * 5 / 100,
        PartyExpMode::Shared => base_exp + base_exp * teammates * 10 / 100,
    }
}

/// Preserve `NpcBeKilled`'s two distinct integer formulas.
pub fn source_exp_shares(base_exp: i64, member_count: usize, mode: PartyExpMode) -> PartyExpShares {
    if member_count <= 1 {
        return PartyExpShares {
            contributor: base_exp,
            each_teammate: 0,
        };
    }
    let pool = source_exp_pool(base_exp, member_count, mode);
    match mode {
        PartyExpMode::Exclusive => PartyExpShares {
            contributor: pool,
            each_teammate: pool * 5 / 100,
        },
        PartyExpMode::Shared => {
            let share = pool / i64::try_from(member_count).unwrap_or(i64::MAX);
            PartyExpShares {
                contributor: share,
                each_teammate: share,
            }
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
#[path = "party/grace_tests.rs"]
mod grace_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn make_player(name: &str) -> PlayerState {
        PlayerState {
            name: name.to_string(),
            level: 10,
            life: 100,
            life_max: 100,
            ..PlayerState::default()
        }
    }

    #[test]
    fn team_update_carries_each_members_client_kind() {
        let mut pl = PartyList::new();
        let mut alice = make_player("Alice");
        alice.online_client = xlqy3_shared::models::ClientKind::Desktop;
        let mut bob = make_player("Bob");
        bob.online_client = xlqy3_shared::models::ClientKind::Web;
        pl.create(&alice).unwrap();

        let (msg, _) = pl.accept_invite("Alice", &bob).unwrap();

        let S2cMsg::TeamUpdate { members, .. } = msg else {
            panic!("wrong message type");
        };
        let kinds: Vec<_> = members
            .iter()
            .map(|member| (member.name.as_str(), member.online_client))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("Alice", xlqy3_shared::models::ClientKind::Desktop),
                ("Bob", xlqy3_shared::models::ClientKind::Web),
            ]
        );
    }

    #[test]
    fn member_refresh_reports_a_client_kind_change() {
        let mut pl = PartyList::new();
        let mut alice = make_player("Alice");
        alice.online_client = xlqy3_shared::models::ClientKind::Desktop;
        pl.create(&alice).unwrap();
        alice.online_client = xlqy3_shared::models::ClientKind::Web;
        let party = pl.find_by_member_mut("Alice").expect("party");

        let changed = party.update_member(&alice, 100);

        assert!(changed);
        assert_eq!(
            party.members()[0].meta.online_client,
            xlqy3_shared::models::ClientKind::Web
        );
    }

    #[test]
    fn create_and_join() {
        let mut pl = PartyList::new();
        let alice = make_player("Alice");
        let bob = make_player("Bob");

        pl.create(&alice).unwrap();
        let (msg, members) = pl.accept_invite("Alice", &bob).unwrap();
        assert_eq!(members.len(), 2);
        assert!(members.contains(&"Alice".to_string()));
        assert!(members.contains(&"Bob".to_string()));
        match msg {
            S2cMsg::TeamUpdate { leader, .. } => assert_eq!(leader, "Alice"),
            _ => panic!("wrong message type"),
        }
    }

    #[test]
    fn leave_dissolves_when_last_member() {
        let mut pl = PartyList::new();
        let alice = make_player("Alice");
        pl.create(&alice).unwrap();
        let (msg, _, dissolved) = pl.leave("Alice").unwrap();
        assert!(dissolved);
        match msg {
            S2cMsg::TeamUpdate {
                leader, members, ..
            } => {
                assert!(leader.is_empty());
                assert!(members.is_empty());
            }
            _ => panic!("wrong message type"),
        }
    }

    #[test]
    fn leader_leave_promotes_next() {
        let mut pl = PartyList::new();
        let alice = make_player("Alice");
        let bob = make_player("Bob");
        pl.create(&alice).unwrap();
        pl.accept_invite("Alice", &bob).unwrap();

        let (msg, _members, dissolved) = pl.leave("Alice").unwrap();
        assert!(!dissolved);
        match msg {
            S2cMsg::TeamUpdate { leader, .. } => assert_eq!(leader, "Bob"),
            _ => panic!("wrong message type"),
        }
    }

    #[test]
    fn source_leader_transfer_rekeys_without_changing_party_identity_or_modes() {
        let mut parties = PartyList::new();
        let leader = make_player("Leader");
        let member = make_player("Member");
        parties.create(&leader).unwrap();
        parties.accept_invite("Leader", &member).unwrap();
        parties
            .set_exp_mode("Leader", PartyExpMode::Shared)
            .unwrap();
        parties
            .set_item_mode("Leader", PartyItemMode::RoundRobin)
            .unwrap();

        let before = parties.find_by_member("Leader").unwrap();
        let party_id = before.id_string();
        let roster = before.member_names();
        let (update, recipients) = parties.transfer_leader("Leader", "Member").unwrap();

        assert_eq!(recipients, roster);
        let after = parties.find_by_member("Leader").unwrap();
        assert_eq!(after.id_string(), party_id);
        assert_eq!(after.leader(), "Member");
        assert_eq!(after.member_names(), roster);
        assert_eq!(after.exp_mode(), PartyExpMode::Shared);
        assert_eq!(after.item_mode(), PartyItemMode::RoundRobin);
        assert!(parties.transfer_leader("Leader", "Member").is_none());
        assert!(matches!(
            update,
            S2cMsg::TeamUpdate {
                ref leader,
                exp_mode: 1,
                item_mode: 2,
                ..
            } if leader == "Member"
        ));
    }

    #[test]
    fn only_the_source_party_leader_can_change_distribution_modes() {
        let mut parties = PartyList::new();
        let leader = make_player("Leader");
        let member = make_player("Member");
        parties.create(&leader).unwrap();
        parties.accept_invite("Leader", &member).unwrap();

        assert!(parties
            .set_exp_mode("Member", PartyExpMode::Shared)
            .is_none());
        assert!(parties
            .set_item_mode("Member", PartyItemMode::Free)
            .is_none());
        assert_eq!(
            parties.find_by_member("Member").unwrap().exp_mode(),
            PartyExpMode::Exclusive,
        );
        assert_eq!(
            parties.find_by_member("Member").unwrap().item_mode(),
            PartyItemMode::Personal,
        );

        let (exp_update, _) = parties
            .set_exp_mode("Leader", PartyExpMode::Shared)
            .unwrap();
        let (item_update, _) = parties
            .set_item_mode("Leader", PartyItemMode::Free)
            .unwrap();
        assert!(matches!(exp_update, S2cMsg::TeamUpdate { exp_mode: 1, .. }));
        assert!(matches!(
            item_update,
            S2cMsg::TeamUpdate { item_mode: 1, .. }
        ));
    }

    #[test]
    fn shared_mode_solo_contributor_keeps_all_experience() {
        assert_eq!(
            source_exp_shares(1000, 1, PartyExpMode::Shared).contributor,
            1000
        );
    }

    #[test]
    fn shared_mode_two_members_contributor_bonus() {
        assert_eq!(
            source_exp_shares(1000, 2, PartyExpMode::Shared).contributor,
            550
        );
    }

    #[test]
    fn source_exclusive_and_shared_modes_keep_distinct_integer_order() {
        assert_eq!(
            source_exp_shares(1_001, 3, PartyExpMode::Exclusive),
            PartyExpShares {
                contributor: 1_101,
                each_teammate: 55,
            }
        );
        assert_eq!(
            source_exp_shares(1_001, 3, PartyExpMode::Shared),
            PartyExpShares {
                contributor: 400,
                each_teammate: 400,
            }
        );
        assert_eq!(source_exp_pool(1_001, 3, PartyExpMode::Exclusive), 1_101);
        assert_eq!(source_exp_pool(1_001, 3, PartyExpMode::Shared), 1_201);
    }

    #[test]
    fn source_loot_modes_preserve_party_identity_and_roster_rotation() {
        let mut parties = PartyList::new();
        let leader = make_player("Leader");
        let member = make_player("Member");
        parties.create(&leader).unwrap();
        parties.accept_invite("Leader", &member).unwrap();

        let party_id = parties.find_by_member("Leader").unwrap().id_string();
        let party = parties.find_by_member_mut("Leader").unwrap();

        assert_eq!(party.take_loot_owner("Member"), "Member");
        party.policy.item_mode = PartyItemMode::Free;
        assert_eq!(party.take_loot_owner("Member"), party_id);
        party.policy.item_mode = PartyItemMode::RoundRobin;
        assert_eq!(party.take_loot_owner("Member"), "Leader");
        assert_eq!(party.take_loot_owner("Member"), "Member");
        assert_eq!(party.take_loot_owner("Member"), "Leader");
    }

    #[test]
    fn max_party_size_enforced() {
        let mut pl = PartyList::new();
        let leader = make_player("Leader");
        pl.create(&leader).unwrap();
        for i in 0..5 {
            let p = make_player(&format!("Member{i}"));
            pl.accept_invite("Leader", &p).unwrap();
        }
        let overflow = make_player("Overflow");
        let result = pl.accept_invite("Leader", &overflow);
        assert!(result.is_none(), "should not be able to join a full party");
    }
}
