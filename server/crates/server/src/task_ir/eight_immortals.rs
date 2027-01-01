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

use super::{HostControl, IrInstruction, PlayerTaskHost, SourceVarList, TaskWorldAction};
use crate::{quest_ring, task_state};
use anyhow::{anyhow, Result};
use xlqy3_shared::models::{Inventory, PlayerState};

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

#[cfg(test)]
pub(super) fn is_call(instruction: &IrInstruction, host: &str) -> bool {
    instruction.op == "host_call" && instruction.host_name == host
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
            self.world_actions.push(TaskWorldAction::celebration(
                xlqy3_shared::tr!(
                    "恭喜『{}』完成八仙任务，得到{}条词条的{}！",
                    self.player.name,
                    lines,
                    name
                ),
            ));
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
