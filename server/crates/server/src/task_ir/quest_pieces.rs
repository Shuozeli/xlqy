//! Six people replace the thing of their task that somebody lost.
//!
//! They look into the bag only, and gave a new one to whoever had none
//! there. The new one is bound now, and comes only if
//!
//! - the task stands where the thing is needed: got, and not yet handed in,
//! - the character has none anywhere, the storage and the 百宝囊 included,
//! - it had no other one of the same kind today.
//!
//! The day stands in the character's `Day` section, which the source day
//! change clears and the save already carries.

use super::eight_immortals::{find, is_call, place};
use super::{IrArgument, IrInstruction, PlayerTaskHost, TaskIrCatalogue};
use crate::daily_limits::DAY;
use crate::task_state::{set_source_value, source_log, source_value};
use anyhow::{anyhow, ensure, Context, Result};
use xlqy3_shared::models::{ItemSlot, PlayerState};
use xlqy3_shared::tr;

/// The call that gives the thing, in the place of `GiveItem`.
pub(super) const REPLACE: &str = "ReplaceQuestPiece";

pub(super) struct QuestPiece {
    pub(super) script: &'static str,
    pub(super) name: &'static str,
    /// The task log from which on the character has it.
    pub(super) got: (&'static str, i32),
    /// The task log from which on it is handed in.
    pub(super) handed_in: (&'static str, i32),
}

pub(super) const QUEST_PIECES: [QuestPiece; 6] = [
    QuestPiece {
        script: tr!(r"task\杭州城\补无为道长的药包.txt"),
        name: tr!("无为道长的药包"),
        got: (tr!("瘟疫的恐慌"), 2),
        handed_in: (tr!("瘟疫的恐慌"), 3),
    },
    QuestPiece {
        script: tr!(r"task\杭州城\补破碗.txt"),
        name: tr!("破碗"),
        got: (tr!("上当受骗"), 2),
        handed_in: (tr!("意外之喜"), 1),
    },
    QuestPiece {
        script: tr!(r"task\杭州城\补翠松石.txt"),
        name: tr!("翠松石"),
        got: (tr!("金石先生"), 1),
        handed_in: (tr!("意外之喜"), 1),
    },
    QuestPiece {
        script: tr!(r"task\杭州城\补雷盟的法杖.txt"),
        name: tr!("雷盟的法杖"),
        got: (tr!("雷盟法杖"), 3),
        handed_in: (tr!("雷盟法杖"), 4),
    },
    QuestPiece {
        script: tr!(r"task\杭州城\补雪里烧.txt"),
        name: WINE,
        got: (tr!("制造师鲁南"), 1),
        handed_in: (GIFT, 1),
    },
    QuestPiece {
        script: tr!(r"task\杭州城\补紫檀定魂樽.txt"),
        name: tr!("紫檀定魂樽"),
        got: (GIFT, 1),
        handed_in: (tr!("伯玉之泣"), 1),
    },
];
const WINE: &str = tr!("雪里烧");
/// 鲁班 drinks the wine when his task begins, which only its variable shows.
const GIFT: &str = tr!("鲁班的礼物");

impl QuestPiece {
    fn is_needed(&self, player: &PlayerState) -> bool {
        let reached = |(task, step): (&str, i32)| source_log(player, task) >= step;
        let drunk = self.name == WINE && player.task_vars.get(GIFT).is_some_and(|step| *step > 0);
        reached(self.got) && !reached(self.handed_in) && !drunk
    }

    /// Where the day's replacement is noted.
    pub(super) fn key(&self) -> String {
        format!("Replaced/{}", self.name)
    }
}

/// Whether `player` has a `name` anywhere.
fn owns(player: &PlayerState, name: &str) -> bool {
    let inventory = &player.inventory;
    let named = |item: &ItemSlot| item.name == name;
    [
        &inventory.bag,
        &inventory.quick,
        &inventory.craft,
        &inventory.store,
        &inventory.sale,
        &inventory.trade,
    ]
    .into_iter()
    .any(|slots| slots.iter().flatten().any(named))
        || inventory.cursor.as_ref().is_some_and(named)
        || inventory.pending_pick_items.iter().any(named)
        || player.v3_bag().is_some_and(|bag| bag.count_item(name) > 0)
}

impl TaskIrCatalogue {
    pub(super) fn replace_quest_pieces_once(&mut self) -> Result<()> {
        for piece in QUEST_PIECES {
            let script = find(&mut self.server_scripts, piece.script)?;
            let at = place(script, |line| is_call(line, "GiveItem"))?;
            let gift = &mut script.instructions[at];
            ensure!(
                gift.arguments.first().and_then(IrArgument::string) == Some(piece.name)
                    && gift.arguments.get(1).and_then(IrArgument::integer) == Some(1),
                "{} gives something else",
                piece.script
            );
            gift.host_name = REPLACE.into();
        }
        Ok(())
    }
}

impl PlayerTaskHost<'_> {
    pub(super) fn replace_quest_piece(&mut self, instruction: &IrInstruction) -> Result<()> {
        let name = (instruction.arguments.first()).and_then(IrArgument::string);
        let piece = (QUEST_PIECES.iter())
            .find(|piece| Some(piece.name) == name)
            .with_context(|| format!("{} replaces nothing", instruction.raw))?;
        if !piece.is_needed(self.player) {
            return Ok(());
        }
        let refusal = if owns(self.player, piece.name) {
            Some(tr!("您已经有{}了，请到仓库、百宝囊等处找一找", piece.name))
        } else if source_value(self.player, DAY, &piece.key()) > 0 {
            Some(tr!("{}今天已经补过一次，请明日再来", piece.name))
        } else {
            None
        };
        if let Some(told) = refusal {
            self.effects.system_messages.push(told);
            return Ok(());
        }

        let items = self
            .items
            .ok_or_else(|| anyhow!("{REPLACE} needs the item catalogue"))?;
        let mut item = items.new_source_slot(piece.name, 1)?;
        item.bound = true;
        self.receive_script_reward_item(items, item, REPLACE)?;
        set_source_value(self.player, DAY, &piece.key(), 1)?;
        self.mutated = true;
        self.effects.inventory_changed = true;
        Ok(())
    }
}
