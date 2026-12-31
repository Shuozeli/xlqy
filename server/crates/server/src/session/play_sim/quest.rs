//! The whole 八仙 quest, the way a player goes through it: he flies from one
//! person to the next, pays the coachman and the boatman, walks through the
//! gates between the maps, buys what the shops have, kills for the rest and
//! talks to everybody. Everything is a command of a client.
//!
//! Between two rounds the last ring is dated a week back, he rests an hour and
//! gets the things that he brings along anew; nothing else is arranged.
#![cfg(test)]

use super::hand::{within, Hand};
use super::player::Sim;
use super::Play;
use anyhow::{bail, ensure, Context, Result};
use std::collections::HashMap;
use std::fmt::Write;
use xlqy3_shared::models::{C2sMsg, ItemContainer, ItemSlot, S2cMsg};

const HOME: &str = "杭州城";
/// Inside the talk rectangle of the source client.
const TALK: (i32, i32) = (190, 90);
/// He gives up on one thing after so long.
const PATIENCE_SECONDS: u32 = 45 * 60;
/// Reading a page and pressing the button.
const READ_MS: u64 = 700;

enum Step {
    Talk(&'static str, &'static str),
    /// Kill these on that map until the bag has so many of the item.
    Kill(&'static str, &'static [&'static str], &'static str, u32),
    Buy(&'static str, &'static str, u16),
    /// He fights whoever has just asked for it.
    Duel(&'static str),
    Use(&'static str),
}
use Step::{Buy, Duel, Kill, Talk, Use};

const ROUND: &[Step] = &[
    Talk(HOME, "启缘使者"),
    // 铁拐李
    Talk(HOME, "莫再提"),
    Talk(HOME, "莫再讲"),
    Talk(HOME, "莫再提"),
    Talk(HOME, "金仆一"),
    Talk(HOME, "莫再提"),
    Talk(HOME, "莫再讲"),
    Talk(HOME, "莫再提"),
    Talk("武夷山", "蓝迦"),
    Kill("武夷山", &["木魈"], "木魈头颅", 1),
    Talk("武夷山", "蓝迦"),
    // 汉钟离 begins, 无师通 names the other five.
    Talk(HOME, "钟兴"),
    Duel("钟兴"),
    Talk(HOME, "钟兴"),
    Talk(HOME, "钟兴"),
    Talk(HOME, "断水流"),
    Buy("丝线商人", "天蚕丝", 10),
    Buy("头饰店老板", "玉莲钗", 1),
    Buy("护腕商人", "铁仙护腕", 1),
    Buy("杂货铺掌柜", "鸡蛋", 15),
    Buy("杂货铺掌柜", "灵符", 10),
    Talk("天目山", "无师通"),
    Kill("太湖", &["猪精"], "被禁锢的元神", 1),
    Use("被禁锢的元神"),
    Talk("天目山", "无师通"),
    // The errands of the five.
    Talk(HOME, "白牡丹"),
    Talk(HOME, "李长生"),
    Talk(HOME, "少林叛僧"),
    Talk(HOME, "刑部尚书"),
    Talk(HOME, "金仆一"),
    Talk(HOME, "无名道士"),
    Talk(HOME, "金仆一"),
    Kill("天目山", &["独角仙"], "龙蜒草", 5),
    Kill("雁荡山", &["驯鹿"], "鹿肉精华", 5),
    Kill("奇石洞", &["山妖"], "云锦", 10),
    Kill("奇石洞", &["山妖"], "杜木", 10),
    Kill("奇石洞", &["山妖"], "秦墨", 10),
    Kill("奇石洞", &["山妖"], "红烛", 10),
    Kill("奇石洞", &["石藤怪"], "上等紫檀木", 20),
    Kill("奇石洞", &["石藤怪"], "火剑", 1),
    Kill("奇石洞", &["古岩精"], "炙热的金钥匙", 1),
    Talk("奇石洞", "古岩精的宝箱"),
    Kill("奇石洞", &["大凶徒"], "大凶徒头颅", 1),
    Kill("奇石洞", &["二凶徒"], "二凶徒头颅", 1),
    Kill("奇石洞", &["三凶徒"], "三凶徒头颅", 1),
    Kill("奇石洞", &["四凶徒"], "四凶徒头颅", 1),
    Talk(HOME, "刑部尚书"),
    Talk(HOME, "赵大妈"),
    Talk(HOME, "断水流"),
    Talk(HOME, "断水流"),
    Talk(HOME, "少林叛僧"),
    Talk(HOME, "白牡丹"),
    Kill("奇石洞", &["岩魔"], "千年人参", 1),
    Kill("奇石洞", &["火岩精"], "千年雪莲", 1),
    Talk(HOME, "赵大妈"),
    Talk(HOME, "刑部尚书"),
    Talk(HOME, "启缘使者"),
];

/// How somebody leaves a map.
#[derive(Clone)]
enum Way {
    /// Into the gate.
    Gate((u16, u16)),
    /// To this person, who has this portal.
    Coach(String, String),
}

#[derive(Default)]
pub(super) struct Rounds {
    hero: String,
    /// Seconds of each step, by round.
    seconds: Vec<Vec<u64>>,
    rings: Vec<ItemSlot>,
    experience: Vec<i64>,
}

fn name_of(step: &Step) -> String {
    match step {
        Talk(map, npc) => format!("找{npc}（{map}）"),
        Kill(map, who, item, count) => format!("{map}打{}，得{item}×{count}", who.join("、")),
        Buy(npc, item, count) => format!("{npc}处买{item}×{count}"),
        Duel(npc) => format!("和{npc}过招"),
        Use(item) => format!("使用{item}"),
    }
}

pub(super) fn table(question: &str, done: &[Rounds]) -> String {
    let mut out = format!("## {question}\n\n");
    for one in done {
        let _ = writeln!(
            out,
            "### {}\n\n| 步骤 | 每一轮用时（秒） |\n|---|---|",
            one.hero
        );
        for (index, step) in ROUND.iter().enumerate() {
            let times: Vec<_> = one
                .seconds
                .iter()
                .map(|round| round[index].to_string())
                .collect();
            let _ = writeln!(out, "| {} | {} |", name_of(step), times.join("、"));
        }
        for (round, ring) in one.rings.iter().enumerate() {
            let minutes = one.seconds[round].iter().sum::<u64>() as f64 / 60.0;
            let gold = ring
                .innate_affixes
                .iter()
                .filter(|line| line.is_gold)
                .count();
            let _ = writeln!(
                out,
                "\n第{}轮 {minutes:.0} 分钟：{}，{}条词条（{gold}条金），经验 {:+}",
                round + 1,
                ring.name,
                ring.innate_affixes.len(),
                one.experience[round],
            );
        }
        out.push('\n');
    }
    out
}

impl Sim {
    pub(super) async fn eight_immortals(&mut self, play: &Play, hero: String) -> Result<Rounds> {
        let mut rounds = Rounds {
            hero,
            ..Rounds::default()
        };
        self.by_hand = Some(Hand::default());
        self.hero.player.gold += 100_000;
        for round in 0..play.quest_rounds {
            if round > 0 {
                self.a_week_later()?;
                self.pack(&play.bag).await?;
                self.publish().await;
                // By then the bosses he killed are back, after an hour.
                self.rest().await?;
                for _ in 0..3_700 {
                    self.second().await?;
                }
            }
            let (rings, experience) = (self.rings(), self.hero.player.exp);
            let mut seconds = Vec::new();
            for step in ROUND {
                let began = self.elapsed_ms();
                self.step(step)
                    .await
                    .with_context(|| format!("round {round}: {}", name_of(step)))?;
                seconds.push((self.elapsed_ms() - began) / 1_000);
            }
            rounds.seconds.push(seconds);
            rounds.experience.push(self.hero.player.exp - experience);
            let new = self.rings().into_iter().find(|ring| !rings.contains(ring));
            rounds
                .rings
                .push(new.context("no ring at the end of the round")?);
        }
        Ok(rounds)
    }

    fn rings(&self) -> Vec<ItemSlot> {
        let bag = self.hero.player.inventory.bag.iter().flatten();
        bag.filter(|item| crate::quest_ring::is_rolled(item))
            .cloned()
            .collect()
    }

    fn a_week_later(&mut self) -> Result<()> {
        use crate::task_state::{set_source_value, source_value};
        let player = &mut self.hero.player;
        let week = source_value(player, "八仙戒指", "周");
        set_source_value(player, "八仙戒指", "周", week - 7)?;
        Ok(())
    }

    fn has(&self, item: &str) -> u32 {
        crate::task_objectives::inventory_count(&self.hero.player, item)
    }

    async fn step(&mut self, step: &Step) -> Result<()> {
        match step {
            Talk(map, npc) => {
                let spoke = |reply: &S2cMsg| matches!(reply, S2cMsg::DialogueNode { .. });
                let mut left = PATIENCE_SECONDS;
                loop {
                    let npc_id = self.go_to(map, npc).await?;
                    let replies = self.send(C2sMsg::TalkToNpc { npc_id }).await?;
                    if replies.iter().any(spoke) {
                        return self.answer(replies).await;
                    }
                    // Beaten in a duel; he comes back.
                    left = left
                        .checked_sub(1)
                        .with_context(|| format!("says nothing: {replies:?}"))?;
                    self.second().await?;
                }
            }
            Kill(map, who, item, count) => {
                if self.has(item) >= *count {
                    return Ok(());
                }
                self.go_to_map(map).await?;
                self.hunt(who);
                let mut left = PATIENCE_SECONDS;
                while self.has(item) < *count {
                    if left == 0 {
                        bail!("only {}, {}", self.has(item), self.lost(who).await);
                    }
                    left -= 1;
                    self.one_second(map).await?;
                }
                self.rest().await
            }
            Duel(npc) => {
                self.hunt(&[npc]);
                let mut left = PATIENCE_SECONDS;
                while self.beaten(npc) == 0 {
                    left = left.checked_sub(1).context("he does not lose")?;
                    self.one_second(HOME).await?;
                }
                self.rest().await
            }
            Buy(npc, item, count) => {
                if self.has(item) >= u32::from(*count) {
                    return Ok(());
                }
                let npc_id = self.go_to(HOME, npc).await?;
                let shop_id = {
                    let world = self.world.lease().await;
                    let sells = world.data.shops.shop_of(HOME, npc, item);
                    sells.with_context(|| format!("{npc} has no {item}"))?
                };
                let buy = C2sMsg::BuyItem {
                    shop_id,
                    npc_id,
                    item_name: item.to_string(),
                    quantity: *count,
                };
                let replies = self.send(buy).await?;
                ensure!(
                    self.has(item) >= u32::from(*count),
                    "not bought: {replies:?}"
                );
                // The shop serves nobody twice within a second.
                self.second().await?;
                self.second().await
            }
            Use(item) => {
                let slot = self.slot(item).context("not in the bag")?;
                let container = ItemContainer::Bag;
                let replies = self.send(C2sMsg::UseItem { container, slot }).await?;
                self.answer(replies).await
            }
        }
    }

    /// What there is to say when somebody is hunted in vain.
    async fn lost(&self, who: &[&str]) -> String {
        let player = &self.hero.player;
        let free = player.inventory.bag.iter().filter(|slot| slot.is_none());
        let mut said = format!(
            "{}, {} free places, tasks {:?}",
            self.diary().await,
            free.count(),
            player.task_state.source_logs
        );
        let world = self.world.lease().await;
        let map = &world.maps[&player.map];
        for npc in &map.npcs {
            if who.contains(&npc.template.name.as_str()) {
                let (name, back) = (&npc.template.name, npc.relive_timer);
                let _ = write!(said, ", {name} life {} back in {back} s", npc.hp);
            }
        }
        for drop in &map.floor_items {
            let _ = write!(said, ", {} lies there", drop.item.name);
        }
        said
    }

    fn by_hand(&mut self) -> &mut Hand {
        self.by_hand.get_or_insert_with(Hand::default)
    }

    fn hunt(&mut self, who: &[&str]) {
        *self.by_hand() = Hand::default();
        self.by_hand().only = who.iter().map(|name| name.to_string()).collect();
    }

    /// Nothing more to kill.
    async fn rest(&mut self) -> Result<()> {
        *self.by_hand() = Hand::default();
        self.by_hand().errand = Some((self.hero.player.x, self.hero.player.y));
        self.second().await
    }

    fn beaten(&self, npc: &str) -> u32 {
        let counts = &self.hero.player.task_state.source_kill_counts;
        counts.get(npc).copied().unwrap_or(0)
    }

    /// Through the dialogue, always with the first choice.
    async fn answer(&mut self, mut replies: Vec<S2cMsg>) -> Result<()> {
        let mut spent = 0;
        loop {
            if let Some(answer) = replies.iter().rev().find_map(super::player::first_choice) {
                spent += READ_MS;
                replies = self.send(answer).await?;
                continue;
            }
            let script = self.hero.wait_for_script(&self.world, &self.storage);
            let Some((pause, more)) = script.await? else {
                break;
            };
            spent += u64::try_from(pause.as_millis())?;
            replies = more;
        }
        for _ in 0..spent.div_ceil(1_000) {
            self.second().await?;
        }
        Ok(())
    }

    async fn go_to(&mut self, map: &str, npc: &str) -> Result<String> {
        self.go_to_map(map).await?;
        let (id, place) = {
            let world = self.world.lease().await;
            let found = world.maps[map]
                .npcs
                .iter()
                .find(|one| one.template.name == npc);
            let one = found.with_context(|| format!("{npc} is not on {map}"))?;
            (one.id.clone(), (one.x, one.y))
        };
        self.fly_to(map, place, TALK).await?;
        Ok(id)
    }

    /// Fly there, or as far as the map lets him.
    async fn fly_to(&mut self, map: &str, place: (u16, u16), reach: (i32, i32)) -> Result<()> {
        *self.by_hand() = Hand::default();
        let mut left = PATIENCE_SECONDS;
        while self.hero.player.map == map
            && !within((self.hero.player.x, self.hero.player.y), place, reach)
        {
            self.by_hand().errand = Some(place);
            left = left.checked_sub(1).with_context(|| {
                let player = &self.hero.player;
                format!("stuck at {},{} on the way to {place:?}", player.x, player.y)
            })?;
            self.second().await?;
            ensure!(!self.hero.player.dead, "died on the way");
        }
        Ok(())
    }

    async fn go_to_map(&mut self, map: &str) -> Result<()> {
        for _ in 0..20 {
            let here = self.hero.player.map.clone();
            if here == map {
                return Ok(());
            }
            match self.way(&here, map).await? {
                Way::Gate(place) => self.fly_to(&here, place, (0, 0)).await?,
                Way::Coach(npc, portal_id) => {
                    self.go_to_person(&here, &npc).await?;
                    self.send(C2sMsg::UsePortal { portal_id }).await?;
                }
            }
            ensure!(
                self.hero.player.map != here,
                "he did not get away from {here}"
            );
        }
        bail!("he does not arrive on {map}")
    }

    async fn go_to_person(&mut self, map: &str, npc: &str) -> Result<()> {
        let place = {
            let world = self.world.lease().await;
            let here = (self.hero.player.x, self.hero.player.y);
            let all = world.maps[map]
                .npcs
                .iter()
                .filter(|one| one.template.name == npc);
            let nearest = all.min_by_key(|one| one.x.abs_diff(here.0).max(one.y.abs_diff(here.1)));
            nearest.map(|one| (one.x, one.y))
        };
        self.fly_to(
            map,
            place.with_context(|| format!("{npc} is not on {map}"))?,
            TALK,
        )
        .await
    }

    /// The first part of the way with the fewest maps.
    async fn way(&self, from: &str, to: &str) -> Result<Way> {
        let world = self.world.lease().await;
        let ways = world.data.source_portals.ways();
        let mut seen: HashMap<&str, Way> = HashMap::new();
        let mut maps = std::collections::VecDeque::from([from]);
        while let Some(map) = maps.pop_front() {
            if map == to {
                return Ok(seen[to].clone());
            }
            for way in ways.iter().filter(|way| way.from == map && way.to != from) {
                if !seen.contains_key(way.to) {
                    let first = seen
                        .get(map)
                        .cloned()
                        .unwrap_or_else(|| match way.provider {
                            "" => Way::Gate(way.place),
                            npc => Way::Coach(npc.into(), way.id.into()),
                        });
                    seen.insert(way.to, first);
                    maps.push_back(way.to);
                }
            }
        }
        bail!("no way from {from} to {to}")
    }
}
