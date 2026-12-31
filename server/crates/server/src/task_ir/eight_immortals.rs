//! The 八仙 quest can be done once a week, and its ring is rolled
//! (`crate::quest_ring`, `docs/design/baxian-ring.md`).
//!
//! In the source scripts a finished quest stays finished, and the people who
//! gave a spirit give it again for ever to whoever has none. Changed when the
//! scripts are read:
//!
//! - 启缘使者 offers the quest again in a new week. Accepting forgets the
//!   round before: its logs, its variables and the task items left of it.
//! - The spirits count only if this round found them, and nobody replaces one
//!   after the hand-in.
//! - Experience, money and fame come with the first ring only.
//! - Whoever finished the quest once has finished it, also while it is at it
//!   again: 妙善 and 百草堂 ask for that.

use super::{
    HostControl, IrArgument, IrInstruction, IrOperand, IrOperator, IrScript, PlayerTaskHost,
    SourceVarList, TaskIrCatalogue, TaskWorldAction,
};
use crate::{quest_ring, task_state};
use anyhow::{anyhow, ensure, Result};
use xlqy3_shared::models::{Inventory, PlayerState};

const ENVOY: &str = xlqy3_shared::tr!(r"talk\杭州城\启缘使者.txt");
const ENVOY_SHA256: &str = "adfc810a5cec2b82739a9f8b11833e6d6ccd0e55aa1b7e1f8e059f2553e4ecd8";
const REWARD: &str = xlqy3_shared::tr!(r"task\杭州城\启缘使者的奖励.txt");
const REWARD_SHA256: &str = "f254579aad7963493abbe2fa9fb5c4e56e682d4f0cabeff9d7d1f697e0e2dd74";
const MIAO_SHAN: &str = xlqy3_shared::tr!(r"talk\天台山\妙善.txt");

pub(crate) const QUEST: &str = xlqy3_shared::tr!("【八仙】八仙元神");
/// 0: not begun, 1: at it, 2 and more: finished.
const STAGE: &str = xlqy3_shared::tr!("八仙元神");
/// [`STAGE`] of a talk, never saved: the ring of this week is given.
const NEXT_WEEK: i64 = 3;
/// What [`HAND_IN`] answers.
const ANSWER: &str = xlqy3_shared::tr!("八仙交任务");
const FIRST_TIME: i64 = 2;

pub(super) const WHICH_WEEK: &str = "EightImmortalsWeek";
pub(super) const BEGIN: &str = "BeginEightImmortals";
pub(super) const HAND_IN: &str = "HandInEightImmortals";
pub(super) const GIVE_RING: &str = "GiveEightImmortalsRing";
pub(super) const REPLACE: &str = "ReplaceEightImmortalsSpirit";
pub(super) const EVER_DONE: &str = "EverDoneEightImmortals";

/// Each spirit, and the log that says that it was found, with its value then.
pub(crate) const SPIRITS: [(&str, &str, i32); 8] = [
    (
        xlqy3_shared::tr!("铁拐李元神"),
        xlqy3_shared::tr!("【八仙】罪魁木魈"),
        2,
    ),
    (
        xlqy3_shared::tr!("汉钟离元神"),
        xlqy3_shared::tr!("【八仙】断水流"),
        3,
    ),
    (
        xlqy3_shared::tr!("张果老元神"),
        xlqy3_shared::tr!("【八仙】古岩精"),
        1,
    ),
    (
        xlqy3_shared::tr!("吕洞宾元神"),
        xlqy3_shared::tr!("【八仙】洞宾指剑"),
        2,
    ),
    (
        xlqy3_shared::tr!("何仙姑元神"),
        xlqy3_shared::tr!("【八仙】贪婪的叛僧"),
        1,
    ),
    (
        xlqy3_shared::tr!("蓝采和元神"),
        xlqy3_shared::tr!("【八仙】采和归元"),
        2,
    ),
    (
        xlqy3_shared::tr!("韩湘子元神"),
        xlqy3_shared::tr!("【八仙】杀死猪精"),
        1,
    ),
    (
        xlqy3_shared::tr!("曹国舅元神"),
        xlqy3_shared::tr!("【八仙】回复尚书"),
        1,
    ),
];

