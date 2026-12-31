//! The ring of the 八仙 quest (`docs/design/baxian-ring.md`).
//!
//! The quest can be done once a calendar week. Its ring has innate lines:
//! how many, and their values, are rolled at the hand-in. The odds are in
//! `data/operations/quest_ring.json`, or in the file named by
//! `XLQY_QUEST_RING_RULES`, and count without a restart ([`LiveRules`]).
//!
//! The rings of the 启缘 line that carry lines are these; nothing else gives
//! them any. Only they may be traded, and nothing recycles them. The ones
//! from before, and those of the starter pack, have no lines and stay as
//! they were.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{ensure, Result};
use rand::Rng;
use serde::Deserialize;
use xlqy3_shared::models::{Gender, ItemSlot, PlayerState};
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::equipment::{roll_affixes, V3Affix};

use crate::items::{ItemCatalogue, ItemDefinition};
use crate::live_file::LiveRules;
use crate::task_ir::eight_immortals::QUEST;
use crate::task_state;
use crate::world::World;

const FORMAT: &str = "xlqy-quest-ring";
const VERSION: u32 = 1;
/// The kinds of lines there are; no ring has one twice.
const MOST_LINES: u8 = 8;
/// What the script of the quest gave the ring (`GiveTaskItem`, line 70).
const APPEARANCE_FLAGS: u32 = 7_340_045;

/// Every ring of the line, for men and for women.
const RINGS: [&str; 10] = [
    xlqy3_shared::tr!("启缘之戒"),
    xlqy3_shared::tr!("缘启之戒"),
    xlqy3_shared::tr!("启缘铜戒"),
    xlqy3_shared::tr!("缘启铜戒"),
    xlqy3_shared::tr!("启缘银戒"),
    xlqy3_shared::tr!("缘启银戒"),
    xlqy3_shared::tr!("启缘金戒"),
    xlqy3_shared::tr!("缘启金戒"),
    xlqy3_shared::tr!("启缘钻戒"),
    xlqy3_shared::tr!("缘启钻戒"),
];

