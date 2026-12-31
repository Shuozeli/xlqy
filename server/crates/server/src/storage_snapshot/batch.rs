//! What waits to be written: the newest save of everything. A batch is one
//! transaction. What a turn changed enters one batch, so a trade is never
//! half saved, and no money is gone for a guild that does not exist.

use std::collections::HashMap;

use super::saver::Report;
use super::{CharacterRows, SnapshotCommand, V3Rows};

/// A name a character no longer has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Renamed {
    pub account: String,
    pub old_name: String,
    pub new_name: String,
}

#[derive(Debug, Default)]
pub(crate) struct SnapshotBatch {
    pub(crate) renamed: Vec<Renamed>,
    /// The latest save of each character, by account and name.
    pub(crate) characters: HashMap<(String, String), CharacterRows>,
    pub(crate) v3: V3Rows,
    pub(crate) restores: Vec<String>,
    pub(crate) guild_registry: Option<(i64, crate::guild::GuildRegistry)>,
    pub(crate) reward_ledger: Vec<crate::rewards::ledger::RewardLedgerEntry>,
    /// Gift codes that were used.
    pub(crate) gift_codes: Vec<crate::gift_codes::Redeemed>,
    /// Gifts that accounts got.
    pub(crate) given: Vec<crate::gift_codes::Given>,
    /// What the admin tool changed, in order.
    pub(crate) admin: Vec<crate::db::admin_log::AdminSave>,
    /// The teams, if they are to be saved.
    pub(crate) teams: Option<crate::party::kept::KeptTeams>,
    /// The payers of dungeon runs who lost the connection, if they are to be
    /// saved.
    pub(crate) run_seats: Option<Vec<crate::dungeon::run_seats::RunSeat>>,
    /// The server stops after this one.
    pub(crate) is_last: bool,
}

impl SnapshotCommand {
    /// The characters it saves anything of.
    fn names(&self) -> Vec<&str> {
        fn of_rows(rows: &[CharacterRows]) -> Vec<&str> {
            rows.iter().map(|rows| rows.player.name.as_str()).collect()
        }
        match self {
            Self::Turn(commands) => commands.iter().flat_map(Self::names).collect(),
            Self::Characters(rows) => of_rows(rows),
            Self::Renamed { old_name, rows, .. } => {
                let mut names = of_rows(rows);
                names.push(old_name);
                names
            }
            Self::Restores(names) => names.iter().map(String::as_str).collect(),
            Self::V3(rows) => {
                let records = rows.records.keys().map(|(_, name)| name.as_str());
                let tower = rows.tower.iter().map(|(_, row)| row.player_name.as_str());
                records.chain(tower).collect()
            }
            Self::RewardLedger(rows) => rows.iter().map(|row| row.character.as_str()).collect(),
            Self::GiftCode(redeemed) => vec![redeemed.character.as_str()],
            Self::Given(given) => vec![given.by.character.as_str()],
            Self::Admin(save) => vec![save.character.as_str()],
            Self::Report(_)
            | Self::GuildRegistry { .. }
            | Self::Teams(_)
            | Self::RunSeats(_)
            | Self::End => Vec::new(),
        }
    }

    /// Whether it saves anything of the character `name`.
    pub(super) fn touches(&self, name: &str) -> bool {
        self.names().contains(&name)
    }

    /// What is wrong with it, as far as that can be seen without encoding
    /// it. The game asks before it queues it.
    pub(super) fn problem(&self) -> Option<String> {
        let accounts: Vec<(&str, &str)> = match self {
            Self::Turn(commands) => return commands.iter().find_map(Self::problem),
            Self::Characters(rows) | Self::Renamed { rows, .. } => rows
                .iter()
                .map(|rows| (rows.account.as_str(), rows.player.name.as_str()))
                .collect(),
            Self::V3(rows) => {
                let keys = rows.records.keys();
                keys.map(|(account, name)| (account.as_str(), name.as_str()))
                    .collect()
            }
            _ => Vec::new(),
        };
        let nobody = |text: &&str| text.trim().is_empty();
        if let Some((_, name)) = accounts.iter().find(|(account, _)| nobody(account)) {
            return Some(format!("a save of the character '{name}' has no account"));
        }
        if let Some((account, _)) = accounts.iter().find(|(_, name)| nobody(name)) {
            return Some(format!("a save of the account '{account}' has no name"));
        }
        self.names()
            .iter()
            .any(nobody)
            .then(|| "a save has no character name".to_owned())
    }
}

