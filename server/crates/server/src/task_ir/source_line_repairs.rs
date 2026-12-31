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
//! - `强化礼包.txt` gives three kinds of items but opens with two free slots
//!   (`$Num > 38` of 40). The third went to the cursor, or was destroyed while
//!   the assistant ran. The box now asks for three.
//! - One draw of `寻宝锄.txt`, one in three for a 强化宝石, and one of
//!   `幽冥令兑换奖励.txt`, one in ten for a 仙侣结, have their `EndIf` but not
//!   their `If($R == 1)`. The line is put in ([`LOST_IFS`]).
//! - `赃物奖励.txt` sends 楮太守 to one of four maps. Three of the four
//!   branches have no `EndIf`, so one hand-in sent him to three maps or four.
//!   The lines are put in ([`LOST_END_IFS`]).
//! - 萧木 wants roses of five colours and 马致远 three things. The scripts
//!   count all of them, and then look at one number again and again. Each
//!   check now looks at its own ([`WRONG_NUMBERS`]).
//! - 太湖龙王 asks for a 土灵石 and took a 盐石. He takes what he asks for.
//! - Four gifts of 宝藏尽现 and 斩除蝎妖 share their line with another call,
//!   which became a part of the last number. The number is a 1 again, so they
//!   are bound like the other gifts there ([`RUN_TOGETHER`]).
//! - 意外之喜 asks whether its reward was given, but reads the log of another
//!   name, with a wide bracket at its end. It reads its own ([`SURPRISE`]).
//! - Whoever replaces the 雷盟的法杖 asks for level 16, but the check names no
//!   number, so nobody was ever high enough. It looks at the level.
//! - `行者之路奖励.txt` pays its 860 money on the line of an `EndIf`, and the
//!   original program read only the first statement of a line. The quest text
//!   has always promised the money, so it is paid (owner decision
//!   2026-12-29); it counts under the ten loop quests of the day as before.
//!
//! A `comment` keeps its place in the program, so procedure and label indices
//! stay valid; the line that is put in stands behind the last procedure's
//! start.