/// Where a character keeps what it had from the quest. Forgetting the quest,
/// by 删除任务 or by an ascension, leaves it alone.
const SECTION: &str = xlqy3_shared::tr!("八仙戒指");
/// The Monday of the week of the last ring, as a day number.
const WEEK: &str = xlqy3_shared::tr!("周");
const TIMES: &str = xlqy3_shared::tr!("次数");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Roll {
    pub(crate) lines: u8,
    percent: u32,
    pub(crate) tier: EquipTier,
    /// The first line is a gold one.
    sure_gold: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QuestRingRules {
    format: String,
    version: u32,
    /// Whether whoever finished the quest gets it again the next week.
    pub(crate) weekly: bool,
    /// From this level on the quest gives the silver ring.
    silver_from_level: u8,
    /// The chance of each line to be a gold one.
    gold_percent: u32,
    rolls: Vec<Roll>,
}

impl LiveRules for QuestRingRules {
    const PATH: &'static str = "operations/quest_ring.json";
    const NAME: &'static str = "rules of the quest ring";

    fn parse(bytes: &[u8]) -> Result<Self> {
        let rules: Self = serde_json::from_slice(bytes)?;
        ensure!(
            rules.format == FORMAT && rules.version == VERSION,
            "unknown format {} {}",
            rules.format,
            rules.version
        );
        ensure!(rules.gold_percent <= 100, "gold_percent is over 100");
        let percent: u64 = rules.rolls.iter().map(|roll| u64::from(roll.percent)).sum();
        ensure!(
            percent == 100,
            "the rolls add up to {percent} percent, not 100"
        );
        ensure!(
            rules
                .rolls
                .windows(2)
                .all(|two| two[0].lines < two[1].lines),
            "the rolls do not go from fewer lines to more"
        );
        for roll in &rules.rolls {
            ensure!(
                (1..=MOST_LINES).contains(&roll.lines),
                "a ring has 1 to {MOST_LINES} lines, not {}",
                roll.lines
            );
        }
        Ok(rules)
    }

    fn install(self, world: &mut World) {
        world.quest_ring = Arc::new(self);
    }
}

/// No rules yet: the server reads them before anybody plays. Tests play by
/// the ones of this repository.
impl Default for QuestRingRules {
    fn default() -> Self {
        #[cfg(test)]
        return Self::parse(include_bytes!(
            "../../../../data/operations/quest_ring.json"
        ))
        .unwrap();
        #[cfg(not(test))]
        Self {
            format: FORMAT.into(),
            version: VERSION,
            weekly: false,
            silver_from_level: 0,
            gold_percent: 0,
            rolls: Vec::new(),
        }
    }
}

impl QuestRingRules {
    /// The most lines a ring can have now; such a ring is announced.
    pub(crate) fn most_lines(&self) -> usize {
        self.rolls.last().map_or(0, |roll| usize::from(roll.lines))
    }

    fn roll<R: Rng + ?Sized>(&self, rng: &mut R) -> Result<(Roll, Vec<V3Affix>)> {
        ensure!(
            !self.rolls.is_empty(),
            "the rules of the quest ring were not read"
        );
        let mut at = rng.gen_range(0..100);
        let roll = self
            .rolls
            .iter()
            .find(|roll| {
                let hit = at < roll.percent;
                at = at.saturating_sub(roll.percent);
                hit
            })
            .copied()
            .expect("the rolls add up to 100");
        let affixes = roll_affixes(
            usize::from(roll.lines),
            roll.sure_gold,
            f64::from(self.gold_percent) / 100.0,
            &crate::v3_config::current().equipment_rules.affix_pool,
            rng,
        );
        Ok((roll, affixes))
    }

    /// A new ring for `player`.
    pub(crate) fn ring<R: Rng + ?Sized>(
        &self,
        items: &ItemCatalogue,
        player: &PlayerState,
        rng: &mut R,
    ) -> Result<ItemSlot> {
        let (roll, affixes) = self.roll(rng)?;
        let silver = player.level >= self.silver_from_level;
        let name = RINGS[usize::from(silver) * 4 + usize::from(player.gender == Gender::Female)];
        let mut ring =
            items.new_task_reward_slot(name, roll.tier as i32, 0, APPEARANCE_FLAGS, false, 0)?;
        ring.innate_affixes = affixes;
        Ok(ring)
    }
}

/// Whether `item` is a ring the quest gave with innate lines.
pub(crate) fn is_rolled(item: &ItemSlot) -> bool {
    !item.innate_affixes.is_empty() && RINGS.contains(&item.name.as_str())
}

/// Whether others may have `item`: the catalogue decides for a whole kind of
/// item, and says no to these rings.
pub(crate) fn may_change_hands(item: &ItemSlot, definition: &ItemDefinition) -> bool {
    definition.behavior.can_trade || is_rolled(item)
}

/// How often `player` had the ring.
pub(crate) fn times(player: &PlayerState) -> i32 {
    task_state::source_value(player, SECTION, TIMES)
}

/// Whether `player` had the ring in the week of `today`.
pub(crate) fn had_this_week(player: &PlayerState, today: i32) -> bool {
    times(player) > 0
        && task_state::source_value(player, SECTION, WEEK) >= crate::rewards::week_of(today)
}

/// Remember that `player` has the ring of this week.
pub(crate) fn note(player: &mut PlayerState, today: i32) -> Result<()> {
    task_state::adjust_source_value(player, SECTION, TIMES, 1)?;
    task_state::set_source_value(player, SECTION, WEEK, crate::rewards::week_of(today))?;
    Ok(())
}

/// The task logs of `player` as a teammate's script reads them: 百草堂 wants
/// a companion who has finished the 八仙 quest, and one who is at it again
/// has.
pub(crate) fn logs_for_a_teammate(player: &PlayerState) -> BTreeMap<String, i32> {
    let mut logs = player.task_state.source_logs.clone();
    if times(player) > 0 {
        logs.insert(QUEST.into(), 1);
    }
    logs
}

/// `player` finished the quest before the weeks were counted: its next ring
/// is not its first.
pub(crate) fn note_older_completion(player: &mut PlayerState) -> Result<()> {
    if times(player) == 0 {
        task_state::set_source_value(player, SECTION, TIMES, 1)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "quest_ring_tests.rs"]
mod tests;