/// Everything else of the kind 任务物品 that the quest asks for.
const TASK_ITEMS: [&str; 19] = [
    xlqy3_shared::tr!("莫再提的信物"),
    xlqy3_shared::tr!("木魈头颅"),
    xlqy3_shared::tr!("五香扇"),
    xlqy3_shared::tr!("云锦"),
    xlqy3_shared::tr!("杜木"),
    xlqy3_shared::tr!("秦墨"),
    xlqy3_shared::tr!("红烛"),
    xlqy3_shared::tr!("火剑"),
    xlqy3_shared::tr!("被禁锢的元神"),
    xlqy3_shared::tr!("炙热的金钥匙"),
    xlqy3_shared::tr!("龙蜒草"),
    xlqy3_shared::tr!("鹿肉精华"),
    xlqy3_shared::tr!("上等紫檀木"),
    xlqy3_shared::tr!("大凶徒头颅"),
    xlqy3_shared::tr!("二凶徒头颅"),
    xlqy3_shared::tr!("三凶徒头颅"),
    xlqy3_shared::tr!("四凶徒头颅"),
    xlqy3_shared::tr!("千年人参"),
    xlqy3_shared::tr!("千年雪莲"),
];

/// The logs and the variables that `删除任务\【八仙】八仙元神.txt` clears.
const LOGS: [&str; 21] = [
    QUEST,
    xlqy3_shared::tr!("【八仙】寻找蓝迦"),
    xlqy3_shared::tr!("【八仙】罪魁木魈"),
    xlqy3_shared::tr!("【八仙】手足情深"),
    xlqy3_shared::tr!("【八仙】寻找钟兴"),
    xlqy3_shared::tr!("【八仙】断水流"),
    xlqy3_shared::tr!("【八仙】杀死猪精"),
    xlqy3_shared::tr!("【八仙】拜访无师通"),
    xlqy3_shared::tr!("【八仙】无师自通"),
    xlqy3_shared::tr!("【八仙】白牡丹"),
    xlqy3_shared::tr!("【八仙】洞宾指剑"),
    xlqy3_shared::tr!("【八仙】尚书大人"),
    xlqy3_shared::tr!("【八仙】缉捕凶徒"),
    xlqy3_shared::tr!("【八仙】帮助赵大妈"),
    xlqy3_shared::tr!("【八仙】回复尚书"),
    xlqy3_shared::tr!("【八仙】金仆一"),
    xlqy3_shared::tr!("【八仙】采和归元"),
    xlqy3_shared::tr!("【八仙】少林叛僧"),
    xlqy3_shared::tr!("【八仙】贪婪的叛僧"),
    xlqy3_shared::tr!("【八仙】古岩精"),
    xlqy3_shared::tr!("手足情深化干戈"),
];
const VARIABLES: [&str; 10] = [
    STAGE,
    xlqy3_shared::tr!("手足情深"),
    xlqy3_shared::tr!("为蓝迦报仇"),
    xlqy3_shared::tr!("无师自通"),
    xlqy3_shared::tr!("采和归元"),
    xlqy3_shared::tr!("钟离后人"),
    xlqy3_shared::tr!("洞宾指剑"),
    xlqy3_shared::tr!("刑部尚书"),
    xlqy3_shared::tr!("少林叛僧"),
    xlqy3_shared::tr!("杀古岩精"),
];
/// He fights whoever asks him, once a round.
const DUELLIST: &str = xlqy3_shared::tr!("钟兴");

fn blank_instruction(op: &str, line: u32, raw: String) -> IrInstruction {
    IrInstruction {
        op: op.into(),
        source_line: line,
        raw,
        source_vm_reachable: true,
        id: String::new(),
        name: String::new(),
        target: IrOperand::default(),
        value: IrOperand::default(),
        left: IrOperand::default(),
        right: IrOperand::default(),
        operator: IrOperator::default(),
        host_name: String::new(),
        arguments: Vec::new(),
        portrait: String::new(),
        speaker: String::new(),
        text: String::new(),
        choices: Vec::new(),
        target_runtime: String::new(),
        normalized_target: String::new(),
        resolution: String::new(),
        resolved_sources: Vec::new(),
        token: String::new(),
        reason: String::new(),
        jump_target: None,
    }
}

