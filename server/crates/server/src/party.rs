//! party.rs — Server-authoritative party / group system for xlqy3.
//!
//! Modelled after the xlqy2 blade_engine KmGroup design but server-side:
//! - `Party` owns the source-of-truth roster (leader + max 5 members).
//! - `PartyList` is the server-wide registry keyed by leader name.
//! - All mutations return `TeamUpdatePayload` that the caller must deliver
//!   privately to the roster's sessions; it must never enter a map broadcast.
//!
//! Reference: originalxlqy2/GameServerMySQL/Src/GameMain.cpp::NpcBeKilled

use std::collections::HashMap;
use std::time::{Duration, Instant};
use xlqy3_shared::models::{PlayerState, S2cMsg, TeamMember};

/// How long a member whose connection dropped keeps their team slot
/// (2026-11-23). A reconnect inside it restores the membership silently.
pub const TEAM_GRACE: Duration = Duration::from_secs(60);

/// A member whose connection dropped, holding their slot until `deadline`.
/// They are not in `members`, so experience sharing, loot rotation, task
/// rosters and notices skip them; the team list shows them as offline.
#[derive(Debug, Clone)]
pub struct AbsentMember {
    pub member: PartyMember,
    /// Position in `members` when they dropped.
    pub index: usize,
    /// They led the team; leadership returns to them with them.
    pub was_leader: bool,
    pub deadline: Instant,
}

/// One grace period that ran out (see [`PartyList::expire_absent`]).
#[derive(Debug, Clone)]
pub struct ExpiredAbsence {
    pub name: String,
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
            level: p.progress.level,
            profession: p.profile.profession,
            life: p.pools.life,
            life_max,
            online_client: p.conn.online_client,
            gender: p.profile.gender,
        }
    }
}

/// Immutable source roster view injected into one task-VM advance.
///
/// The Windows host reads `KsSpc::m_Team` and traverses `m_Member` while the
/// command owns the game loop. Web sessions instead own their characters
/// independently, so task code receives this point-in-time copy and stages
/// target-owner intents without borrowing the mutable party registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourcePartySnapshot {
    pub id: String,
    pub leader: String,
    pub members: Vec<String>,
}

// ── Party ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Party {
    /// Runtime identity corresponding to the source's random `KsTeam::m_Name`.
    /// It remains stable when leadership changes and is used for free-loot
    /// protection.
    pub id: String,
    /// Leader's character name.
    pub leader: String,
    /// All members (including the leader), in join order.
    pub members: Vec<PartyMember>,
    pub exp_mode: PartyExpMode,
    pub item_mode: PartyItemMode,
    pub round_robin_owner: String,
    /// Members in their reconnect grace period ([`TEAM_GRACE`]).
    pub absent: Vec<AbsentMember>,
}

