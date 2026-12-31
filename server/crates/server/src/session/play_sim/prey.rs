//! What died around the only player of the world was killed by him, whoever
//! moved his hand: the assistant's own statistics do not know a hand.
#![cfg(test)]

use super::hand::{fights, is_world_boss, within};
use super::player::Sim;
use std::collections::HashSet;

/// Between two counts; a monster lies dead for longer.
pub(super) const EVERY_MS: u64 = 300;
const AROUND: (i32, i32) = (3_000, 3_000);

#[derive(Default)]
pub(super) struct Prey {
    alive: HashSet<String>,
    pub kills: i64,
    /// Those with a coloured name among them.
    pub elites: i64,
    pub bosses: i64,
    /// From the first wound of a boss that lives, seconds.
    pub boss_seconds: f64,
    pub boss_life: i32,
}

impl Sim {
    pub(super) async fn count_the_dead(&mut self) {
        let player = &self.hero.player;
        let world = self.world.lease().await;
        let mut alive = HashSet::new();
        for npc in &world.maps[&player.map].npcs {
            if fights(npc) && within((player.x, player.y), (npc.x, npc.y), AROUND) {
                alive.insert(npc.id.clone());
            } else if npc.hp <= 0 && self.prey.alive.contains(&npc.id) {
                self.prey.kills += 1;
                self.prey.elites += i64::from(npc.template.source_class > 0);
                self.prey.bosses += i64::from(is_world_boss(npc));
            }
            if is_world_boss(npc) {
                self.prey.boss_life = npc.template.life_max;
                if (1..npc.template.life_max).contains(&npc.hp) {
                    self.prey.boss_seconds += EVERY_MS as f64 / 1_000.0;
                }
            }
        }
        self.prey.alive = alive;
    }
}
