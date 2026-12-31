//! How strong the monsters of a 通天塔 floor are.
//!
//! A monster of the tower lends its looks and its skills. Its level, life,
//! attack and defence follow the floor (`strength` in
//! `data/dungeons/tower.json`): a few floors are declared, and those between
//! them grow by an equal factor. The monsters' own numbers jumped up and down
//! from floor to floor, and nobody came past the ninth.

use anyhow::{ensure, Result};
use serde::Deserialize;
use xlqy3_shared::models::NpcTemplate;

/// An ordinary monster of one floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloorStrength {
    pub floor: u8,
    pub level: u8,
    pub life: i32,
    pub attack: i32,
    pub defence: i32,
    pub accuracy: i32,
    pub dodge: i32,
}

/// What the boss of a floor is worth in ordinary monsters, in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BossTimes {
    pub life_pct: u32,
    pub attack_pct: u32,
    pub defence_pct: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TowerStrength {
    pub boss: BossTimes,
    /// Life of a gatekeeper on top of `boss`.
    pub gatekeeper_life_pct: u32,
    /// Fire, lightning, ice and poison attack together, in percent of the
    /// attack. Armour does not stop them, so they are the same for all.
    pub element_attack_pct: u32,
    pub floors: Vec<FloorStrength>,
}

impl TowerStrength {
    pub(super) fn validate(&self, top_floor: u8) -> Result<()> {
        let (Some(first), Some(last)) = (self.floors.first(), self.floors.last()) else {
            anyhow::bail!("tower strength declares no floor");
        };
        ensure!(
            first.floor == 1 && last.floor == top_floor,
            "tower strength must reach from floor 1 to floor {top_floor}"
        );
        for pair in self.floors.windows(2) {
            ensure!(
                pair[0].floor < pair[1].floor && numbers(&pair[0]).iter().zip(numbers(&pair[1])).all(|(a, b)| *a <= b),
                "tower strength must grow from floor {} to {}",
                pair[0].floor,
                pair[1].floor
            );
        }
        ensure!(
            numbers(first).iter().all(|number| *number > 0),
            "tower strength must be positive"
        );
        ensure!(
            [self.boss.life_pct, self.boss.attack_pct, self.boss.defence_pct, self.gatekeeper_life_pct]
                .iter()
                .all(|pct| *pct >= 100),
            "a boss of the tower is at least an ordinary monster"
        );
        ensure!(self.element_attack_pct <= 100, "element attack is a part of the attack");
        Ok(())
    }

    /// An ordinary monster of `floor`.
    pub(super) fn at(&self, floor: u8) -> FloorStrength {
        let above = self.floors.partition_point(|declared| declared.floor < floor);
        let to = self.floors[above.min(self.floors.len() - 1)];
        let from = self.floors[above.saturating_sub(1)];
        if to.floor <= from.floor || floor >= to.floor {
            return FloorStrength { floor, ..to };
        }
        let way = f64::from(floor - from.floor) / f64::from(to.floor - from.floor);
        let between = |a: i32, b: i32| (f64::from(a) * (f64::from(b) / f64::from(a)).powf(way)).round() as i32;
        FloorStrength {
            floor,
            level: between(from.level.into(), to.level.into()) as u8,
            life: between(from.life, to.life),
            attack: between(from.attack, to.attack),
            defence: between(from.defence, to.defence),
            accuracy: between(from.accuracy, to.accuracy),
            dodge: between(from.dodge, to.dodge),
        }
    }

    pub(super) fn monster(&self, looks: &NpcTemplate, floor: u8) -> NpcTemplate {
        self.dress(looks, self.at(floor))
    }

    /// Every member beyond the first adds `party_bonus_pct` to its life.
    pub(super) fn boss(
        &self,
        looks: &NpcTemplate,
        floor: u8,
        gatekeeper: bool,
        party_bonus_pct: u32,
    ) -> NpcTemplate {
        let ordinary = self.at(floor);
        let gatekeeper_pct = if gatekeeper { self.gatekeeper_life_pct } else { 100 };
        let life = times(ordinary.life, self.boss.life_pct);
        self.dress(looks, FloorStrength {
            life: times(times(life, gatekeeper_pct), party_bonus_pct.saturating_add(100)),
            attack: times(ordinary.attack, self.boss.attack_pct),
            defence: times(ordinary.defence, self.boss.defence_pct),
            ..ordinary
        })
    }

    /// `looks` with the numbers of the floor. Whether it leans to weapons or
    /// to magic, and to which elements, stays its own.
    fn dress(&self, looks: &NpcTemplate, floor: FloorStrength) -> NpcTemplate {
        let mut monster = super::without_rewards(looks);
        monster.level = floor.level;
        monster.life_max = floor.life;
        monster.accuracy = floor.accuracy;
        monster.dodge = floor.dodge;
        let own = looks.phys_atk.max(looks.magic_atk);
        monster.phys_atk = share(looks.phys_atk, own, floor.attack);
        monster.magic_atk = share(looks.magic_atk, own, floor.attack);
        let elements = [looks.fire_atk, looks.lightning_atk, looks.ice_atk, looks.poison_atk];
        let own = elements.iter().map(|attack| attack.max(&0)).sum();
        let whole = times(floor.attack, self.element_attack_pct);
        let element = |value: i32| if own > 0 { share(value.max(0), own, whole) } else { 0 };
        [monster.fire_atk, monster.lightning_atk, monster.ice_atk, monster.poison_atk] = elements.map(element);
        let own = looks.phys_def.max(looks.magic_def);
        let defence = |value: i32| share(value, own, floor.defence);
        monster.phys_def = defence(looks.phys_def);
        monster.magic_def = defence(looks.magic_def);
        monster.fire_def = defence(looks.fire_def);
        monster.lightning_def = defence(looks.lightning_def);
        monster.ice_def = defence(looks.ice_def);
        monster.poison_def = defence(looks.poison_def);
        monster
    }
}

fn numbers(floor: &FloorStrength) -> [i32; 6] {
    [floor.level.into(), floor.life, floor.attack, floor.defence, floor.accuracy, floor.dodge]
}

fn times(value: i32, pct: u32) -> i32 {
    let value = i64::from(value) * i64::from(pct) / 100;
    value.min(i32::MAX.into()) as i32
}

/// The part of `whole` that `value` is of `own`, never more than all of it.
fn share(value: i32, own: i32, whole: i32) -> i32 {
    if own <= 0 {
        return if value > 0 { whole } else { value.min(0) };
    }
    let part = i64::from(value) * i64::from(whole) / i64::from(own);
    part.clamp(-i64::from(whole), i64::from(whole)) as i32
}

#[cfg(test)]
#[path = "strength_tests.rs"]
mod tests;