impl Party {
    pub fn new_with_life_max(id: String, leader: &PlayerState, life_max: i32) -> Self {
        Party {
            id,
            leader: leader.name.clone(),
            members: vec![PartyMember::from_player(leader, life_max)],
            exp_mode: PartyExpMode::Exclusive,
            item_mode: PartyItemMode::Personal,
            round_robin_owner: leader.name.clone(),
            absent: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn new(id: String, leader: &PlayerState) -> Self {
        Self::new_with_life_max(id, leader, leader.derived.life_max)
    }

    /// A slot held for a reconnecting member still counts.
    pub fn is_full(&self) -> bool {
        self.members.len() + self.absent.len() >= MAX_PARTY_SIZE
    }

    pub fn contains(&self, name: &str) -> bool {
        self.members.iter().any(|m| m.name == name)
    }

    pub fn member_names(&self) -> Vec<String> {
        self.members.iter().map(|m| m.name.clone()).collect()
    }

    /// Add a new member. Returns false if party is full or already contains them.
    pub fn add_with_life_max(&mut self, player: &PlayerState, life_max: i32) -> bool {
        if self.is_full() || self.contains(&player.name) {
            return false;
        }
        self.members
            .push(PartyMember::from_player(player, life_max));
        true
    }

    #[cfg(test)]
    pub fn add(&mut self, player: &PlayerState) -> bool {
        self.add_with_life_max(player, player.derived.life_max)
    }

    /// Remove a member by name. Promotes the next member to leader if the
    /// leader left. Returns the new leader name (or None if party dissolved).
    pub fn remove(&mut self, name: &str) -> Option<String> {
        self.members.retain(|m| m.name != name);
        if self.members.is_empty() {
            return None;
        }
        // Auto-promote if leader left
        if !self.contains(&self.leader.clone()) {
            self.leader = self.members[0].name.clone();
        }
        Some(self.leader.clone())
    }

    /// Update a member's live stats (called on each tick / HP change).
    pub fn update_member(&mut self, player: &PlayerState, life_max: i32) -> bool {
        if let Some(m) = self.members.iter_mut().find(|m| m.name == player.name) {
            let changed = m.life != player.pools.life
                || m.life_max != life_max
                || m.level != player.progress.level
                || m.profession != player.profile.profession
                || m.online_client != player.conn.online_client;
            m.life = player.pools.life;
            m.life_max = life_max;
            m.level = player.progress.level;
            m.profession = player.profile.profession;
            m.online_client = player.conn.online_client;
            changed
        } else {
            false
        }
    }

    /// Build the `S2cTeamUpdate` message for this party. Absent members
    /// keep their place with `online_client: Unspecified` (offline; a
    /// connected member is always presented as Desktop or Web).
    pub fn team_update_msg(&self) -> S2cMsg {
        let view = |m: &PartyMember, online_client| TeamMember {
            name: m.name.clone(),
            level: m.level,
            profession: m.profession,
            life: m.life,
            life_max: m.life_max,
            online_client,
            gender: m.gender,
        };
        let mut members: Vec<TeamMember> = self
            .members
            .iter()
            .map(|m| view(m, m.online_client))
            .collect();
        let mut absent: Vec<&AbsentMember> = self.absent.iter().collect();
        absent.sort_by_key(|a| a.index);
        for a in absent {
            let at = a.index.min(members.len());
            members.insert(
                at,
                view(&a.member, xlqy3_shared::models::ClientKind::Unspecified),
            );
        }
        S2cMsg::TeamUpdate {
            leader: self.leader.clone(),
            members,
            exp_mode: self.exp_mode as u8,
            item_mode: self.item_mode as u8,
            inspection: None,
        }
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

    /// Resolve and, for round-robin mode, advance the protected loot owner.
    /// Roster presence is intentionally used instead of online/map presence,
    /// matching `NpcDropItem`'s `m_Member` traversal.
    pub fn take_loot_owner(&mut self, contributor: &str) -> String {
        match self.item_mode {
            PartyItemMode::Personal => contributor.to_string(),
            PartyItemMode::Free => self.id.clone(),
            PartyItemMode::RoundRobin => {
                if !self.contains(&self.round_robin_owner) {
                    self.round_robin_owner = self
                        .members
                        .first()
                        .map(|member| member.name.clone())
                        .unwrap_or_else(|| contributor.to_string());
                }
                let owner = self.round_robin_owner.clone();
                if let Some(index) = self.members.iter().position(|member| member.name == owner) {
                    let next = (index + 1) % self.members.len();
                    self.round_robin_owner = self.members[next].name.clone();
                }
                owner
            }
        }
    }
}

// ── PartyList ─────────────────────────────────────────────────────────────────

/// Server-wide party registry. Keyed by leader name.
#[derive(Debug, Default)]
pub struct PartyList {
    /// leader_name → Party
    parties: HashMap<String, Party>,
    /// member_name → leader_name (index for fast reverse-lookup)
    member_index: HashMap<String, String>,
    /// absent member name -> party id (stable across leader re-keys).
    absent_index: HashMap<String, String>,
    next_runtime_id: u64,
}

impl PartyList {
    pub fn new() -> Self {
        Self::default()
    }

    /// Find the party a player is in (by member lookup).
    pub fn find_by_member(&self, name: &str) -> Option<&Party> {
        self.member_index
            .get(name)
            .and_then(|leader| self.parties.get(leader))
    }

    pub fn find_by_member_mut(&mut self, name: &str) -> Option<&mut Party> {
        let leader = self.member_index.get(name)?.clone();
        self.parties.get_mut(&leader)
    }

    pub fn find_by_leader(&self, leader: &str) -> Option<&Party> {
        self.parties.get(leader)
    }

    pub fn find_by_member_mut_for_loot(&mut self, name: &str) -> Option<&mut Party> {
        self.find_by_member_mut(name)
    }

    pub(crate) fn source_snapshots(&self) -> Vec<SourcePartySnapshot> {
        let mut snapshots = self
            .parties
            .values()
            .map(|party| SourcePartySnapshot {
                id: party.id.clone(),
                leader: party.leader.clone(),
                members: party.member_names(),
            })
            .collect::<Vec<_>>();
        snapshots.sort_by(|left, right| left.id.cmp(&right.id));
        snapshots
    }

    /// Rekey one source roster node without changing party identity or join
    /// order. The web runtime uses names as hash keys where Windows retains
    /// pointers, so a committed character rename must update every index.
    pub(crate) fn rename_member(
        &mut self,
        old_name: &str,
        new_name: &str,
    ) -> Option<(S2cMsg, Vec<String>)> {
        if old_name == new_name || self.member_index.contains_key(new_name) {
            return None;
        }
        let old_leader_key = self.member_index.remove(old_name)?;
        if !self
            .parties
            .get(&old_leader_key)
            .is_some_and(|party| party.contains(old_name))
        {
            self.member_index
                .insert(old_name.to_string(), old_leader_key);
            return None;
        }
        let mut party = self.parties.remove(&old_leader_key)?;
        let member = party
            .members
            .iter_mut()
            .find(|member| member.name == old_name)
            .expect("validated party member");
        member.name = new_name.to_string();
        if party.leader == old_name {
            party.leader = new_name.to_string();
        }
        if party.round_robin_owner == old_name {
            party.round_robin_owner = new_name.to_string();
        }
        let leader_key = party.leader.clone();
        let members = party.member_names();
        let message = party.team_update_msg();
        self.parties.insert(leader_key.clone(), party);
        for member in &members {
            self.member_index.insert(member.clone(), leader_key.clone());
        }
        Some((message, members))
    }

    // ── Mutations that return broadcast payloads ──────────────────────────────

    /// Create a new party with `leader` as founder. Returns None if already in a party.
    pub fn create_with_life_max(&mut self, leader: &PlayerState, life_max: i32) -> Option<S2cMsg> {
        if self.member_index.contains_key(&leader.name) {
            return None;
        }
        self.next_runtime_id = self.next_runtime_id.saturating_add(1);
        let party = Party::new_with_life_max(
            format!("party/{:016x}", self.next_runtime_id),
            leader,
            life_max,
        );
        let msg = party.team_update_msg();
        self.member_index
            .insert(leader.name.clone(), leader.name.clone());
        self.parties.insert(leader.name.clone(), party);
        Some(msg)
    }

    #[cfg(test)]
    pub fn create(&mut self, leader: &PlayerState) -> Option<S2cMsg> {
        self.create_with_life_max(leader, leader.derived.life_max)
    }

    /// Accept an invite: `invitee` joins the party led by `leader_name`.
    /// Returns (S2cTeamUpdate, member_names_to_notify) or None on failure.
    pub fn accept_invite_with_life_max(
        &mut self,
        leader_name: &str,
        invitee: &PlayerState,
        life_max: i32,
    ) -> Option<(S2cMsg, Vec<String>)> {
        // Invitee must not already be in a party.
        if self.member_index.contains_key(&invitee.name) {
            return None;
        }

        // Source AcceptJoinTeam/AgreeJoinTeam only ever add to an existing
        // team led by `leader_name`. A missing team is a refusal; creating
        // one here would leave the inviter outside its own roster and
        // overwrite the inviter's index entry.
        let party = self.parties.get_mut(leader_name)?;
        if party.leader != leader_name || !party.contains(leader_name) {
            return None;
        }
        if !party.add_with_life_max(invitee, life_max) {
            return None;
        } // full

        let members = party.member_names();
        let msg = party.team_update_msg();
        self.member_index
            .insert(invitee.name.clone(), leader_name.to_string());
        Some((msg, members))
    }

    #[cfg(test)]
    pub fn accept_invite(
        &mut self,
        leader_name: &str,
        invitee: &PlayerState,
    ) -> Option<(S2cMsg, Vec<String>)> {
        // Test convenience: fixtures may join a leader who has not created a
        // team yet; give that leader a proper one-member team first.
        if !self.member_index.contains_key(leader_name) {
            let leader = PlayerState {
                name: leader_name.to_string(),
                ..PlayerState::default()
            };
            self.create_with_life_max(&leader, leader.derived.life_max)?;
        }
        self.accept_invite_with_life_max(leader_name, invitee, invitee.derived.life_max)
    }

    /// Remove a player from their party (leave or kick).
    /// Returns (S2cMsg, members_to_notify, party_dissolved).
    pub fn leave(&mut self, name: &str) -> Option<(S2cMsg, Vec<String>, bool)> {
        let leader_key = self.member_index.remove(name)?;
        let party = self.parties.get_mut(&leader_key)?;

        let old_members = party.member_names();
        match party.remove(name) {
            None => {
                // Party dissolved (was last member or remaining empty).
                self.parties.remove(&leader_key);
                Some((Party::dissolved_msg(), old_members, true))
            }
            Some(new_leader) => {
                // Party continues — may have new leader.
                let msg = party.team_update_msg();
                let members = party.member_names();
                // Re-key if leader changed.
                if new_leader != leader_key {
                    let p = self.parties.remove(&leader_key).unwrap();
                    self.parties.insert(new_leader.clone(), p);
                    for m in &members {
                        self.member_index.insert(m.clone(), new_leader.clone());
                    }
                }
                Some((msg, members, false))
            }
        }
    }

    /// Re-key the party stored under `old_key` to its current leader.
    fn rekey(&mut self, old_key: &str) {
        let Some(party) = self.parties.get(old_key) else {
            return;
        };
        let new_key = party.leader.clone();
        if new_key == old_key {
            return;
        }
        let party = self.parties.remove(old_key).expect("party exists");
        for member in party.member_names() {
            self.member_index.insert(member, new_key.clone());
        }
        self.parties.insert(new_key, party);
    }

    fn key_of_party_id(&self, id: &str) -> Option<String> {
        self.parties
            .iter()
            .find(|(_, party)| party.id == id)
            .map(|(key, _)| key.clone())
    }

    /// The connection of `name` dropped: keep their slot for `grace`. The
    /// team stays; a leader hands over to the next present member at once
    /// (restored on return) so invites and kicks keep working. Returns the
    /// team update and the present members to send it to.
    pub fn suspend(
        &mut self,
        name: &str,
        now: Instant,
        grace: Duration,
    ) -> Option<(S2cMsg, Vec<String>)> {
        let key = self.member_index.remove(name)?;
        let party = self.parties.get_mut(&key)?;
        let index = party.members.iter().position(|m| m.name == name)?;
        let member = party.members.remove(index);
        let was_leader = party.leader == name;
        if was_leader {
            if let Some(next) = party.members.first() {
                party.leader = next.name.clone();
            }
        }
        party.absent.push(AbsentMember {
            member,
            index,
            was_leader,
            deadline: now + grace,
        });
        self.absent_index.insert(name.to_string(), party.id.clone());
        let message = party.team_update_msg();
        let members = party.member_names();
        self.rekey(&key);
        Some((message, members))
    }

    /// `player` reconnected inside their grace period: restore the slot and,
    /// when they led the team (or nobody else is present), the leadership.
    pub fn resume(&mut self, player: &PlayerState, life_max: i32) -> Option<(S2cMsg, Vec<String>)> {
        let id = self.absent_index.remove(&player.name)?;
        let key = self.key_of_party_id(&id)?;
        let party = self.parties.get_mut(&key)?;
        let at = party
            .absent
            .iter()
            .position(|a| a.member.name == player.name)?;
        let absent = party.absent.remove(at);
        let restore_lead = absent.was_leader || party.members.is_empty();
        let index = absent.index.min(party.members.len());
        party
            .members
            .insert(index, PartyMember::from_player(player, life_max));
        if restore_lead {
            party.leader = player.name.clone();
        }
        self.member_index.insert(player.name.clone(), key.clone());
        self.rekey(&key);
        let party = self.find_by_member(&player.name)?;
        Some((party.team_update_msg(), party.member_names()))
    }

    /// Whether `name` holds a slot in their grace period.
    pub fn is_absent(&self, name: &str) -> bool {
        self.absent_index.contains_key(name)
    }

    /// End every grace period that ran out by `now`.
    pub fn expire_absent(&mut self, now: Instant) -> Vec<ExpiredAbsence> {
        let mut expired = Vec::new();
        let keys: Vec<String> = self.parties.keys().cloned().collect();
        for key in keys {
            let Some(party) = self.parties.get_mut(&key) else {
                continue;
            };
            let (gone, kept): (Vec<_>, Vec<_>) =
                party.absent.drain(..).partition(|a| a.deadline <= now);
            party.absent = kept;
            if gone.is_empty() {
                continue;
            }
            let team = (!party.members.is_empty())
                .then(|| (party.team_update_msg(), party.member_names()));
            if party.members.is_empty() && party.absent.is_empty() {
                self.parties.remove(&key);
            }
            for absent in gone {
                self.absent_index.remove(&absent.member.name);
                expired.push(ExpiredAbsence {
                    name: absent.member.name,
                    was_leader: absent.was_leader,
                    team: team.clone(),
                });
            }
        }
        expired
    }

    /// The leader removes a member who is in their grace period.
    fn kick_absent(
        &mut self,
        leader_name: &str,
        target: &str,
    ) -> Option<(S2cMsg, Vec<String>, bool)> {
        let party = self.parties.get_mut(leader_name)?;
        let at = party.absent.iter().position(|a| a.member.name == target)?;
        party.absent.remove(at);
        self.absent_index.remove(target);
        Some((party.team_update_msg(), party.member_names(), false))
    }

    /// Kick a member — only the leader may do this.
    /// Returns same shape as `leave`.
    pub fn kick(&mut self, leader_name: &str, target: &str) -> Option<(S2cMsg, Vec<String>, bool)> {
        // Verify caller is the leader.
        let party = self.parties.get(leader_name)?;
        if party.leader != leader_name {
            return None;
        }
        if !party.contains(target) {
            return self.kick_absent(leader_name, target);
        }
        self.leave(target)
    }

    /// Transfer source team leadership while preserving party identity and
    /// roster order. The registry is keyed by leader name, so both indexes are
    /// re-keyed atomically with the promotion.
    pub fn transfer_leader(&mut self, actor: &str, target: &str) -> Option<(S2cMsg, Vec<String>)> {
        let leader_key = self.member_index.get(actor)?.clone();
        let party = self.parties.get(&leader_key)?;
        if party.leader != actor || actor == target || !party.contains(target) {
            return None;
        }
        let mut party = self.parties.remove(&leader_key)?;
        party.leader = target.to_string();
        let members = party.member_names();
        let message = party.team_update_msg();
        self.parties.insert(target.to_string(), party);
        for member in &members {
            self.member_index.insert(member.clone(), target.to_string());
        }
        Some((message, members))
    }

    /// Change the selected source experience distribution mode.
    pub fn set_exp_mode(
        &mut self,
        actor: &str,
        mode: PartyExpMode,
    ) -> Option<(S2cMsg, Vec<String>)> {
        let party = self.find_by_member_mut(actor)?;
        if party.leader != actor {
            return None;
        }
        party.exp_mode = mode;
        Some((party.team_update_msg(), party.member_names()))
    }

    /// Change the selected source item distribution mode.
    pub fn set_item_mode(
        &mut self,
        actor: &str,
        mode: PartyItemMode,
    ) -> Option<(S2cMsg, Vec<String>)> {
        let party = self.find_by_member_mut(actor)?;
        if party.leader != actor {
            return None;
        }
        party.item_mode = mode;
        if !party.contains(&party.round_robin_owner) {
            party.round_robin_owner = party
                .members
                .first()
                .map(|member| member.name.clone())
                .unwrap_or_default();
        }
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
///
/// `NpcBeKilled` reuses this value for the maximum contributor's partner and
/// apprentice bonuses. In shared mode it is therefore the complete boosted
/// pool, not the per-member quotient.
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

/// Preserve `NpcBeKilled`'s two distinct integer formulas. The roster count
/// includes offline and cross-map members; delivery later filters recipients
/// through the killed NPC's current map exactly as the source does.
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
        let mut p = PlayerState::default();
        p.name = name.to_string();
        p.progress.level = 10;
        p.pools.life = 100;
        p.derived.life_max = 100;
        p
    }

    #[test]
    fn team_update_carries_each_members_client_kind() {
        // Arrange
        let mut pl = PartyList::new();
        let mut alice = make_player("Alice");
        alice.conn.online_client = xlqy3_shared::models::ClientKind::Desktop;
        let mut bob = make_player("Bob");
        bob.conn.online_client = xlqy3_shared::models::ClientKind::Web;
        pl.create(&alice).unwrap();

        // Act
        let (msg, _) = pl.accept_invite("Alice", &bob).unwrap();

        // Assert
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
        // Arrange
        let mut pl = PartyList::new();
        let mut alice = make_player("Alice");
        alice.conn.online_client = xlqy3_shared::models::ClientKind::Desktop;
        pl.create(&alice).unwrap();
        alice.conn.online_client = xlqy3_shared::models::ClientKind::Web;
        let party = pl.parties.values_mut().next().expect("party");

        // Act
        let changed = party.update_member(&alice, 100);

        // Assert
        assert!(changed);
        assert_eq!(
            party.members[0].online_client,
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
        // Bob should now be leader.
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
        let party_id = before.id.clone();
        let roster = before.member_names();
        let (update, recipients) = parties.transfer_leader("Leader", "Member").unwrap();

        assert_eq!(recipients, roster);
        let after = parties.find_by_member("Leader").unwrap();
        assert_eq!(after.id, party_id);
        assert_eq!(after.leader, "Member");
        assert_eq!(after.member_names(), roster);
        assert_eq!(after.exp_mode, PartyExpMode::Shared);
        assert_eq!(after.item_mode, PartyItemMode::RoundRobin);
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
            parties.find_by_member("Member").unwrap().exp_mode,
            PartyExpMode::Exclusive,
        );
        assert_eq!(
            parties.find_by_member("Member").unwrap().item_mode,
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
        let leader = make_player("Leader");
        let member = make_player("Member");
        let mut party = Party::new("party/source-id".into(), &leader);
        assert!(party.add(&member));

        assert_eq!(party.take_loot_owner("Member"), "Member");
        party.item_mode = PartyItemMode::Free;
        assert_eq!(party.take_loot_owner("Member"), "party/source-id");
        party.item_mode = PartyItemMode::RoundRobin;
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
        // Party is full (1 leader + 5 members = 6).
        let overflow = make_player("Overflow");
        let result = pl.accept_invite("Leader", &overflow);
        assert!(result.is_none(), "should not be able to join a full party");
    }
}
