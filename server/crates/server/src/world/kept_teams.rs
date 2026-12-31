//! When the world saves its teams ([`crate::party::kept`]).

use super::World;
use crate::party::kept::KeptTeams;

impl World {
    /// Once a second.
    pub(super) fn save_changed_teams(&mut self) {
        // At the stop everybody leaves; the teams are saved before that.
        if !self.restarting && self.parties.take_changed() {
            self.save_teams();
        }
    }

    /// The server stops, and everybody is still in their team.
    pub(crate) fn save_teams_for_the_next_server(&mut self) {
        self.save_teams();
    }

    fn save_teams(&self) {
        if let Some(saves) = &self.snapshot_sink {
            saves.save_teams(self.parties.kept(self.simulation_clock.unix_time_ms()));
        }
    }

    /// Start with the teams of the last server. The names of the characters
    /// have to be known.
    pub(crate) fn bring_teams_back(&mut self, teams: KeptTeams) {
        let names = self.character_names.active();
        let now_ms = self.simulation_clock.unix_time_ms();
        let exists = |name: &str| names.contains(name);
        let back = self.parties.bring_back(teams, now_ms, exists);
        if back > 0 {
            tracing::info!(teams = back, "the teams of the last server are kept");
        }
    }
}

#[cfg(test)]
#[path = "kept_teams_tests.rs"]
mod tests;
