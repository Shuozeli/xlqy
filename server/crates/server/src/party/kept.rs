//! Teams over a restart of the server.
//!
//! The world saves its teams when their people, their leader or their rules
//! change, and once more at an orderly stop. The next server starts with the
//! same teams, everybody in them offline.

use std::time::Duration;

use super::{Party, PartyExpMode, PartyItemMode, PartyList, PartyMember, PartyPolicy};

/// All teams at one moment.
#[derive(Debug, Clone, Default)]
pub(crate) struct KeptTeams {
    /// Older servers do not look at teams that were saved long ago.
    pub saved_at_ms: u64,
    pub teams: Vec<KeptTeam>,
}

#[derive(Debug, Clone)]
pub(crate) struct KeptTeam {
    pub leader: String,
    /// Who gets the next thing when loot goes round.
    pub loot_turn: Option<String>,
    pub exp_mode: PartyExpMode,
    pub item_mode: PartyItemMode,
    /// Since when nobody has been online. `None` when somebody was.
    pub empty_since_ms: Option<u64>,
    /// As the team list shows them.
    pub members: Vec<PartyMember>,
}

impl KeptTeam {
    fn of(party: &Party) -> Self {
        let members = party.everybody().iter().map(|slot| slot.meta.clone());
        Self {
            leader: party.leader().clone(),
            loot_turn: Some(party.loot_turn().to_owned()),
            exp_mode: party.policy.exp_mode,
            item_mode: party.policy.item_mode,
            empty_since_ms: party.empty_since_ms,
            members: members.collect(),
        }
    }
}

impl PartyList {
    pub(crate) fn kept(&self, now_ms: u64) -> KeptTeams {
        KeptTeams {
            saved_at_ms: now_ms,
            teams: self.teams.values().map(KeptTeam::of).collect(),
        }
    }

    /// Start with the teams of the last server, but only with people who
    /// `exist` (a character may have been deleted meanwhile). The server is up
    /// since `now_ms`. Returns how many teams there are.
    pub(crate) fn bring_back(
        &mut self,
        kept: KeptTeams,
        now_ms: u64,
        exists: impl Fn(&str) -> bool,
    ) -> usize {
        let wait = Duration::from_secs(crate::v3_config::current().team.leader_away_restart_secs);
        self.leads_stay_until_ms = now_ms + wait.as_millis() as u64;
        for mut team in kept.teams {
            team.members.retain(|member| exists(&member.name));
            self.bring_team_back(team, now_ms);
        }
        self.teams.len()
    }

    fn bring_team_back(&mut self, team: KeptTeam, now_ms: u64) {
        let mut id = None;
        for member in team.members {
            // Somebody who is in two teams, or one too many, stays out.
            match id {
                None => id = self.add_team(member, false),
                Some(id) => {
                    self.add_member(id, member, false);
                }
            }
        }
        let Some(party) = id.and_then(|id| self.teams.get_mut(&id)) else {
            return;
        };
        party.policy = PartyPolicy {
            exp_mode: team.exp_mode,
            item_mode: team.item_mode,
        };
        if party.slot(&team.leader).is_some() {
            party.set_leader(&team.leader);
        }
        let turn = team.loot_turn.filter(|name| party.slot(name).is_some());
        if let Some(name) = turn {
            party.set_loot_turn(&name);
        }
        party.empty_since_ms = Some(team.empty_since_ms.unwrap_or(now_ms));
    }
}

#[cfg(test)]
#[path = "kept_tests.rs"]
mod tests;
