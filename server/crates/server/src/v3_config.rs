//! The XLQY 3.0 rules (`data/v3/*.json`): economy, map policies, dynamic
//! rates, equipment, world bosses, pets, dungeons and dailies.
//!
//! Read and checked once, before the game runs. To change them, restart the
//! server.

use std::path::PathBuf;
use std::sync::OnceLock;

use xlqy3_shared::v3::config::V3ConfigBundle;

static RULES: OnceLock<V3ConfigBundle> = OnceLock::new();

/// Read the rules from `dir` (`data/v3`). The first rules read stay.
pub fn init_global(dir: impl Into<PathBuf>) -> Result<(), String> {
    crate::game_thread::may_block("the 3.0 rules");
    let _ = RULES.set(V3ConfigBundle::load_from_dir(&dir.into())?);
    Ok(())
}

/// The rules. Unit tests that did not call [`init_global`] get the ones of
/// this repository.
pub fn current() -> &'static V3ConfigBundle {
    RULES.get_or_init(|| {
        [
            PathBuf::from("data/v3"),
            PathBuf::from("../data/v3"),
            PathBuf::from("../../data/v3"),
            // From the folder of a crate, where its tests run.
            PathBuf::from("../../../data/v3"),
        ]
        .into_iter()
        .filter(|dir| dir.join("economy.json").exists())
        .find_map(|dir| V3ConfigBundle::load_from_dir(&dir).ok())
        .expect("could not locate data/v3/*.json")
    })
}

/// Simulation only: nobody plays by hand there, so on every map the assistant
/// stands in for the player.
#[cfg(test)]
pub(crate) fn let_the_assistant_stand_in_for_a_hand() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3");
    let mut rules = V3ConfigBundle::load_from_dir(&dir).unwrap();
    rules.map_policy.maps.iter_mut().for_each(|map| map.allow_afk = true);
    assert!(RULES.set(rules).is_ok(), "the rules were read before");
}
