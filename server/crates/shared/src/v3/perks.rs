//! What a character's worn 3.0 attributes and mythic pet add up to. `equipment::
//! recalculate_player` builds it; the stat, combat and per-second code of
//! the server read it.

use super::config::{EquipmentRulesConfig, MythicPetPassiveConfig, PerkCaps};
use crate::models::ItemSlot;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Perks {
    pub attack_pct: f64,
    pub defense_pct: f64,
    pub max_hp_pct: f64,
    /// Life every second.
    pub hp_regen: f64,
    /// Share of the damage dealt that heals.
    pub lifesteal_pct: f64,
    pub crit_pct: f64,
    /// Added to the strongest of the four elemental attacks.
    pub wuxing_atk: f64,
    pub wuxing_atk_pct: f64,
    /// Added to each of the four elemental defences.
    pub wuxing_def: f64,
    pub wuxing_def_pct: f64,
    pub move_speed_pct: f64,
    pub damage_reduce_pct: f64,

    // Only a mythic pet gives these.
    /// More damage to world bosses and the bosses of 通天塔.
    pub boss_damage_pct: f64,
    /// Every so many hits on monsters one is critical for certain; 0 = none.
    pub sure_crit_every: u32,
    /// How likely (0 to 1) a hit also strikes the monsters around its
    /// target, and with what share of the damage.
    pub cleave_chance: f64,
    pub cleave_pct: f64,
    /// Share of the greatest mana that comes back every second.
    pub mana_regen_pct: f64,
    pub cooldown_reduce_pct: f64,
    pub guard: DeathGuard,
}

/// A monster's lethal hit leaves the owner alive, now and then.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DeathGuard {
    /// Share of the greatest life the owner then has; 0 = no guard.
    pub heal_pct: f64,
    pub invulnerable_secs: u64,
    pub rest_secs: u64,
}

/// Where the counted and timed effects of a pet stand. Not saved.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PerkState {
    /// Hits since the last certain critical one (character).
    pub hits: u32,
    /// Hits since the last certain critical one (mythic pet).
    pub pet_hits: u32,
    pub guard_ready_at_ms: u64,
}

impl PerkState {
    pub fn next_is_sure_crit(&self, perks: &Perks) -> bool {
        perks.sure_crit_every > 0 && self.hits + 1 >= perks.sure_crit_every
    }

    pub fn hit_landed(&mut self, sure_crit: bool) {
        self.hits = if sure_crit {
            0
        } else {
            self.hits.saturating_add(1)
        };
    }

    pub fn next_pet_is_sure_crit(&self, perks: &Perks) -> bool {
        perks.sure_crit_every > 0 && self.pet_hits + 1 >= perks.sure_crit_every
    }

    pub fn pet_hit_landed(&mut self, sure_crit: bool) {
        self.pet_hits = if sure_crit {
            0
        } else {
            self.pet_hits.saturating_add(1)
        };
    }
}

impl Perks {
    /// Add `value` of the attribute `id`; `false` for an unknown one.
    pub fn add(&mut self, id: &str, value: f64) -> bool {
        let field = match id {
            "attack_pct" => &mut self.attack_pct,
            "defense_pct" => &mut self.defense_pct,
            "max_hp_pct" => &mut self.max_hp_pct,
            "hp_regen" => &mut self.hp_regen,
            "lifesteal" => &mut self.lifesteal_pct,
            "crit_rate" => &mut self.crit_pct,
            "wuxing_atk" => &mut self.wuxing_atk,
            "wuxing_atk_pct" => &mut self.wuxing_atk_pct,
            "wuxing_def" => &mut self.wuxing_def,
            "wuxing_def_pct" => &mut self.wuxing_def_pct,
            "move_speed_pct" => &mut self.move_speed_pct,
            "damage_reduce" => &mut self.damage_reduce_pct,
            _ => return false,
        };
        *field += value;
        true
    }

    /// The attributes `item` dropped with and its 24 h enchantment. An
    /// enchantment that has run out is taken off the item elsewhere.
    pub fn wear(&mut self, item: &ItemSlot, rules: &EquipmentRulesConfig) {
        for affix in &item.innate_affixes {
            self.add(&affix.id, f64::from(affix.value));
        }
        let directions = &rules.temporary_enchant.directions;
        let direction = directions.iter().find(|d| d.id == item.v3_enchant_id);
        for effect in direction.iter().flat_map(|d| &d.effects) {
            self.add(&effect.id, f64::from(item.v3_enchant_value) * effect.share);
        }
    }

    /// The passive of the mythic pet that is out. 全属性 is attack, defence
    /// and life. What it does for drops and money is `v3_service::kills`.
    pub fn pet(&mut self, passive: &MythicPetPassiveConfig) {
        let all = f64::from(passive.all_stats_pct);
        self.attack_pct += all;
        self.defense_pct += all;
        self.max_hp_pct += all;
        self.lifesteal_pct += f64::from(passive.lifesteal_pct);
        self.wuxing_atk_pct += f64::from(passive.wuxing_atk_pct);
        self.move_speed_pct += f64::from(passive.move_speed_pct);
        self.damage_reduce_pct += f64::from(passive.damage_reduce_pct);
        self.boss_damage_pct += f64::from(passive.boss_damage_pct);
        self.sure_crit_every = passive.guaranteed_crit_every_n_hits;
        self.cleave_chance = passive.cleave_proc_chance.clamp(0.0, 1.0);
        self.cleave_pct = f64::from(passive.cleave_damage_pct);
        self.mana_regen_pct = f64::from(passive.mp_regen_pct_per_sec);
        self.cooldown_reduce_pct = f64::from(passive.cooldown_reduce_pct);
        self.guard = DeathGuard {
            heal_pct: f64::from(passive.cheat_death_heal_pct),
            invulnerable_secs: passive.cheat_death_invuln_secs,
            rest_secs: passive.cheat_death_cd_secs,
        };
    }