pub(super) fn use_item_zero(line: u32) -> Result<IrInstruction> {
    let mut ins = blank_instruction("host_call", line, "UseItem(0)".into());
    ins.host_name = "UseItem".into();
    ins.arguments = vec![IrArgument {
        kind: "integer".into(),
        raw: "0".into(),
        name: String::new(),
        value: 0i64.into(),
    }];
    Ok(ins)
}

pub(super) fn send_msg(line: u32, text: &str) -> Result<IrInstruction> {
    let mut ins = blank_instruction("host_call", line, format!("SendMsgToSpc(\"{text}\")"));
    ins.host_name = "SendMsgToSpc".into();
    ins.arguments = vec![IrArgument {
        kind: "string".into(),
        raw: format!("\"{text}\""),
        name: String::new(),
        value: text.into(),
    }];
    Ok(ins)
}

pub(super) fn call(host: &str, line: u32) -> Result<IrInstruction> {
    let mut ins = blank_instruction("host_call", line, format!("{host}()"));
    ins.host_name = host.into();
    Ok(ins)
}

/// `If($variable == value)`, `body`, `EndIf`.
pub(super) fn when(
    variable: &str,
    value: i64,
    line: u32,
    body: Vec<IrInstruction>,
) -> Result<Vec<IrInstruction>> {
    let mut head = blank_instruction("if", line, format!("If(${variable} == {value})"));
    head.left = IrOperand {
        kind: "variable".into(),
        name: variable.into(),
        value: 0,
        raw: format!("${variable}"),
    };
    head.operator = IrOperator {
        normalized: "==".into(),
    };
    head.right = IrOperand {
        kind: "integer".into(),
        name: String::new(),
        value,
        raw: value.to_string(),
    };
    let end = blank_instruction("end_if", line, "EndIf".into());
    Ok(std::iter::once(head).chain(body).chain([end]).collect())
}

pub(super) fn stop(line: u32) -> Result<IrInstruction> {
    Ok(blank_instruction("return", line, "Return".into()))
}

pub(super) fn is_call(instruction: &IrInstruction, host: &str) -> bool {
    instruction.op == "host_call" && instruction.host_name == host
}

/// The one place where `script` has an instruction that is `wanted`.
pub(super) fn place(script: &IrScript, wanted: impl Fn(&IrInstruction) -> bool) -> Result<usize> {
    let mut found = (0..script.instructions.len()).filter(|at| wanted(&script.instructions[*at]));
    let at = found
        .next()
        .ok_or_else(|| anyhow!("{} misses a line", script.id))?;
    ensure!(found.next().is_none(), "{} has a line twice", script.id);
    Ok(at)
}

/// Put `ours` in the place of the instructions `at`. No procedure and no
/// label begins behind them, so all of those keep their places.
fn put(script: &mut IrScript, at: std::ops::Range<usize>, ours: Vec<IrInstruction>) -> Result<()> {
    let places = script
        .procedure_indices
        .values()
        .chain(script.label_indices.values());
    ensure!(
        places.max().is_none_or(|last| *last < at.start),
        "{} has a procedure behind the changed lines",
        script.id
    );
    script.instructions.splice(at, ours);
    let mut counts = std::collections::HashMap::new();
    for instruction in &script.instructions {
        *counts.entry(instruction.op.clone()).or_insert(0) += 1;
    }
    script.operation_counts = counts;
    Ok(())
}

pub(super) fn find<'a>(scripts: &'a mut [IrScript], id: &str) -> Result<&'a mut IrScript> {
    scripts
        .iter_mut()
        .find(|script| script.id == id)
        .ok_or_else(|| anyhow!("missing {id}"))
}

impl TaskIrCatalogue {
    pub(super) fn install_weekly_eight_immortals(&mut self) -> Result<()> {
        self.install_the_offer()?;
        self.install_the_hand_in()?;
        self.install_sealed_spirit_guard()?;
        for (spirit, ..) in SPIRITS {
            let id = format!(r"{}{spirit}.txt", xlqy3_shared::tr!(r"task\杭州城\补"));
            let script = find(&mut self.server_scripts, &id)?;
            let at = place(script, |line| is_call(line, "GiveItem"))?;
            script.instructions[at].host_name = REPLACE.into();
        }
        let script = find(&mut self.client_scripts, MIAO_SHAN)?;
        let at = place(script, |line| line.op == "if" && line.left.name == STAGE)?;
        let line = script.instructions[at].source_line;
        put(script, at..at, vec![call(EVER_DONE, line)?])
    }