use super::event_rewards::{HOE, TOKENS};
use super::{IrArgument, TaskIrCatalogue};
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
pub(super) const ENHANCE_PACK_SCRIPT: &str = xlqy3_shared::tr!(r"task\物品\强化礼包.txt");
/// Script, line and sides of each draw without its condition.
pub(super) const LOST_IFS: [(&str, u32, i64); 2] = [(HOE, 107, 3), (TOKENS, 56, 10)];
pub(super) const LOOT: &str = xlqy3_shared::tr!(r"task\活动\赃物奖励.txt");
/// The last line of each branch without its end.
pub(super) const LOST_END_IFS: [u32; 3] = [24, 27, 30];
/// Script, line, the variable that it looks at, and the one that is meant.
pub(super) const WRONG_NUMBERS: [(&str, u32, &str, &str); 10] = [
    (ROSES_TALK, 50, "hmg", "bmg"),
    (ROSES_TALK, 54, "hmg", "lmg"),
    (ROSES_TALK, 58, "hmg", "mg"),
    (ROSES_TALK, 62, "hmg", "zmg"),
    (ROSES, 44, "hmg", "bmg"),
    (ROSES, 47, "hmg", "lmg"),
    (ROSES, 50, "hmg", "mg"),
    (ROSES, 53, "hmg", "zmg"),
    (SWORD_TALK, 83, "amc", "bmc"),
    (SWORD, 21, "amc", "bmc"),
];
const ROSES_TALK: &str = xlqy3_shared::tr!(r"talk\杭州城\萧木.txt");
pub(super) const ROSES: &str = xlqy3_shared::tr!(r"task\情侣任务\一往情深的奖励.txt");
const SWORD_TALK: &str = xlqy3_shared::tr!(r"talk\杭州城\马致远.txt");
pub(super) const SWORD: &str = xlqy3_shared::tr!(r"task\主线任务\玉剑青桐奖励.txt");
pub(super) const FILIAL: &str = xlqy3_shared::tr!(r"task\活动\孝感动天奖励.txt");
pub(super) const SURPRISE: &str = xlqy3_shared::tr!(r"task\杭州城\意外之喜奖励.txt");
const SURPRISE_LOG: &str = xlqy3_shared::tr!("意外之喜");
const STAFF: &str = super::quest_pieces::QUEST_PIECES[3].script;
const DRAGON_KING_TAKES: u32 = 946;
/// Script and line of each gift with a second call behind it.
pub(super) const RUN_TOGETHER: [(&str, u32); 4] = [
    (TREASURE, 55),
    (TREASURE, 57),
    (SCORPION, 64),
    (SCORPION, 67),
];
const TREASURE: &str = super::couple_rewards::REWARDS[0].0;
const SCORPION: &str = super::couple_rewards::REWARDS[1].0;
pub(super) const TRAVELLER: &str = xlqy3_shared::tr!(r"task\特殊任务\循环\行者之路奖励.txt");
/// The `EndIf` that swallowed the payment, and the payment.
pub(super) const TRAVELLER_LINE: (u32, i64) = (40, 860);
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

        self.server_scripts
            .iter_mut()
            .find(|script| script.id == ENHANCE_PACK_SCRIPT)
            .ok_or_else(|| anyhow!("missing {ENHANCE_PACK_SCRIPT}"))?
            .instructions
            .iter_mut()
            .find(|line| line.op == "if" && line.left.name == "Num" && line.right.value == 38)
            .ok_or_else(|| anyhow!("{ENHANCE_PACK_SCRIPT} has no room check"))?
            .right
            .value = 37;
        for (id, line, sides) in LOST_IFS {
            self.put_in_the_condition(id, line, sides)?;
        }
        for repair in WRONG_NUMBERS {
            self.look_at_the_right_number(repair)?;
        }
        self.take_what_the_dragon_king_asks_for()?;
        self.let_the_surprise_read_its_own_log()?;
        self.ask_for_the_level_of_the_staff()?;
        for (id, line) in RUN_TOGETHER {
            self.end_the_gift(id, line)?;
        }
        self.end_the_branches_of_the_loot()?;
        self.pay_the_traveller()
    }

    fn pay_the_traveller(&mut self) -> Result<()> {
        let (number, money) = TRAVELLER_LINE;
        let script = self
            .server_scripts
            .iter_mut()
            .find(|script| script.id == TRAVELLER)
            .ok_or_else(|| anyhow!("missing {TRAVELLER}"))?;
        let end = script
            .instructions
            .iter()
            .position(|line| line.source_line == number)
            .ok_or_else(|| anyhow!("{TRAVELLER} has no line {number}"))?;
        let statement = format!("GiveGold({money})");
        ensure!(
            script.instructions[end].op == "end_if"
                && script.instructions[end].raw.ends_with(&statement)
                && script.label_indices.is_empty()
                && script.procedure_indices.values().all(|at| *at < end),
            "{TRAVELLER} changed; review the payment on line {number}"
        );
        // The experience two lines above is a call with one number, too.
        let mut pay = script.instructions[..end]
            .iter()
            .rfind(|line| line.host_name == "AddExp")
            .ok_or_else(|| anyhow!("{TRAVELLER} pays no experience"))?
            .clone();
        pay.source_line = number;
        pay.host_name = "GiveGold".into();
        pay.raw = statement;
        pay.arguments[0].raw = money.to_string();
        pay.arguments[0].value = money.into();
        script.instructions.insert(end + 1, pay);
        *script.operation_counts.entry("host_call".into()).or_insert(0) += 1;
        Ok(())
    }

    fn look_at_the_right_number(
        &mut self,
        (id, number, wrong, right): (&str, u32, &str, &str),
    ) -> Result<()> {
        let script = (self.server_scripts.iter_mut())
            .chain(&mut self.client_scripts)
            .find(|script| script.id == id)
            .ok_or_else(|| anyhow!("missing {id}"))?;
        let check = script
            .instructions
            .iter()
            .position(|line| line.op == "if" && line.source_line == number)
            .ok_or_else(|| anyhow!("{id} has no check at line {number}"))?;
        let counted = script.instructions[..check]
            .iter()
            .any(|line| line.host_name == "GetItem" && line.raw.contains(&format!("${right}")));
        let check = &mut script.instructions[check];
        ensure!(
            counted && check.left.name == wrong && check.operator.normalized == "<",
            "{id} changed; review the check at line {number}"
        );
        check.left.name = right.into();
        check.left.raw = format!("${right}");
        check.raw = check
            .raw
            .replace(&format!("${wrong}"), &format!("${right}"));
        Ok(())
    }

    fn take_what_the_dragon_king_asks_for(&mut self) -> Result<()> {
        let (asked, taken) = (xlqy3_shared::tr!("土灵石"), xlqy3_shared::tr!("盐石"));
        let script = (self.server_scripts.iter_mut())
            .find(|script| script.id == FILIAL)
            .ok_or_else(|| anyhow!("missing {FILIAL}"))?;
        let at = script
            .instructions
            .iter()
            .position(|line| line.source_line == DRAGON_KING_TAKES)
            .ok_or_else(|| anyhow!("{FILIAL} has no line {DRAGON_KING_TAKES}"))?;
        let names = [at - 4, at].map(|at| {
            let line = &script.instructions[at];
            let name = line.arguments.first().and_then(|name| name.string());
            (line.host_name.as_str(), name)
        });
        ensure!(
            names == [("GetItem", Some(asked)), ("TakeItem", Some(taken))],
            "{FILIAL} changed; review what is taken at line {DRAGON_KING_TAKES}"
        );
        let asks = script.instructions[at - 4].arguments[0].clone();
        let takes = &mut script.instructions[at];
        takes.arguments[0] = asks;
        takes.raw = takes.raw.replace(taken, asked);
        Ok(())
    }

    fn let_the_surprise_read_its_own_log(&mut self) -> Result<()> {
        let script = (self.server_scripts.iter_mut())
            .find(|script| script.id == SURPRISE)
            .ok_or_else(|| anyhow!("missing {SURPRISE}"))?;
        let asks = script
            .instructions
            .iter()
            .position(|line| line.host_name == "GetTaskLog")
            .ok_or_else(|| anyhow!("{SURPRISE} reads no log"))?;
        let check = script.instructions.get(asks + 1);
        ensure!(
            check.is_some_and(|line| line.op == "if" && line.left.name == SURPRISE_LOG),
            "{SURPRISE} changed; review its check"
        );
        let asks = &mut script.instructions[asks];
        let log = asks.arguments.first_mut();
        let log = log.ok_or_else(|| anyhow!("{SURPRISE} names no log"))?;
        ensure!(
            log.name.strip_suffix('\u{ff09}') == Some(SURPRISE_LOG),
            "{SURPRISE} changed; it reads {}",
            log.name
        );
        log.name = SURPRISE_LOG.into();
        log.raw = format!("${SURPRISE_LOG}");
        asks.raw = asks.raw.replace('\u{ff09}', ")");
        Ok(())
    }

    fn ask_for_the_level_of_the_staff(&mut self) -> Result<()> {
        let script = (self.server_scripts.iter_mut())
            .find(|script| script.id == STAFF)
            .ok_or_else(|| anyhow!("missing {STAFF}"))?;
        let at = script
            .instructions
            .iter()
            .position(|line| line.host_name == "GetLevel")
            .ok_or_else(|| anyhow!("{STAFF} asks for no level"))?;
        let level = script.instructions[at].arguments[0].clone();
        let check = (script.instructions.get_mut(at + 1))
            .filter(|line| line.op == "if" && line.raw.ends_with("($ << 16)"))
            .ok_or_else(|| anyhow!("{STAFF} changed; review its level"))?;
        check.raw = check.raw.replacen('$', &level.raw, 1);
        check.left.kind = level.kind;
        check.left.name = level.name;
        check.left.raw = level.raw;
        check.operator.normalized = "<".into();
        check.right.kind = "integer".into();
        check.right.value = 16;
        Ok(())
    }

    fn end_the_gift(&mut self, id: &str, number: u32) -> Result<()> {
        const BEHIND: &str = "SetItemDate(0";
        let gift = (self.server_scripts.iter_mut())
            .find(|script| script.id == id)
            .ok_or_else(|| anyhow!("missing {id}"))?
            .instructions
            .iter_mut()
            .find(|line| line.source_line == number)
            .ok_or_else(|| anyhow!("{id} has no line {number}"))?;
        ensure!(
            gift.host_name == "GiveItem"
                && gift.arguments.len() == 3
                && gift.arguments[2].kind == "raw"
                && gift.arguments[2].raw.starts_with("1)")
                && gift.arguments[2].raw.ends_with(BEHIND),
            "{id} changed; review the gift at line {number}"
        );
        let one = IrArgument {
            kind: "integer".into(),
            raw: "1".into(),
            value: 1.into(),
            ..IrArgument::default()
        };
        gift.arguments[2] = one;
        if let Some(at) = gift.raw.find(BEHIND) {
            gift.raw.truncate(at);
        }
        Ok(())
    }

    fn end_the_branches_of_the_loot(&mut self) -> Result<()> {
        let script = self
            .server_scripts
            .iter_mut()
            .find(|script| script.id == LOOT)
            .ok_or_else(|| anyhow!("missing {LOOT}"))?;
        let mut end = script
            .instructions
            .iter()
            .find(|line| line.op == "end_if")
            .ok_or_else(|| anyhow!("{LOOT} has no EndIf"))?
            .clone();
        for number in LOST_END_IFS {
            let last = script
                .instructions
                .iter()
                .position(|line| line.source_line == number)
                .ok_or_else(|| anyhow!("{LOOT} has no line {number}"))?;
            let shape: Vec<_> = (script.instructions[last - 2..].iter().take(4))
                .map(|line| (line.op.as_str(), line.host_name.as_str()))
                .collect();
            ensure!(
                shape
                    == [
                        ("if", ""),
                        ("host_call", "AddMapNpcPos"),
                        ("host_call", "SendMsgToWorld"),
                        ("if", ""),
                    ]
                    && script.label_indices.is_empty()
                    && script.procedure_indices.values().all(|at| *at < last),
                "{LOOT} changed; review the branch that ends at line {number}"
            );
            end.source_line = number;
            script.instructions.insert(last + 1, end.clone());
            *script.operation_counts.entry("end_if".into()).or_insert(0) += 1;
        }
        Ok(())
    }

    fn put_in_the_condition(&mut self, id: &str, line: u32, sides: i64) -> Result<()> {
        let script = self
            .server_scripts
            .iter_mut()
            .find(|script| script.id == id)
            .ok_or_else(|| anyhow!("missing {id}"))?;
        let draw = script
            .instructions
            .iter()
            .position(|other| other.source_line == line)
            .ok_or_else(|| anyhow!("{id} has no line {line}"))?;
        let shape: Vec<_> = (script.instructions[draw..].iter().take(4))
            .map(|line| (line.op.as_str(), line.host_name.as_str()))
            .collect();
        ensure!(
            shape
                == [
                    ("host_call", "Random"),
                    ("host_call", "GiveItem"),
                    ("return", ""),
                    ("end_if", ""),
                ]
                && script.instructions[draw].arguments[1].integer() == Some(sides)
                && script.label_indices.is_empty()
                && script.procedure_indices.values().all(|at| *at < draw),
            "{id} changed; review the draw at line {line}"
        );
        // Every other draw of the procedure has this very line.
        let mut condition = script.instructions[..draw]
            .iter()
            .rfind(|line| {
                line.op == "if"
                    && line.left.name == "R"
                    && line.operator.normalized == "=="
                    && line.right.value == 1
            })
            .ok_or_else(|| anyhow!("{id} has no other draw"))?
            .clone();
        condition.source_line = line;
        script.instructions.insert(draw + 1, condition);
        *script.operation_counts.entry("if".into()).or_insert(0) += 1;
        Ok(())
    }
}