    /// A skill's cooldown in seconds. One that has any keeps a second.
    pub fn cooldown(&self, seconds: u16) -> u16 {
        let left = f64::from(seconds) * (1.0 - self.cooldown_reduce_pct / 100.0);
        (left.round() as u16).clamp(seconds.min(1), seconds)
    }

    /// A hit on a boss with the pet's bonus.
    pub fn against_boss(&self, damage: i32) -> i32 {
        (f64::from(damage) * (1.0 + self.boss_damage_pct / 100.0)).round() as i32
    }

    /// What is left of a hit after 减伤; a hit that landed keeps one point.
    pub fn reduce(&self, damage: i32) -> i32 {
        if damage <= 1 || self.damage_reduce_pct <= 0.0 {
            return damage;
        }
        let left = f64::from(damage) * (1.0 - self.damage_reduce_pct / 100.0);
        (left.round() as i32).max(1)
    }

    /// Hold the totals to what the rules allow.
    pub fn cap(&mut self, caps: &PerkCaps) {
        self.crit_pct = self.crit_pct.min(caps.crit_rate);
        self.lifesteal_pct = self.lifesteal_pct.min(caps.lifesteal);
        self.damage_reduce_pct = self.damage_reduce_pct.min(caps.damage_reduce);
        self.hp_regen = self.hp_regen.min(caps.hp_regen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::config::V3ConfigBundle;
    use crate::v3::equipment::V3Affix;

    fn rules() -> EquipmentRulesConfig {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/v3");
        let config = V3ConfigBundle::load_from_dir(data.as_ref());
        config.expect("the rules").equipment_rules
    }

    fn affix(id: &str, value: i32) -> V3Affix {
        V3Affix {
            id: id.into(),
            label: String::new(),
            value,
            unit: String::new(),
            is_gold: false,
        }
    }

    #[test]
    fn attributes_and_the_enchantment_of_a_piece_add_up() {
        // Arrange: 破军 of a 神器 is 16% attack and a quarter of it 暴击.
        let item = ItemSlot {
            innate_affixes: vec![affix("attack_pct", 10), affix("hp_regen", 60)],
            v3_enchant_id: "breaker".into(),
            v3_enchant_value: 16,
            ..ItemSlot::default()
        };
        let mut perks = Perks::default();

        // Act
        perks.wear(&item, &rules());

        // Assert
        let expected = Perks {
            attack_pct: 26.0,
            crit_pct: 4.0,
            hp_regen: 60.0,
            ..Perks::default()
        };
        assert_eq!(perks, expected);
    }

    #[test]
    fn the_total_stops_at_what_the_rules_allow() {
        // Arrange
        let rules = rules();
        let item = ItemSlot {
            innate_affixes: vec![affix("lifesteal", 90), affix("damage_reduce", 90)],
            ..ItemSlot::default()
        };
        let mut perks = Perks::default();
        perks.wear(&item, &rules);

        // Act
        perks.cap(&rules.perk_caps);

        // Assert
        assert_eq!(perks.lifesteal_pct, rules.perk_caps.lifesteal);
        assert_eq!(perks.damage_reduce_pct, rules.perk_caps.damage_reduce);
    }

    #[test]
    fn less_damage_but_never_none() {
        // Arrange
        let half = Perks {
            damage_reduce_pct: 50.0,
            ..Perks::default()
        };

        // Act
        let left = [200, 1, 0].map(|damage| half.reduce(damage));

        // Assert
        assert_eq!(left, [100, 1, 0]);
    }

    #[test]
    fn every_sixth_hit_is_critical_for_certain() {
        // Arrange
        let perks = Perks {
            sure_crit_every: 6,
            ..Perks::default()
        };
        let mut state = PerkState::default();

        // Act
        let sure: Vec<bool> = (0..12)
            .map(|_| {
                let sure = state.next_is_sure_crit(&perks);
                state.hit_landed(sure);
                sure
            })
            .collect();

        // Assert
        let at: Vec<usize> = (0..12).filter(|hit| sure[*hit]).collect();
        assert_eq!(at, [5, 11]);
        assert!(!state.next_is_sure_crit(&Perks::default()));
    }

    #[test]
    fn a_shorter_cooldown_never_disappears() {
        // Arrange
        let perks = Perks {
            cooldown_reduce_pct: 10.0,
            ..Perks::default()
        };

        // Act
        let left = [0, 1, 10, 60].map(|seconds| perks.cooldown(seconds));

        // Assert
        assert_eq!(left, [0, 1, 9, 54]);
    }
}
