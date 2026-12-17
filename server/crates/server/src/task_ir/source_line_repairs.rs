//! Lines of the selected script package that are wrong, not just misspelled
//! characters (those are in `tools/quest_text/corrections.json`).
//!
//! - The three 传功长老 scripts greet every player with an advertisement for a
//!   private-server website, added by whoever repacked the archive. The line
//!   is skipped.
//! - In `渔翁.txt` the player's farewell 「那我们去了，前辈再见！」 is spoken
//!   by 渔翁 himself. It is given to the player, like the line two above it.
//! - `转职丹.txt` told the player to learn the new profession's skills
//!   himself. The remake grants them at rank 1 (owner decision 2026-12-17,
//!   `starter_pack::skills`), so the line says that.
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
pub(super) const CLASS_CHANGE_SCRIPT: &str = xlqy3_shared::tr!(r"talk\主角\转职丹.txt");
pub(super) const CLASS_CHANGE_SOURCE: &str = xlqy3_shared::tr!(
    "使用转职丹转职后，职业技能将被清空，生活技能保留。技能点将被重置，需要自行学习新职业技能。"
);
pub(super) const CLASS_CHANGE_TEXT: &str = xlqy3_shared::tr!(
    "使用转职丹转职后，原职业技能将被清空，生活技能保留。技能点将被重置，新职业的全部技能会自动学会1级，不花技能点。"
);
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

        self.client_scripts
            .iter_mut()
            .find(|script| script.id == CLASS_CHANGE_SCRIPT)
            .ok_or_else(|| anyhow!("missing {CLASS_CHANGE_SCRIPT}"))?
            .instructions
            .iter_mut()
            .find(|line| line.op == "dialogue" && line.text == CLASS_CHANGE_SOURCE)
            .ok_or_else(|| anyhow!("{CLASS_CHANGE_SCRIPT} has no skill line"))?
            .text = CLASS_CHANGE_TEXT.into();
        Ok(())
    }
}