    fn install_sealed_spirit_guard(&mut self) -> Result<()> {
        const SEALED_SPIRIT_SCRIPT: &str = r"task\物品\被禁锢的元神.txt";
        const SEALED_SPIRIT_SHA256: &str =
            "5e7ea185084ae3b42d335f56a1e0397a5f578da72b8505331f425b350ac3f2d0";

        let script = find(&mut self.server_scripts, SEALED_SPIRIT_SCRIPT)?;
        ensure!(
            script.source.sha256 == SEALED_SPIRIT_SHA256,
            "{SEALED_SPIRIT_SCRIPT} source script changed; review the sealed-spirit guard"
        );
        // Patch from back to front so earlier indices stay valid.
        let end_proc = place(script, |line| line.op == "end_proc")?;
        let end_line = script.instructions[end_proc].source_line;
        put(
            script,
            end_proc..end_proc,
            vec![send_msg(
                end_line,
                xlqy3_shared::tr!("已解除禁锢，获得韩湘子元神"),
            )?],
        )?;

        let missing_stone_ret = place(script, |line| line.op == "return" && line.source_line == 8)?;
        put(
            script,
            missing_stone_ret..missing_stone_ret,
            vec![
                use_item_zero(8)?,
                send_msg(
                    8,
                    xlqy3_shared::tr!("背包中需要有黑曜石才能解除元神禁锢"),
                )?,
            ],
        )?;

        let already_done_ret = place(script, |line| line.op == "return" && line.source_line == 4)?;
        put(
            script,
            already_done_ret..already_done_ret,
            vec![
                use_item_zero(4)?,
                send_msg(
                    4,
                    xlqy3_shared::tr!("已经解封过韩湘子元神，无需重复使用"),
                )?,
            ],
        )
    }

    fn install_the_offer(&mut self) -> Result<()> {
        let script = find(&mut self.client_scripts, ENVOY)?;
        ensure!(
            script.source.sha256 == ENVOY_SHA256,
            "{ENVOY} changed; review the weekly quest"
        );
        let stage = |script: &IrScript, value: i64| {
            place(script, |line| {
                line.op == "if" && line.left.name == STAGE && line.right.value == value
            })
        };

        // From the last place to the first, so that none moves.
        let done = stage(script, 2)?;
        let line = script.instructions[done].source_line;
        let mut later = script.instructions[done + 1].clone();
        ensure!(later.op == "dialogue", "{ENVOY} says no thanks");
        later.id = "eight-immortals-next-week".into();
        later.text = xlqy3_shared::tr!(
            "这个星期多亏了你！八仙的元神每到星期一又会散落人间，到时候还请少侠再来帮忙。"
        )
        .into();
        put(
            script,
            done..done,
            when(STAGE, NEXT_WEEK, line, vec![later, stop(line)?])?,
        )?;

        let accept = place(script, |line| is_call(line, "SetTaskVar"))?;
        let line = script.instructions[accept].source_line;
        put(script, accept..accept, vec![call(BEGIN, line)?])?;

        let offer = stage(script, 0)?;
        let line = script.instructions[offer].source_line;
        put(script, offer..offer, vec![call(WHICH_WEEK, line)?])
    }

