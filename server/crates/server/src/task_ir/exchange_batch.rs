//! 「兑换10个」 (owner decision 2026-11-23, not in the original): the source
//! 兑换 menus exchange one item per confirmation. Each exchange menu below
//! also offers 兑换10个. With at least ten items in the bag and quick bar the
//! source exchange script runs ten times inside the same dialogue command
//! (one transaction: all ten or, on an error, none); with one to nine it runs
//! once; with none the NPC script refuses with its own source line before
//! either option is shown. The rewards stay the source script's own, so the
//! client derives the combined 你得到了N经验/元神/仙币/声望 line and the
//! 经验 飘字 from the stat deltas, and every run plays its own firework.
//!
//! Where the source confirmation `Select` has a free third slot the option
//! is appended there. 藏仙 has no confirmation (its menu `Select` is full), so
//! its pre-exchange line becomes a two-choice node instead.

use xlqy3_shared::models::{DialogueChoice, PlayerState};

/// The choice id of the appended option; source choice ids are hashes.
pub(super) const TEN_CHOICE_ID: &str = "exchange:10";
/// The choice id of the single exchange on a converted 藏仙 line.
pub(super) const ONE_CHOICE_ID: &str = "exchange:1";
pub(super) const BATCH: u16 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Anchor {
    /// The confirmation `Select` at this source line: append 兑换10个.
    Prompt,
    /// The `Talk` line at this source line: offer 兑换1个 / 兑换10个.
    Line,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Site {
    pub(super) talk: &'static str,
    pub(super) source_line: u32,
    pub(super) anchor: Anchor,
    pub(super) item: &'static str,
    /// Normalized id of the server exchange script the talk hands off to.
    pub(super) target: &'static str,
}

// Identity keys (script ids, item names) go through the no-op `tr!` like
// assistant_exchange::spec, so the i18n literal ratchet stays shrink-only.
const SITES: &[Site] = &[
    Site {
        talk: xlqy3_shared::tr!("talk\\杭州城\\藏仙.txt"),
        source_line: 190,
        anchor: Anchor::Line,
        item: xlqy3_shared::tr!("魔魄"),
        target: xlqy3_shared::tr!("task\\宝洞\\魔魄奖励.txt"),
    },
    Site {
        talk: xlqy3_shared::tr!("talk\\江陵府\\藏仙.txt"),
        source_line: 190,
        anchor: Anchor::Line,
        item: xlqy3_shared::tr!("魔魄"),
        target: xlqy3_shared::tr!("task\\宝洞\\魔魄奖励.txt"),
    },
    Site {
        talk: xlqy3_shared::tr!("talk\\杭州城\\试炼仙子.txt"),
        source_line: 113,
        anchor: Anchor::Prompt,
        item: xlqy3_shared::tr!("试炼石"),
        target: xlqy3_shared::tr!("task\\活动\\试炼石随机.txt"),
    },
    Site {
        talk: xlqy3_shared::tr!("talk\\杭州城\\寿星.txt"),
        source_line: 153,
        anchor: Anchor::Prompt,
        item: xlqy3_shared::tr!("谪仙露"),
        target: xlqy3_shared::tr!("task\\活动\\寿星的奖励.txt"),
    },
    Site {
        talk: xlqy3_shared::tr!("talk\\五行山东\\混元大仙.txt"),
        source_line: 30,
        anchor: Anchor::Prompt,
        item: xlqy3_shared::tr!("五行幻石"),
        target: xlqy3_shared::tr!("task\\活动\\五行幻石兑换脚本.txt"),
    },
    Site {
        talk: xlqy3_shared::tr!("talk\\五行山西\\混元大仙.txt"),
        source_line: 30,
        anchor: Anchor::Prompt,
        item: xlqy3_shared::tr!("五行幻石"),
        target: xlqy3_shared::tr!("task\\活动\\五行幻石兑换脚本.txt"),
    },
];

/// The site anchored at `source_line` of the client script `talk`.
pub(super) fn site(talk: &str, source_line: u32, anchor: Anchor) -> Option<usize> {
    SITES.iter().position(|site| {
        site.anchor == anchor && site.source_line == source_line && same_id(site.talk, talk)
    })
}

pub(super) fn get(index: usize) -> &'static Site {
    &SITES[index]
}

fn same_id(left: &str, right: &str) -> bool {
    let normalize = |id: &str| id.replace('/', "\\").to_lowercase();
    normalize(left) == normalize(right)
}

/// Whether `target` (a RunTask handoff) is this site's exchange script.
pub(super) fn is_target(site: &Site, target: &str) -> bool {
    same_id(site.target, target)
}

pub(super) fn ten_choice(source_ordinal: i32) -> DialogueChoice {
    DialogueChoice {
        id: TEN_CHOICE_ID.into(),
        label: xlqy3_shared::tr!("兑换10个").into(),
        columns: Vec::new(),
        source_ordinal,
    }
}

pub(super) fn one_choice() -> DialogueChoice {
    DialogueChoice {
        id: ONE_CHOICE_ID.into(),
        label: xlqy3_shared::tr!("兑换1个").into(),
        columns: Vec::new(),
        source_ordinal: 1,
    }
}

/// Source `GetItem`: the bag and quick-bar quantity of `item`.
pub(super) fn held(player: &PlayerState, item: &str) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .chain(player.inventory.quick.iter())
        .flatten()
        .filter(|slot| slot.name == item)
        .map(|slot| u32::from(slot.quantity))
        .sum()
}

/// How many times a requested 兑换10个 runs the exchange script.
pub(super) fn runs(site: &Site, player: &PlayerState) -> u16 {
    if held(player, site.item) >= u32::from(BATCH) {
        BATCH
    } else {
        1
    }
}

/// The exchange-batch site eligible for assistant auto-exchange batching
/// (魔魄: 10 at once when holding >= 10, 1 at a time for 1..9).
pub(super) fn assistant_site(script_id: &str) -> Option<usize> {
    let demon_soul_script = xlqy3_shared::tr!("task\\宝洞\\魔魄奖励.txt");
    if !same_id(script_id, demon_soul_script) {
        return None;
    }
    SITES
        .iter()
        .position(|site| is_target(site, demon_soul_script))
}
