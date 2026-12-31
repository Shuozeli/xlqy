//! Climbing the 通天塔 by hand, floor after floor, until he dies, runs out
//! of time on a floor or stands on the top.
#![cfg(test)]

use super::hand::{within, Hand};
use super::player::Sim;
use super::{BTreeMap, Play};
use crate::dungeon::TowerPhase;
use anyhow::{ensure, Result};
use std::fmt::Write;
use xlqy3_shared::models::C2sMsg;

const TALK_RANGE: (i32, i32) = (120, 60);
const FEE: u64 = 10_000_000;

#[derive(Debug, Default)]
pub(super) struct Climb {
    pub hero: String,
    pub power: u64,
    /// Seconds each cleared floor took.
    pub floors: Vec<u32>,
    pub end: &'static str,
}

impl Sim {
    pub(super) async fn climb(&mut self, play: &Play) -> Result<Climb> {
        let mut climb = Climb {
            end: "时间到",
            ..Climb::default()
        };
        self.travel(&play.maps[0]).await?;
        self.hero.player.gold += FEE;
        let entered = super::super::instance::enter_tower(&mut self.hero.player, &self.world).await?;
        ensure!(entered.result.is_ok(), "{:?}", entered.result);
        self.by_hand = Some(Hand::default());
        let mut seconds = 0;
        for _ in 0..play.minutes * 60 {
            self.second().await?;
            seconds += 1;
            if self.hero.player.dead {
                climb.end = "被打死";
                break;
            }
            let (phase, portal, top) = {
                let world = self.world.lease().await;
                let run = world.dungeons.instances.get(&self.hero.player.map);
                let Some(run) = run.and_then(|record| record.tower.as_ref()) else {
                    // He is on his way in, or was put out.
                    ensure!(seconds < 60, "not in the tower");
                    continue;
                };
                let tower = world.dungeons.tower.as_ref();
                let top = tower.is_some_and(|tower| tower.top_floor() == run.floor);
                (run.phase, run.portal_id.clone(), top)
            };
            match phase {
                TowerPhase::Fighting => {}
                TowerPhase::Failed => {
                    climb.end = "超时";
                    break;
                }
                TowerPhase::Cleared => {
                    if usize::from(self.floor().await) > climb.floors.len() {
                        climb.floors.push(seconds);
                        seconds = 0;
                    }
                    if top {
                        climb.end = "登顶";
                        break;
                    }
                    self.go_up(portal).await?;
                }
            }
        }
        Ok(climb)
    }

    async fn floor(&self) -> u8 {
        let world = self.world.lease().await;
        let record = &world.dungeons.instances[&self.hero.player.map];
        record.tower.as_ref().map_or(0, |run| run.floor)
    }

    /// To the portal that appeared, and through it.
    async fn go_up(&mut self, portal: String) -> Result<()> {
        let at = {
            let world = self.world.lease().await;
            let npcs = &world.maps[&self.hero.player.map].npcs;
            npcs.iter().find(|npc| npc.id == portal).map(|npc| (npc.x, npc.y))
        };
        let Some(at) = at else { return Ok(()) };
        if within((self.hero.player.x, self.hero.player.y), at, TALK_RANGE) {
            self.send(C2sMsg::TalkToNpc { npc_id: portal }).await?;
        } else if let Some(mut hand) = self.by_hand.take() {
            if !hand.is_walking() {
                self.set_out(&mut hand, &portal, at).await?;
            }
            self.by_hand = Some(hand);
        }
        Ok(())
    }
}

/// How high each character came.
pub(super) fn table(question: &str, done: &[Climb]) -> String {
    let mut out = format!("### {question}\n\n");
    out += "| 角色 | 战力 | 打过几层 | 结局 | 每层平均秒 | 最慢一层秒 |\n|---|---|---|---|---|---|\n";
    let mut groups: BTreeMap<&str, Vec<&Climb>> = BTreeMap::new();
    for climb in done {
        groups.entry(&climb.hero).or_default().push(climb);
    }
    for (hero, runs) in groups {
        let heights: Vec<_> = runs.iter().map(|run| run.floors.len().to_string()).collect();
        let ends: Vec<_> = runs.iter().map(|run| run.end).collect();
        let seconds: Vec<u32> = runs.iter().flat_map(|run| run.floors.clone()).collect();
        let mean = f64::from(seconds.iter().sum::<u32>()) / seconds.len().max(1) as f64;
        let slowest = seconds.iter().max().copied().unwrap_or(0);
        let (heights, ends) = (heights.join("、"), ends.join("、"));
        let _ = writeln!(out, "| {hero} | {} | {heights} | {ends} | {mean:.0} | {slowest} |", runs[0].power);
    }
    out
}