    fn install_the_hand_in(&mut self) -> Result<()> {
        let script = find(&mut self.server_scripts, REWARD)?;
        ensure!(
            script.source.sha256 == REWARD_SHA256,
            "{REWARD} changed; review the weekly quest"
        );

        // The announcement goes with the first time.
        let news = place(script, |line| is_call(line, "SendMsgToWorld"))?;
        let announcement = script.instructions[news].clone();
        put(script, news..news + 1, Vec::new())?;

        // One of two rings, by gender.
        let ring = place(script, |line| is_call(line, "GetSex"))?;
        let after = place(script, |line| is_call(line, "SetTaskLog"))?;
        let line = script.instructions[ring].source_line;
        put(script, ring..after, vec![call(GIVE_RING, line)?])?;

        let gold = place(script, |line| is_call(line, "GiveGold"))?;
        let ring = place(script, |line| is_call(line, GIVE_RING))?;
        let line = script.instructions[gold].source_line;
        let mut once = script.instructions[gold..ring].to_vec();
        let hosts: Vec<_> = once.iter().map(|line| line.host_name.as_str()).collect();
        ensure!(
            hosts == ["GiveGold", "AddExp", "AddFame"],
            "{REWARD} gives {hosts:?}"
        );
        once.push(announcement);
        put(script, gold..ring, when(ANSWER, FIRST_TIME, line, once)?)?;

        let take = script
            .instructions
            .iter()
            .position(|line| is_call(line, "TakeItem"))
            .ok_or_else(|| anyhow!("{REWARD} takes nothing"))?;
        let line = script.instructions[take].source_line;
        let mut ask = vec![call(HAND_IN, line)?];
        ask.extend(when(ANSWER, 0, line, vec![stop(line)?])?);
        put(script, take..take, ask)
    }
}

/// Take every item called one of `names`, wherever `inventory` keeps it.
/// Returns whether there was one.
fn take_all(inventory: &mut Inventory, names: &[&str]) -> bool {
    let named = |name: &str| names.contains(&name);
    let mut gone = Vec::new();
    for slots in [
        &mut inventory.bag,
        &mut inventory.quick,
        &mut inventory.craft,
        &mut inventory.store,
    ] {
        if !slots.iter().flatten().any(|item| named(&item.name)) {
            continue;
        }
        for slot in slots.iter_mut() {
            if slot.as_ref().is_some_and(|item| named(&item.name)) {
                gone.extend(slot.take().map(|item| item.source_instance_id));
            }
        }
    }
    let mut any = !gone.is_empty();
    for id in gone {
        inventory.note_source_item_removed(id);
    }
    if inventory
        .cursor
        .as_ref()
        .is_some_and(|item| named(&item.name))
    {
        inventory.cursor = None;
        any = true;
    }
    if inventory
        .pending_pick_items
        .iter()
        .any(|item| named(&item.name))
    {
        inventory
            .pending_pick_items
            .retain(|item| !named(&item.name));
        any = true;
    }
    any
}

fn finished(player: &PlayerState) -> bool {
    task_state::source_log(player, QUEST) >= 1
}

