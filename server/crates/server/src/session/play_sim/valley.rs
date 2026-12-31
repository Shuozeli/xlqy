//! 灵兽谷 by hand, one floor after the other from a chosen one, each with a
//! pet at full life, until he dies or runs out of time.
#![cfg(test)]

use super::hand::Hand;
use super::player::{Pet, Sim};
use super::tower::Climb;
use crate::pet_mount::trials::TrialPhase;
use anyhow::{ensure, Result};
use xlqy3_shared::pet_mount::Trial;

const FEE: u64 = 10_000_000;
/// The purse and the pack are what he starts with; no floor is higher.
const FLOORS: u16 = 200;

impl Sim {
    pub(super) async fn climb_the_valley(&mut self, from: u16, pet: Option<&Pet>) -> Result<Climb> {
        let mut climb = Climb {
            end: "登顶",
            ..Climb::default()
        };
        for floor in from..from + FLOORS {
            self.travel("杭州城").await?;
            self.bring(pet).await?;
            let today = self.today().await;
            let player = &mut self.hero.player;
            player.gold += FEE;
            (player.trials.day, player.trials.beast_valley_next) = (today, floor);
            self.publish().await;
            let player = &mut self.hero.player;
            let attempt =
                super::super::trials::enter_trial(player, &self.world, Trial::BeastValley, 0).await;
            ensure!(attempt.result.is_ok(), "{:?}", attempt.result);
            self.by_hand = Some(Hand::default());
            match self.one_floor().await? {
                Ok(seconds) => climb.floors.push(seconds),
                Err(end) => {
                    climb.end = end;
                    break;
                }
            }
        }
        Ok(climb)
    }

    async fn today(&self) -> i32 {
        let world = self.world.lease().await;
        crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms())
    }

    /// The seconds it took, or how it ended.
    async fn one_floor(&mut self) -> Result<std::result::Result<u32, &'static str>> {
        let mut seconds = 0;
        let mut key = String::new();
        loop {
            self.second().await?;
            seconds += 1;
            if self.hero.player.dead {
                return Ok(Err("被打死"));
            }
            let world = self.world.lease().await;
            let map = &self.hero.player.map;
            let run = world
                .dungeons
                .instances
                .get(map)
                .and_then(|record| record.trial.as_ref());
            match run.map(|run| run.phase) {
                Some(TrialPhase::Finished) => return Ok(Ok(seconds)),
                Some(_) => key.clone_from(map),
                // Put out when the time was over.
                None if !key.is_empty() => return Ok(Err("超时")),
                None => ensure!(seconds < 60, "not in 灵兽谷"),
            }
        }
    }
}
