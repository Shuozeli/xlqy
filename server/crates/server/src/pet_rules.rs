//! How many stars a pet may be enhanced to, and how hard it may hit another
//! player (`docs/design/pet-stars.md`).
//!
//! The original allowed 16 stars; from 2026-12-16 to 2026-12-29 pets stopped
//! at 11 (both owner decisions). With 16 a pet would strike most players down
//! with one blow, and nobody can strike it back: a blow takes at most a part
//! of the player's full life.
//!
//! Both numbers are read again every few seconds
//! (`data/operations/pet_rules.json`, or the file named by `XLQY_PET_RULES`):
//! a change counts without a restart. Clients hear of the stars at their next
//! login. A pet that has more keeps them.

use anyhow::{ensure, Result};
use serde::Deserialize;
use xlqy3_shared::formulas::HitResult;

use crate::crafting::SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP;
use crate::live_file::LiveRules;
use crate::world::World;

const FORMAT: &str = "xlqy-pet-rules";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct PetRulesFile<'a> {
    format: &'a str,
    version: u32,
    most_stars: u8,
    most_player_life_pct: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PetRules {
    pub(crate) most_stars: u8,
    /// One blow takes at most so many percent of a player's full life.
    pub(crate) most_player_life_pct: u8,
}

impl Default for PetRules {
    fn default() -> Self {
        Self {
            most_stars: SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP,
            most_player_life_pct: 5,
        }
    }
}

impl PetRules {
    /// Weakens a blow on a player with this shield and full life. What the
    /// shield catches counts too, or one blow would take all of it.
    pub(crate) fn against_player(self, hit: &mut HitResult, shield: i32, life_max: i32) {
        let most = i64::from(life_max) * i64::from(self.most_player_life_pct) / 100;
        let most = i32::try_from(most.max(1)).unwrap_or(i32::MAX);
        let shield = shield.max(0);
        let caught = shield - hit.shield_remaining;
        if hit.damage.saturating_add(caught) > most {
            // Every blow is felt, through any shield.
            let caught = caught.min(most - 1);
            hit.shield_remaining = shield - caught;
            hit.damage = hit.damage.min(most - caught);
        }
    }
}

impl LiveRules for PetRules {
    const PATH: &'static str = "operations/pet_rules.json";
    const NAME: &'static str = "pet rules";

    fn parse(bytes: &[u8]) -> Result<Self> {
        let file: PetRulesFile<'_> = serde_json::from_slice(bytes)?;
        ensure!(
            file.format == FORMAT && file.version == VERSION,
            "unknown format {} {}",
            file.format,
            file.version
        );
        // The costs and chances end there.
        ensure!(
            (1..=SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP).contains(&file.most_stars),
            "most_stars must be 1 to {SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP}, not {}",
            file.most_stars
        );
        ensure!(
            (1..=100).contains(&file.most_player_life_pct),
            "most_player_life_pct must be 1 to 100, not {}",
            file.most_player_life_pct
        );
        Ok(Self {
            most_stars: file.most_stars,
            most_player_life_pct: file.most_player_life_pct,
        })
    }

    fn install(self, world: &mut World) {
        world.data.crafting.limit_pet_stars(self.most_stars);
        world.pet_rules = self;
    }
}

#[cfg(test)]
#[path = "pet_rules_tests.rs"]
mod tests;