impl SnapshotBatch {
    pub(super) fn is_empty(&self) -> bool {
        self.renamed.is_empty()
            && self.characters.is_empty()
            && self.v3.is_empty()
            && self.restores.is_empty()
            && self.guild_registry.is_none()
            && self.reward_ledger.is_empty()
            && self.gift_codes.is_empty()
            && self.given.is_empty()
            && self.admin.is_empty()
            && self.teams.is_none()
            && self.run_seats.is_none()
    }

    fn keep_character(&mut self, rows: CharacterRows) {
        let key = rows.key();
        let rows = match self.characters.remove(&key) {
            Some(waiting) => waiting.newer(rows),
            None => rows,
        };
        if rows.v3_record.is_some() {
            self.v3.records.remove(&key);
        }
        self.characters.insert(key, rows);
    }

    pub(super) fn absorb(&mut self, command: SnapshotCommand, reports: &mut Vec<Report>) {
        match command {
            SnapshotCommand::Turn(commands) => {
                for command in commands {
                    self.absorb(command, reports);
                }
            }
            SnapshotCommand::V3(rows) => {
                for (key, record) in rows.records {
                    match self.characters.get_mut(&key) {
                        Some(waiting) => waiting.v3_record = Some(record),
                        None => {
                            self.v3.records.insert(key, record);
                        }
                    }
                }
                self.v3.tower.extend(rows.tower);
                self.v3.bags.extend(rows.bags);
                self.v3.bosses = rows.bosses.or(self.v3.bosses.take());
            }
            SnapshotCommand::Characters(rows) => {
                for rows in rows {
                    self.keep_character(rows);
                }
            }
            SnapshotCommand::Renamed {
                account,
                old_name,
                rows,
            } => {
                let Some(renamed) = rows.first() else {
                    return;
                };
                let new_name = renamed.player.name.clone();
                let old_key = (account.clone(), old_name.clone());
                let waiting = self.characters.remove(&old_key);
                self.v3.records.remove(&old_key);
                crate::v3_store::rename_entries(&mut self.v3.tower, &old_name, &new_name);
                for save in &mut self.admin {
                    if save.account == account && save.character == old_name {
                        save.character.clone_from(&new_name);
                    }
                }
                for (name, ..) in &mut self.v3.bags {
                    if *name == old_name {
                        name.clone_from(&new_name);
                    }
                }
                self.renamed.push(Renamed {
                    account,
                    old_name,
                    new_name,
                });
                let mut rows = rows.into_iter();
                if let Some(mut renamed) = rows.next() {
                    renamed.add_steps(waiting.map(|rows| rows.steps).unwrap_or_default());
                    self.keep_character(renamed);
                }
                for rows in rows {
                    self.keep_character(rows);
                }
            }
            SnapshotCommand::Restores(names) => self.restores.extend(names),
            SnapshotCommand::Report(report) => reports.push(report),
            SnapshotCommand::End => self.is_last = true,
            SnapshotCommand::GuildRegistry {
                revision_hint,
                registry,
            } => {
                let waiting = self.guild_registry.as_ref();
                if waiting.is_none_or(|(waiting, _)| revision_hint >= *waiting) {
                    self.guild_registry = Some((revision_hint, registry));
                }
            }
            SnapshotCommand::RewardLedger(entries) => self.reward_ledger.extend(entries),
            SnapshotCommand::GiftCode(redeemed) => self.gift_codes.push(redeemed),
            SnapshotCommand::Given(given) => self.given.push(given),
            SnapshotCommand::Admin(save) => self.admin.push(*save),
            SnapshotCommand::Teams(teams) => self.teams = Some(teams),
            SnapshotCommand::RunSeats(seats) => self.run_seats = Some(seats),
        }
    }
}