impl PlayerTaskHost<'_> {
    pub(super) fn quest_day(&self) -> i32 {
        crate::inventory::day_number(self.source_now().date_naive())
    }

    fn ring_rules(&self) -> Result<&quest_ring::QuestRingRules> {
        self.online_players
            .map(|online| &*online.quest_ring)
            .ok_or_else(|| anyhow!("the quest of the immortals needs the world"))
    }

    /// What 启缘使者 has for this character: the quest, or thanks.
    fn which_week(&mut self, variables: &mut SourceVarList) -> Result<()> {
        let again = self.ring_rules()?.weekly;
        let stage = if quest_ring::had_this_week(self.player, self.quest_day()) {
            if again {
                NEXT_WEEK
            } else {
                2
            }
        } else if finished(self.player) && again {
            0
        } else {
            return Ok(());
        };
        variables.insert(STAGE.into(), stage);
        Ok(())
    }

    /// A round begins: nothing of an earlier one counts.
    fn begin_eight_immortals(&mut self, variables: &mut SourceVarList) -> Result<()> {
        if finished(self.player) {
            quest_ring::note_older_completion(self.player)?;
            let before = self.player.task_state.source_log_order.clone();
            for log in LOGS {
                task_state::delete_source_log(self.player, log)?;
            }
            for variable in VARIABLES {
                task_state::set_source_var(self.player, variable, 0)?;
                variables.insert(variable.into(), 0);
            }
            crate::task_objectives::delete_kill_count(self.player, DUELLIST)?;
            variables.insert(DUELLIST.into(), 0);
            task_state::finalize_source_reset(self.player, QUEST, &before)?;
            self.effects.inventory_changed |= take_all(&mut self.player.inventory, &TASK_ITEMS);
        }
        let old: Vec<_> = self.spirits_not_found().collect();
        self.effects.inventory_changed |= take_all(&mut self.player.inventory, &old);
        self.mutated = true;
        Ok(())
    }

    /// The spirits that this round has not found.
    fn spirits_not_found(&self) -> impl Iterator<Item = &'static str> + '_ {
        SPIRITS
            .iter()
            .filter(|(_, log, found)| task_state::source_log(self.player, log) < *found)
            .map(|(spirit, ..)| *spirit)
    }

    /// Whether the eight spirits, which are in the bag, are taken: 0 no,
    /// 1 yes, 2 yes and it is the first time.
    fn hand_in(&mut self, variables: &mut SourceVarList) -> Result<()> {
        let refusal = if quest_ring::had_this_week(self.player, self.quest_day()) {
            Some(xlqy3_shared::tr!("这个星期已经领过八仙任务的戒指了，下星期一再来").to_string())
        } else if let Some(spirit) = self.spirits_not_found().next() {
            Some(xlqy3_shared::tr!("{}不是这一次找到的，请重新去找", spirit))
        } else if !self.ring_fits()? {
            Some(xlqy3_shared::tr!("普通背包已满，请先腾出一格再来交任务").to_string())
        } else {
            None
        };
        let first = quest_ring::times(self.player) == 0;
        variables.insert(
            ANSWER.into(),
            match refusal {
                Some(_) => 0,
                None if first => FIRST_TIME,
                None => 1,
            },
        );
        self.effects.system_messages.extend(refusal);
        Ok(())
    }

    /// Whether the bag has room for a ring once the spirits are gone.
    fn ring_fits(&self) -> Result<bool> {
        let items = self
            .items
            .ok_or_else(|| anyhow!("{HAND_IN} needs the item catalogue"))?;
        let mut bag = self.player.inventory.clone();
        for (spirit, ..) in SPIRITS {
            let one = bag
                .bag
                .iter_mut()
                .find(|slot| slot.as_ref().is_some_and(|item| item.name == spirit));
            if let Some(slot) = one {
                let item = slot.as_mut().expect("a spirit is in the slot");
                item.quantity -= 1;
                if item.quantity == 0 {
                    *slot = None;
                }
            }
        }
        let ring = self
            .ring_rules()?
            .ring(items, self.player, &mut rand::thread_rng())?;
        Ok(crate::inventory::receive_source_item_to_bag(&mut bag, items, ring).is_ok())
    }

    fn give_ring(&mut self) -> Result<()> {
        let items = self
            .items
            .ok_or_else(|| anyhow!("{GIVE_RING} needs the item catalogue"))?;
        let rules = self.ring_rules()?;
        let ring = rules.ring(items, self.player, &mut rand::thread_rng())?;
        let most = rules.most_lines();
        let name = ring.name.clone();
        let lines = ring.innate_affixes.len();
        let gold = ring
            .innate_affixes
            .iter()
            .filter(|line| line.is_gold)
            .count();
        self.receive_script_reward_item(items, ring, GIVE_RING)?;
        quest_ring::note(self.player, self.quest_day())?;
        self.effects.system_messages.push(xlqy3_shared::tr!(
            "得到{}：{}条词条，其中{}条金词条。这枚戒指可以交易",
            name,
            lines,
            gold
        ));
        if lines == most {
            self.world_actions.push(TaskWorldAction::WorldMessage {
                text: xlqy3_shared::tr!(
                    "恭喜『{}』完成八仙任务，得到{}条词条的{}！",
                    self.player.name,
                    lines,
                    name
                ),
            });
        }
        self.mutated = true;
        self.effects.inventory_changed = true;
        Ok(())
    }

    /// The calls that [`TaskIrCatalogue::install_weekly_eight_immortals`]
    /// puts into the scripts.
    pub(super) fn eight_immortals(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
            WHICH_WEEK => self.which_week(variables)?,
            BEGIN => self.begin_eight_immortals(variables)?,
            HAND_IN => self.hand_in(variables)?,
            GIVE_RING => self.give_ring()?,
            EVER_DONE => {
                if quest_ring::times(self.player) > 0 {
                    variables.insert(STAGE.into(), 2);
                }
            }
            // The quest is over: nobody needs a spirit any more.
            _ if finished(self.player) => (),
            _ => {
                let mut give = instruction.clone();
                give.host_name = "GiveItem".into();
                return super::TaskIrHost::invoke(self, &give, variables);
            }
        }
        Ok(HostControl::Continue)
    }
}
