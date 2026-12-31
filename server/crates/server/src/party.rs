//! party.rs — Server-authoritative party / group system for xlqy3.
//!
//! [`roster`] is one team and what happens in it when members go offline;
//! [`PartyList`] are all teams of the server. This module also has the
//! distribution modes, the `S2cMsg::TeamUpdate` projection and the source
//! experience formulas.
//!
//! Reference: originalxlqy2/GameServerMySQL/Src/GameMain.cpp::NpcBeKilled

pub(crate) mod kept;
mod roster;

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use xlqy3_shared::models::{PlayerState, S2cMsg, TeamMember};

pub use roster::Party;
use roster::{PartyId, Passed};

/// The lead of an absent leader went on ([`PartyList::pass_time`]).
#[derive(Debug, Clone)]
pub struct LeadWentOn {
    pub from: String,
    pub update: S2cMsg,
    pub recipients: Vec<String>,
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

impl PartyExpMode {
    pub(crate) fn from_stored(value: u8) -> Self {
        match value {
            1 => Self::Shared,
            _ => Self::Exclusive,
        }
    }
}

impl PartyItemMode {
    pub(crate) fn from_stored(value: u8) -> Self {
        match value {
            1 => Self::Free,
            2 => Self::RoundRobin,
            _ => Self::Personal,
        }
    }
}

/// How a team shares.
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
    /// The names of the members who are online.
    fn member_names(&self) -> Vec<String>;
    /// Whether `name` is in this team and online.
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
        format!("party/{:016x}", self.id().0)
    }

    fn member_names(&self) -> Vec<String> {
        self.present_ids()
    }

    fn contains(&self, name: &str) -> bool {
        self.member(name).is_some()
    }

    fn is_full(&self) -> bool {
        Party::is_full(self)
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
            .everybody()
            .iter()
            .map(|slot| {
                let m = &slot.meta;
                TeamMember {
                    name: slot.id.clone(),
                    level: m.level,
                    profession: m.profession,
                    // Who is away has an empty life bar and no client kind;
                    // clients show that as offline.
                    life: if slot.online { m.life } else { 0 },
                    life_max: m.life_max,
                    online_client: if slot.online {
                        m.online_client
                    } else {
                        xlqy3_shared::models::ClientKind::Unspecified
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

/// All teams of the server, whether their members are online or not.
#[derive(Debug, Default)]
pub struct PartyList {
    teams: BTreeMap<PartyId, Party>,
    /// Everybody who is in a team, online or not. Nobody is in two.
    team_of: HashMap<String, PartyId>,
    last_id: u64,
    /// After a restart no lead goes on before this time.
    leads_stay_until_ms: u64,
    /// People, leaders or rules changed since [`Self::take_changed`].
    changed: bool,
}

impl PartyList {
    pub fn new() -> Self {
        Self::default()
    }

    /// The team `name` is in, online or not.
    pub fn team_of(&self, name: &str) -> Option<&Party> {
        self.teams.get(self.team_of.get(name)?)
    }

    fn team_of_mut(&mut self, name: &str) -> Option<&mut Party> {
        self.teams.get_mut(self.team_of.get(name)?)
    }

    /// The team `name` plays in now. Whoever is offline plays in none.
    pub fn find_by_member(&self, name: &str) -> Option<&Party> {
        self.team_of(name)
            .filter(|party| party.member(name).is_some())
    }

    pub fn find_by_member_mut(&mut self, name: &str) -> Option<&mut Party> {
        self.team_of_mut(name)
            .filter(|party| party.member(name).is_some())
    }

    pub fn find_by_leader(&self, leader: &str) -> Option<&Party> {
        self.find_by_member(leader)
            .filter(|party| party.leader() == leader)
    }

    pub fn find_by_member_mut_for_loot(&mut self, name: &str) -> Option<&mut Party> {
        self.find_by_member_mut(name)
    }

    /// Why nobody can join the full team of `member`.
    pub fn full_text(&self, member: &str) -> String {
        match self.team_of(member).map_or(0, Party::offline_count) {
            0 => xlqy3_shared::tr!("队伍人数已满").into(),
            offline => xlqy3_shared::tr!(
                "队伍人数已满，其中{}人离线，队长可以把离线的队员移出队伍",
                offline
            ),
        }
    }

    /// Why the team of `member` cannot do what only its leader can, and for
    /// how long: the leader is away, and the lead goes on by itself.
    pub fn leader_away_text(&self, member: &str, now_ms: u64) -> Option<String> {
        let party = self.find_by_member(member)?;
        if party.leader_is_online() {
            return None;
        }
        let wait = Duration::from_secs(crate::v3_config::current().team.leader_away_secs);
        // The time runs from the next second on, if it does not yet.
        let from_now = now_ms + wait.as_millis() as u64;
        let at_ms = party.lead_goes_at_ms.unwrap_or(from_now);
        let left_ms = at_ms.max(self.leads_stay_until_ms).saturating_sub(now_ms);
        Some(xlqy3_shared::tr!(
            "队长不在线，约 {} 秒后会自动转给在线的队员，请到时再试",
            left_ms.div_ceil(1_000).max(1)
        ))
    }

    pub(crate) fn source_snapshots(&self) -> Vec<SourcePartySnapshot> {
        self.teams
            .values()
            .map(|party| SourcePartySnapshot {
                id: party.id_string(),
                leader: party.leader().clone(),
                members: party.member_names(),
            })
            .filter(|team| !team.members.is_empty())
            .collect()
    }

    /// Rekey one source roster node without changing party identity or join
    /// order.
    pub(crate) fn rename_member(
        &mut self,
        old_name: &str,
        new_name: &str,
    ) -> Option<(S2cMsg, Vec<String>)> {
        if self.team_of.contains_key(new_name) {
            return None;
        }
        let id = self.team_of.remove(old_name)?;
        self.team_of.insert(new_name.to_owned(), id);
        self.changed = true;
        let party = self.teams.get_mut(&id)?;
        party.rename(old_name, new_name);
        Some((party.team_update_msg(), party.member_names()))
    }

    // ── Mutations that return broadcast payloads ──────────────────────────────

    /// Create a new party with `leader` as founder. Returns None if already in a party.
    pub fn create_with_life_max(&mut self, leader: &PlayerState, life_max: i32) -> Option<S2cMsg> {
        let leader = PartyMember::from_player(leader, life_max);
        let id = self.add_team(leader, true)?;
        Some(self.teams.get(&id)?.team_update_msg())
    }

    fn add_team(&mut self, leader: PartyMember, online: bool) -> Option<PartyId> {
        if self.team_of.contains_key(&leader.name) {
            return None;
        }
        self.last_id += 1;
        let id = PartyId(self.last_id);
        self.team_of.insert(leader.name.clone(), id);
        self.teams.insert(id, Party::new(id, leader, online));
        self.changed = true;
        Some(id)
    }

    fn add_member(&mut self, id: PartyId, member: PartyMember, online: bool) -> Option<&Party> {
        if self.team_of.contains_key(&member.name) {
            return None;
        }
        let party = self.teams.get_mut(&id).filter(|party| !party.is_full())?;
        self.team_of.insert(member.name.clone(), id);
        party.add(member, online);
        self.changed = true;
        Some(party)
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
        let id = self.find_by_leader(leader_name)?.id();
        let member = PartyMember::from_player(invitee, life_max);
        let party = self.add_member(id, member, true)?;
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

    /// Remove a player, online or not, from their party (leave or kick).
    /// Returns the update, the online members to notify (when the team is
    /// gone: who was online before), and whether the team is gone.
    pub fn leave(&mut self, name: &str) -> Option<(S2cMsg, Vec<String>, bool)> {
        let id = self.team_of.remove(name)?;
        self.changed = true;
        let party = self.teams.get_mut(&id)?;
        let old_members = party.member_names();
        party.remove(name);
        if party.everybody().is_empty() {
            self.teams.remove(&id);
            return Some((dissolved_msg(), old_members, true));
        }
        Some((party.team_update_msg(), party.member_names(), false))
    }

    /// `name` goes offline and stays in the team.
    pub fn go_offline(&mut self, name: &str) -> Option<(S2cMsg, Vec<String>)> {
        let party = self.find_by_member_mut(name)?;
        party.member_mut(name)?.online = false;
        Some((party.team_update_msg(), party.member_names()))
    }

    /// `player` is online again. `None` for somebody who is in no team or
    /// was not away.
    pub fn come_back(
        &mut self,
        player: &PlayerState,
        life_max: i32,
    ) -> Option<(S2cMsg, Vec<String>)> {
        let party = self.team_of_mut(&player.name)?;
        let slot = party.slot_mut(&player.name).filter(|slot| !slot.online)?;
        slot.online = true;
        slot.meta = PartyMember::from_player(player, life_max);
        party.empty_since_ms = None;
        let answer = (party.team_update_msg(), party.member_names());
        self.changed = true;
        Some(answer)
    }

    pub fn is_offline_teammate(&self, player: &str, other: &str) -> bool {
        let slot = self.team_of(player).and_then(|party| party.slot(other));
        slot.is_some_and(|slot| !slot.online)
    }

    /// Whether `name` is offline and in a team.
    #[cfg(test)]
    pub fn is_absent(&self, name: &str) -> bool {
        self.is_offline_teammate(name, name)
    }

    /// It is `now_ms`: hand the lead of leaders who stay away on, and give up
    /// teams in which nobody has been online for long (`TeamConfig`).
    pub fn pass_time(&mut self, now_ms: u64) -> Vec<LeadWentOn> {
        let rules = &crate::v3_config::current().team;
        let wait = Duration::from_secs(rules.leader_away_secs);
        let keep_empty = Duration::from_secs(rules.empty_team_days * 24 * 60 * 60);
        let not_before = self.leads_stay_until_ms;
        let mut went_on = Vec::new();
        let mut given_up = Vec::new();
        for (id, party) in &mut self.teams {
            match party.pass_time(now_ms, wait, not_before, keep_empty) {
                Passed::Nothing => continue,
                Passed::Emptied => {}
                Passed::GivenUp => given_up.push(*id),
                Passed::LeadWentOn(from) => went_on.push(LeadWentOn {
                    from,
                    update: party.team_update_msg(),
                    recipients: party.member_names(),
                }),
            }
            self.changed = true;
        }
        for id in given_up {
            self.teams.remove(&id);
            self.team_of.retain(|_, team| *team != id);
        }
        went_on
    }

    /// Whether there is something to save since the last call.
    pub(crate) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Kick a present or absent member — only the leader may do this.
    pub fn kick(&mut self, leader_name: &str, target: &str) -> Option<(S2cMsg, Vec<String>, bool)> {
        let party = self.find_by_leader(leader_name)?;
        if leader_name == target || party.slot(target).is_none() {
            return None;
        }
        self.leave(target)
    }

    /// Transfer source team leadership while preserving party identity and
    /// roster order. Only somebody who is online can take it.
    pub fn transfer_leader(&mut self, actor: &str, target: &str) -> Option<(S2cMsg, Vec<String>)> {
        let party = self.find_by_member_mut(actor)?;
        if actor == target || party.leader() != actor || party.member(target).is_none() {
            return None;
        }
        party.set_leader(target);
        let answer = (party.team_update_msg(), party.member_names());
        self.changed = true;
        Some(answer)
    }

    /// Change the selected source experience distribution mode.
    pub fn set_exp_mode(
        &mut self,
        actor: &str,
        mode: PartyExpMode,
    ) -> Option<(S2cMsg, Vec<String>)> {
        self.set_policy(actor, |policy| policy.exp_mode = mode)
    }

    /// Change the selected source item distribution mode.
    pub fn set_item_mode(
        &mut self,
        actor: &str,
        mode: PartyItemMode,
    ) -> Option<(S2cMsg, Vec<String>)> {
        self.set_policy(actor, |policy| policy.item_mode = mode)
    }

    fn set_policy(
        &mut self,
        actor: &str,
        set: impl FnOnce(&mut PartyPolicy),
    ) -> Option<(S2cMsg, Vec<String>)> {
        let party = self.find_by_member_mut(actor)?;
        if party.leader() != actor {
            return None;
        }
        set(&mut party.policy);
        let answer = (party.team_update_msg(), party.member_names());
        self.changed = true;
        Some(answer)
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
#[path = "party/offline_tests.rs"]
mod offline_tests;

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
