//! What a couple gets for fighting side by side, beyond the experience.
//!
//! In the original each kill of one half gives the other one a 元神 too, so
//! a couple earns twice what others do. That is off until the owner wants it
//! (`data/operations/couples.json`, or the file named by
//! `XLQY_COUPLE_RULES`); a change counts without a restart.

use anyhow::{ensure, Result};
use serde::Deserialize;

use crate::live_file::LiveRules;
use crate::world::World;

const FORMAT: &str = "xlqy-couples";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct CoupleFile<'a> {
    format: &'a str,
    version: u32,
    second_numen_per_kill: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CoupleRules {
    /// The one who did not kill gets the 元神 of the kill too.
    pub(crate) second_numen_per_kill: bool,
}

impl LiveRules for CoupleRules {
    const PATH: &'static str = "operations/couples.json";
    const NAME: &'static str = "couple rules";

    fn parse(bytes: &[u8]) -> Result<Self> {
        let file: CoupleFile<'_> = serde_json::from_slice(bytes)?;
        ensure!(
            file.format == FORMAT && file.version == VERSION,
            "unknown format {} {}",
            file.format,
            file.version
        );
        Ok(Self {
            second_numen_per_kill: file.second_numen_per_kill,
        })
    }

    fn install(self, world: &mut World) {
        world.couples = self;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_file::LiveFile;
    use std::path::Path;

    #[test]
    fn the_second_numen_is_off_and_can_be_switched_on() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut file = LiveFile::<CoupleRules>::open(&data, None).unwrap();
        let shipped = *file.rules();
        let on =
            format!(r#"{{"format":"{FORMAT}","version":{VERSION},"second_numen_per_kill":true}}"#);

        // Act
        let changed = file.changed(Ok(on.into_bytes())).unwrap();

        // Assert
        assert!(!shipped.second_numen_per_kill);
        assert!(changed.is_some_and(|rules| rules.second_numen_per_kill));
    }
}
