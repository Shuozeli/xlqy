//! 回城卷轴 and 随机传送卷轴: they carry their owner away at once, again and
//! again (`docs/design/travel-scrolls.md`).
//!
//! That must not be a way out of a fight with another player. So they do not
//! work in the 切磋 and 仇杀 modes, for some seconds after a blow given to or
//! taken from a player, while stunned and in exile; 土地卷轴 follows the same
//! rules. Each of the two rests between uses. Both numbers are in
//! `data/operations/travel_scrolls.json`, or in the file named by
//! `XLQY_TRAVEL_SCROLL_RULES`, and count without a restart ([`LiveRules`]).
//!
//! The scrolls themselves are the original's; its scripts keep them.

pub(crate) mod gift;

use std::collections::HashMap;

use anyhow::{ensure, Result};
use serde::Deserialize;
use xlqy3_shared::models::PlayerState;

use crate::assistant::item_use::{self, Selection};
use crate::live_file::LiveRules;
use crate::world::World;

pub(crate) const TOWN: &str = xlqy3_shared::tr!("回城卷轴");
pub(crate) const RANDOM: &str = xlqy3_shared::tr!("随机传送卷轴");
/// The talisman that does what [`RANDOM`] does, after four seconds, and is
/// used up.
const RANDOM_TALISMAN: &str = xlqy3_shared::tr!("随机传送符");
const LAND: &str = xlqy3_shared::tr!("土地卷轴");

const FORMAT: &str = "xlqy-travel-scrolls";
const VERSION: u32 = 1;
/// More would lock players out of their scrolls by a slip of the pen.
const MOST_SECONDS: u64 = 3_600;
/// From this many remembered moments on, those that are over are forgotten.
const FORGET_FROM: usize = 256;

/// Reasons that every client so far has words for.
const IN_A_FIGHT: &str = "pk-charm-restriction";
const IN_EXILE: &str = "punished";
const RESTING: &str = "item-cooldown";
const NOT_NOW: &str = "item-script-rejected";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile<'a> {
    format: &'a str,
    version: u32,
    cooldown_seconds: u64,
    seconds_after_player_fight: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TravelRules {
    /// How long each scroll rests after a use.
    pub(crate) cooldown_seconds: u64,
    /// How long nobody leaves after a blow given to or taken from a player.
    pub(crate) seconds_after_player_fight: u64,
}

impl Default for TravelRules {
    fn default() -> Self {
        Self {
            cooldown_seconds: 10,
            seconds_after_player_fight: 10,
        }
    }
}

impl LiveRules for TravelRules {
    const PATH: &'static str = "operations/travel_scrolls.json";
    const NAME: &'static str = "travel scroll rules";

    fn parse(bytes: &[u8]) -> Result<Self> {
        let file: RuleFile<'_> = serde_json::from_slice(bytes)?;
        ensure!(
            file.format == FORMAT && file.version == VERSION,
            "unknown format {} {}",
            file.format,
            file.version
        );
        ensure!(
            file.cooldown_seconds.max(file.seconds_after_player_fight) <= MOST_SECONDS,
            "nobody waits longer than {MOST_SECONDS} seconds"
        );
        Ok(Self {
            cooldown_seconds: file.cooldown_seconds,
            seconds_after_player_fight: file.seconds_after_player_fight,
        })
    }

    fn install(self, world: &mut World) {
        world.travel.rules = self;
    }
}

/// The rules, and what they need to know of the last seconds. It is kept by
/// name in the world, so leaving the game and coming back changes nothing.
#[derive(Debug, Default)]
pub(crate) struct Travel {
    pub(crate) rules: TravelRules,
    /// Last blow between each of these characters and another player.
    fights: HashMap<String, u64>,
    /// Last use of each scroll.
    uses: HashMap<(String, &'static str), u64>,
}

impl Travel {
    /// One player struck another, by hand, by magic or through a pet.
    pub(crate) fn blow(&mut self, one: &str, other: &str, now_ms: u64) {
        let over = self.rules.seconds_after_player_fight;
        forget(&mut self.fights, over, now_ms);
        for name in [one, other] {
            match self.fights.get_mut(name) {
                Some(last) => *last = now_ms,
                None => {
                    self.fights.insert(name.to_owned(), now_ms);
                }
            }
        }
    }

    /// `name` was carried away by `item`; nothing for other items.
    pub(crate) fn used(&mut self, name: &str, item: &str, now_ms: u64) {
        if let Some(scroll) = scroll(item) {
            forget(&mut self.uses, self.rules.cooldown_seconds, now_ms);
            self.uses.insert((name.to_owned(), scroll), now_ms);
        }
    }

    fn fight_seconds(&self, name: &str, now_ms: u64) -> u64 {
        let last = self.fights.get(name);
        seconds_left(last, self.rules.seconds_after_player_fight, now_ms)
    }

