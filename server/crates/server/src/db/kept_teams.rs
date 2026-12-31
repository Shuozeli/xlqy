//! The teams in the save ([`crate::party::kept`]), one row a member.
//!
//! The table is not part of a save version: it is made when it is needed,
//! and an older server opens the save and leaves it alone.

use anyhow::{Context, Result};
use rusqlite::{params, Connection, Transaction};
use xlqy3_shared::models::{ClientKind, Gender, Profession};

use super::local_sqlite::connect;
use crate::party::kept::{KeptTeam, KeptTeams};
use crate::party::{PartyExpMode, PartyItemMode, PartyMember};

const TABLE: &str = "CREATE TABLE IF NOT EXISTS kept_teams (
    team INTEGER NOT NULL,
    slot INTEGER NOT NULL,
    name TEXT NOT NULL,
    leads INTEGER NOT NULL,
    loot_turn INTEGER NOT NULL,
    exp_mode INTEGER NOT NULL,
    item_mode INTEGER NOT NULL,
    level INTEGER NOT NULL,
    profession INTEGER NOT NULL,
    gender INTEGER NOT NULL,
    life INTEGER NOT NULL,
    life_max INTEGER NOT NULL,
    saved_at_ms INTEGER NOT NULL,
    empty_since_ms INTEGER,
    PRIMARY KEY (team, slot)
) WITHOUT ROWID;";

/// Put `kept` in the place of what is there.
pub(super) fn write(tx: &Transaction<'_>, kept: &KeptTeams) -> Result<()> {
    make_table(tx)?;
    tx.execute("DELETE FROM kept_teams", [])?;
    let mut insert = tx.prepare(
        "INSERT INTO kept_teams (team, slot, name, leads, loot_turn, exp_mode, item_mode,
             level, profession, gender, life, life_max, saved_at_ms, empty_since_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?;
    let time = |ms: u64| i64::try_from(ms).unwrap_or(i64::MAX);
    let saved_at = time(kept.saved_at_ms);
    for (number, team) in (0_i64..).zip(&kept.teams) {
        for (slot, member) in (0_i64..).zip(&team.members) {
            insert.execute(params![
                number,
                slot,
                member.name,
                member.name == team.leader,
                Some(&member.name) == team.loot_turn.as_ref(),
                team.exp_mode as u8,
                team.item_mode as u8,
                member.level,
                member.profession as u8,
                member.gender as u8,
                member.life,
                member.life_max,
                saved_at,
                team.empty_since_ms.map(time),
            ])?;
        }
    }
    Ok(())
}

pub(crate) fn load(storage_url: &str) -> Result<KeptTeams> {
    let connection = connect(storage_url)?;
    make_table(&connection)?;
    read(&connection).context("read the teams")
}

fn make_table(connection: &Connection) -> Result<()> {
    connection
        .execute_batch(TABLE)
        .context("add the teams to the save")?;
    // The first servers with this table did not have the last column.
    let has_it: bool = connection.query_row(
        "SELECT count(*) > 0 FROM pragma_table_info('kept_teams') WHERE name = 'empty_since_ms'",
        [],
        |row| row.get(0),
    )?;
    if !has_it {
        connection.execute(
            "ALTER TABLE kept_teams ADD COLUMN empty_since_ms INTEGER",
            [],
        )?;
    }
    Ok(())
}

fn read(connection: &Connection) -> Result<KeptTeams> {
    let mut statement = connection.prepare(
        "SELECT team, name, leads, loot_turn, exp_mode, item_mode, level, profession, gender,
                life, life_max, saved_at_ms, empty_since_ms
         FROM kept_teams ORDER BY team, slot",
    )?;
    let mut rows = statement.query([])?;
    let mut kept = KeptTeams::default();
    let mut current = None;
    let time = |ms: i64| u64::try_from(ms).unwrap_or(0);
    while let Some(row) = rows.next()? {
        let number: i64 = row.get(0)?;
        if current != Some(number) {
            current = Some(number);
            kept.teams.push(KeptTeam {
                leader: String::new(),
                loot_turn: None,
                exp_mode: PartyExpMode::from_stored(row.get(4)?),
                item_mode: PartyItemMode::from_stored(row.get(5)?),
                empty_since_ms: row.get::<_, Option<i64>>(12)?.map(time),
                members: Vec::new(),
            });
        }
        let Some(team) = kept.teams.last_mut() else {
            continue;
        };
        let name: String = row.get(1)?;
        if row.get(2)? {
            team.leader.clone_from(&name);
        }
        if row.get(3)? {
            team.loot_turn = Some(name.clone());
        }
        team.members.push(PartyMember {
            name,
            level: row.get(6)?,
            profession: Profession::from_u8(row.get(7)?),
            gender: Gender::from_u8(row.get(8)?),
            life: row.get(9)?,
            life_max: row.get(10)?,
            online_client: ClientKind::default(),
        });
        kept.saved_at_ms = time(row.get(11)?);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage_snapshot::SnapshotBatch;

    fn member(name: &str, level: u8) -> PartyMember {
        PartyMember {
            name: name.into(),
            level,
            profession: Profession::Taoist,
            life: 12,
            life_max: 340,
            online_client: ClientKind::default(),
            gender: Gender::Female,
        }
    }

    fn team(leader: &str, names: &[&str]) -> KeptTeam {
        KeptTeam {
            leader: leader.into(),
            loot_turn: names.last().map(|name| (*name).to_owned()),
            exp_mode: PartyExpMode::Shared,
            item_mode: PartyItemMode::RoundRobin,
            empty_since_ms: Some(55),
            members: names.iter().map(|name| member(name, 61)).collect(),
        }
    }

    fn save(name: &str) -> (std::path::PathBuf, String) {
        let id = uuid::Uuid::new_v4();
        let directory = std::env::temp_dir().join(format!("xlqy3-teams-{name}-{id}"));
        let url = format!("sqlite://{}", directory.join("save.sqlite3").display());
        crate::db::init_schema(&url).unwrap();
        (directory, url)
    }

    fn write_teams(url: &str, kept: KeptTeams) {
        let batch = SnapshotBatch {
            teams: Some(kept),
            ..SnapshotBatch::default()
        };
        crate::db::write_batch(url, &batch).unwrap();
    }

    #[test]
    fn the_newest_teams_are_read_back_whole() {
        // Arrange
        let (directory, url) = save("whole");
        let old = KeptTeams {
            saved_at_ms: 1,
            teams: vec![team("旧", &["旧", "人"])],
        };
        write_teams(&url, old);
        let teams = vec![team("乙", &["甲", "乙", "丙"]), team("丁", &["丁"])];

        // Act
        write_teams(
            &url,
            KeptTeams {
                saved_at_ms: 77,
                teams: teams.clone(),
            },
        );
        let read = load(&url).unwrap();

        // Assert
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(read.saved_at_ms, 77);
        assert_eq!(format!("{:?}", read.teams), format!("{teams:?}"));
    }

    #[test]
    fn a_save_without_teams_has_none_and_keeps_its_version() {
        // Arrange
        let (directory, url) = save("none");
        let version = |url: &str| -> i64 {
            let connection = connect(url).unwrap();
            connection
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap()
        };
        let before = version(&url);

        // Act
        let read = load(&url).unwrap();
        write_teams(&url, KeptTeams::default());

        // Assert
        let after = version(&url);
        let _ = std::fs::remove_dir_all(&directory);
        assert!(read.teams.is_empty());
        assert_eq!(before, after, "an older server still opens the save");
    }
}
