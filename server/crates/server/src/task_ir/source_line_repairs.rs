//! Two faults in the selected script package that are wrong lines, not wrong
//! characters (those are in `tools/quest_text/corrections.json`).
//!
//! - The three 传功长老 scripts greet every player with an advertisement for a
//!   private-server website, added by whoever repacked the archive. The line
//!   is skipped.
//! - In `渔翁.txt` the player's farewell 「那我们去了，前辈再见！」 is spoken
//!   by 渔翁 himself. It is given to the player, like the line two above it.
//!
//! A `comment` keeps its place in the program, so procedure and label indices
//! stay valid.

use super::TaskIrCatalogue;
use anyhow::{anyhow, ensure, Result};

/// Domain of the advertised site; no original line contains it.
pub(super) const ADVERT: &str = "www.soke163.com";
pub(super) const ADVERT_SCRIPTS: [&str; 3] = [
    xlqy3_shared::tr!(r"talk\杭州城\儒家传功长老.txt"),
    xlqy3_shared::tr!(r"talk\杭州城\道家传功长老.txt"),
    xlqy3_shared::tr!(r"talk\杭州城\释家传功长老.txt"),
];
pub(super) const FISHERMAN_SCRIPT: &str = xlqy3_shared::tr!(r"talk\杭州城\渔翁.txt");
pub(super) const FAREWELL: &str = xlqy3_shared::tr!("那我们去了，前辈再见！");
const PLAYER: &str = xlqy3_shared::tr!("主角");

impl TaskIrCatalogue {
    pub(super) fn repair_source_lines(&mut self) -> Result<()> {
        for id in ADVERT_SCRIPTS {
            let script = self
                .client_scripts
                .iter_mut()
                .find(|script| script.id == id)
                .ok_or_else(|| anyhow!("missing {id}"))?;
            let mut removed = 0;
            for instruction in &mut script.instructions {
                if instruction.op == "dialogue" && instruction.text.contains(ADVERT) {
                    instruction.op = "comment".into();
                    removed += 1;
                }
            }
            ensure!(
                removed == 1,
                "{id}: expected one advertisement, found {removed}"
            );
            if let Some(count) = script.operation_counts.get_mut("dialogue") {
                *count -= 1;
            }
            *script.operation_counts.entry("comment".into()).or_insert(0) += 1;
        }

        let farewell = self
            .client_scripts
            .iter_mut()
            .find(|script| script.id == FISHERMAN_SCRIPT)
            .ok_or_else(|| anyhow!("missing {FISHERMAN_SCRIPT}"))?
            .instructions
            .iter_mut()
            .find(|instruction| instruction.op == "dialogue" && instruction.text == FAREWELL)
            .ok_or_else(|| anyhow!("{FISHERMAN_SCRIPT} has no farewell line"))?;
        farewell.speaker = PLAYER.into();
        farewell.portrait = PLAYER.into();
        Ok(())
    }
}