    fn rest_seconds(&self, name: &str, scroll: &'static str, now_ms: u64) -> u64 {
        let last = self.uses.get(&(name.to_owned(), scroll));
        seconds_left(last, self.rules.cooldown_seconds, now_ms)
    }
}

/// Seconds, rounded up, until `wait` seconds after `last` are over. A clock
/// set back does not lock anybody out.
fn seconds_left(last: Option<&u64>, wait: u64, now_ms: u64) -> u64 {
    let Some(gone) = last.and_then(|last| now_ms.checked_sub(*last)) else {
        return 0;
    };
    (wait * 1_000).saturating_sub(gone).div_ceil(1_000)
}

fn forget<K>(moments: &mut HashMap<K, u64>, wait: u64, now_ms: u64) {
    if moments.len() >= FORGET_FROM {
        moments.retain(|_, last| seconds_left(Some(last), wait, now_ms) > 0);
    }
}

/// Which of the two scrolls `item` is.
fn scroll(item: &str) -> Option<&'static str> {
    [TOWN, RANDOM].into_iter().find(|scroll| *scroll == item)
}

/// Whether the assistant stops its run and gets off its mount for `item`:
/// neither a talisman nor these scrolls work on a mount.
pub(crate) fn wants_a_stop(item: &str) -> bool {
    item.contains('符') || scroll(item).is_some()
}

/// Why nobody is carried away: the reason for the client and the words for
/// the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) reason: &'static str,
    pub(crate) text: String,
}

/// Why `player` cannot use `item` now. Items that carry nobody away are never
/// refused here.
pub(crate) fn refusal(player: &PlayerState, world: &World, item: &str) -> Option<Refusal> {
    match item {
        LAND => way_out_of_a_fight(player, world, item),
        RANDOM_TALISMAN => no_random_place(player, world),
        _ => {
            let scroll = scroll(item)?;
            way_out_of_a_fight(player, world, item)
                .or_else(|| (scroll == RANDOM).then(|| no_random_place(player, world))?)
                .or_else(|| still_resting(player, world, scroll))
        }
    }
}

/// Why 土地卷轴 does not carry `player` through its window either.
pub(crate) fn land_refusal(player: &PlayerState, world: &World) -> Option<Refusal> {
    refusal(player, world, LAND)
}

fn way_out_of_a_fight(player: &PlayerState, world: &World, item: &str) -> Option<Refusal> {
    if crate::source_flags::active(player, crate::source_flags::PUNISH) {
        return Some(Refusal {
            reason: IN_EXILE,
            text: xlqy3_shared::tr!(fmt "被流放过程中不能使用{item}"),
        });
    }
    if player.pk != crate::social::PK_MODE_PEACE {
        return Some(Refusal {
            reason: IN_A_FIGHT,
            text: xlqy3_shared::tr!(fmt "切磋和仇杀模式下不能使用{item}，请先改回和平模式"),
        });
    }
    let now_ms = world.simulation_clock.unix_time_ms();
    let seconds = world.travel.fight_seconds(&player.name, now_ms);
    if seconds > 0 {
        return Some(Refusal {
            reason: IN_A_FIGHT,
            text: xlqy3_shared::tr!(fmt "刚和玩家交过手，{seconds}秒后才能使用{item}"),
        });
    }
    (player.effects.timers[crate::effects::TIMER_FAINT] > 0).then(|| Refusal {
        reason: NOT_NOW,
        text: xlqy3_shared::tr!(fmt "眩晕时不能使用{item}"),
    })
}

/// Maps where nobody may land at random: the script says so, but only after
/// the talisman is gone.
fn no_random_place(player: &PlayerState, world: &World) -> Option<Refusal> {
    let map = world.maps.get(&player.map)?;
    (map.pk_mode >= 2).then(|| Refusal {
        reason: NOT_NOW,
        text: xlqy3_shared::tr!("你所在的地图不能随机传送").into(),
    })
}

fn still_resting(player: &PlayerState, world: &World, scroll: &'static str) -> Option<Refusal> {
    let now_ms = world.simulation_clock.unix_time_ms();
    let seconds = world.travel.rest_seconds(&player.name, scroll, now_ms);
    (seconds > 0).then(|| Refusal {
        reason: RESTING,
        text: xlqy3_shared::tr!(fmt "{seconds}秒后才能再次使用{scroll}"),
    })
}

/// What 效率保护 uses against standing still: the scroll, which costs
/// nothing, else a talisman. Nothing where neither works.
pub(crate) fn for_the_assistant(player: &PlayerState, world: &World) -> Option<Selection> {
    [RANDOM, RANDOM_TALISMAN].into_iter().find_map(|name| {
        let held = item_use::select_exact(&player.inventory, name)?;
        refusal(player, world, name).is_none().then_some(held)
    })
}

#[cfg(test)]
mod tests;
