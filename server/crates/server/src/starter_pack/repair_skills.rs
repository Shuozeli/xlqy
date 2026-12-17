//! Batch form of the login skill repairs (owner request 2026-12-17;
//! `xlqy3-server --repair-skills [--dry-run]`, run against a stopped
//! server's local SQLite file; see docs/new-character-starter-pack.md).
//!
//! Runs [`super::skills::repair_saved_skills`], the code a login runs, on
//! every active character and writes the changed ones back in one SQLite
//! transaction, so a re-run changes nothing. A save the repair refuses is
//! reported and left alone; a row that cannot be decoded stops the run before
//! anything is written. Characters the repair does not touch although they
//! hold fewer 战斗点 than a whole reset gives are listed for a look by hand;
//! with `--restore-fight-points` they get the missing points back (owner
//! decision 2026-12-17, four characters).
//! A dry run reports the same and writes nothing.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use xlqy3_shared::models::PlayerState;

use crate::skills::SkillCatalogue;

/// Totals and one line per changed or refused character.
#[derive(Debug, Default)]
pub(crate) struct Summary {
    pub(crate) dry_run: bool,
    pub(crate) checked: usize,
    pub(crate) repaired: usize,
    pub(crate) refused: usize,
    pub(crate) restored_points: i32,
    lines: Vec<String>,
}

impl Summary {
    pub(crate) fn render(&self) -> String {
        let mode = if self.dry_run {
            "DRY RUN (nothing written)"
        } else {
            "APPLIED"
        };
        let mut text = format!(
            "skill repair: {mode}\nchecked {}, repaired {}, refused {}, combat points restored {}\n",
            self.checked, self.repaired, self.refused, self.restored_points
        );
        for line in &self.lines {
            let _ = writeln!(text, "{line}");
        }
        text
    }
}

/// What a run may do besides the login repairs.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Options {
    /// Report only, write nothing.
    pub(crate) dry_run: bool,
    /// Also give back the 战斗点 a character is short of a whole reset.
    pub(crate) restore_fight_points: bool,
}

/// Repair every active character of `storage_url`.
pub(crate) fn run(storage_url: &str, data: &Path, options: Options) -> Result<Summary> {
    run_with(&SkillCatalogue::load_required(data)?, storage_url, options)
}

pub(crate) fn run_with(
    skills: &SkillCatalogue,
    storage_url: &str,
    options: Options,
) -> Result<Summary> {
    let mut summary = Summary {
        dry_run: options.dry_run,
        ..Summary::default()
    };
    let mut changed = Vec::new();
    for (account, loaded) in crate::db::active_player_records(storage_url)? {
        summary.checked += 1;
        let mut player = loaded.player;
        let before = points_and_skills(&player);
        let mut result = super::skills::repair_saved_skills(&mut player, skills);
        let short = super::skills::missing_fight_points(&player, skills);
        if short > 0 && options.restore_fight_points && result.is_ok() {
            player.fight_pts += short;
            result = Ok(true);
            summary.restored_points += short;
            summary.lines.push(format!(
                "restored {account}/{}: {short} combat points up to a whole reset",
                player.name
            ));
        } else if short > 0 {
            summary.lines.push(format!(
                "check {account}/{}: {short} combat points below a whole reset, left as they are",
                player.name
            ));
        }
        match result {
            Ok(false) => {}
            Ok(true) => {
                let after = points_and_skills(&player);
                summary.repaired += 1;
                summary.lines.push(format!(
                    "repaired {account}/{}: skills {} -> {}, combat points {} -> {}, life points {} -> {}",
                    player.name, before.0, after.0, before.1, after.1, before.2, after.2
                ));
                changed.push((account, loaded.revision, player));
            }
            Err(error) => {
                summary.refused += 1;
                summary
                    .lines
                    .push(format!("refused {account}/{}: {error:#}", player.name));
            }
        }
    }
    if !options.dry_run && !changed.is_empty() {
        let rows = changed
            .iter()
            .map(|(account, revision, player)| (account.as_str(), *revision, player))
            .collect::<Vec<_>>();
        crate::db::save_players_if_revisions(storage_url, &rows)
            .context("write the repaired characters")?;
    }
    Ok(summary)
}

/// Learned skills (rank 1 or higher), 战斗点 and 生活点.
fn points_and_skills(player: &PlayerState) -> (usize, i32, i32) {
    let learned = player.skills.iter().filter(|entry| entry.level > 0).count();
    (learned, player.fight_pts, player.live_pts)
}

#[cfg(test)]
#[path = "repair_skills_tests.rs"]
mod tests;
