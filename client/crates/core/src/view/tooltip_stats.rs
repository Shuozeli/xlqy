//! Effective item statistics shown by the original hover panel.

use super::{ItemDef, ItemInstance, ItemKind};

/// Source-compatible item statistics used by the original hover panel. These
/// are derived solely from the definition and the concrete instance, so a pet
/// shows the same values before and after moving between bag and pet slot.
#[derive(Clone, Copy, Default)]
pub(super) struct EffectiveTooltipStats {
    pub(super) attack: [i64; 6],
    pub(super) defend: [i64; 6],
    pub(super) accuracy: i64,
    pub(super) dodge: i64,
    pub(super) life: i64,
    pub(super) thew: i64,
    pub(super) mana: i64,
    pub(super) enhance: [i64; 4],
    pub(super) restore: [i64; 4],
    pub(super) fetch: [i64; 4],
    pub(super) luck: i64,
    pub(super) speed: i64,
    pub(super) gem_max: i64,
}

impl EffectiveTooltipStats {
    pub(super) fn from_source(item: &ItemInstance, definition: &ItemDef) -> Self {
        let base = &definition.stats;
        let mut result = Self {
            attack: base.attack,
            defend: base.defend,
            accuracy: base.accuracy,
            dodge: base.dodge,
            life: base.life,
            thew: base.thew,
            mana: base.mana,
            enhance: base.enhance,
            restore: base.restore,
            fetch: base.fetch,
            luck: base.luck,
            speed: base.speed,
            gem_max: base.gem_max,
        };

        if definition.kind == ItemKind::Pet {
            let level = item.pet_level;
            result.life += level * result.life * 10 / 100;
            result.accuracy += level * result.accuracy * 5 / 100;
            result.dodge += level * result.dodge * 5 / 100;
            for index in 0..=1 {
                result.attack[index] += level * result.attack[index] * 3 / 100;
                result.defend[index] += level * result.defend[index] * 10 / 100;
            }
        }

        let item_class = if matches!(
            definition.kind,
            ItemKind::Food | ItemKind::PetFood | ItemKind::Charm | ItemKind::Task | ItemKind::Obj
        ) {
            0
        } else {
            item.item_class
        };
        let quality = if item_class == 0
            && matches!(
                definition.kind,
                ItemKind::Food
                    | ItemKind::PetFood
                    | ItemKind::Charm
                    | ItemKind::Task
                    | ItemKind::Obj
            ) {
            0
        } else {
            item.quality
        };
        let score = item_class * 5 + quality;
        if score != 0 {
            result.life += score * result.life / 10;
            result.accuracy += score * result.accuracy / 10;
            result.dodge += score * result.dodge / 10;
            for index in 0..=1 {
                result.attack[index] += score * result.attack[index] / 10;
                result.defend[index] += score * result.defend[index] / 10;
            }
        }

        if item.bound {
            result.life += result.life / 10;
            result.accuracy += result.accuracy / 10;
            result.dodge += result.dodge / 10;
            for index in 0..=1 {
                result.attack[index] += result.attack[index] / 10;
                result.defend[index] += result.defend[index] / 10;
            }
        }

        if item_class != 0 {
            result.gem_max = item_class * 2 + 1;
            result.life += result.life * item_class / 5;
            result.thew += result.thew * item_class / 5;
            result.mana += result.mana * item_class / 5;
            for value in &mut result.enhance {
                *value += *value * item_class / 5;
            }
            for index in 2..=4 {
                result.attack[index] += result.attack[index] * item_class / 5;
                result.defend[index] += result.defend[index] * item_class / 5;
            }
        }

        if item.enchant > 0 {
            let multiplier = 1.15_f32.powi(item.enchant as i32);
            for index in 0..=4 {
                result.attack[index] = (result.attack[index] as f32 * multiplier) as i64;
                result.defend[index] = (result.defend[index] as f32 * multiplier) as i64;
            }
            result.life = (result.life as f32 * multiplier) as i64;
            result.thew = (result.thew as f32 * multiplier) as i64;
            result.mana = (result.mana as f32 * multiplier) as i64;
            result.accuracy = (result.accuracy as f32 * multiplier) as i64;
            result.dodge = (result.dodge as f32 * multiplier) as i64;
            for value in &mut result.enhance {
                *value = (*value as f32 * multiplier) as i64;
            }
        }
        // Remake progression (宠物资质, 坐骑升阶) matching server
        // `pet_mount::apply_item_bonus` (pet_mount_progression declaration).
        const PET_APTITUDE_PCT: [i64; 10] = [3, 6, 9, 12, 15, 18, 22, 26, 30, 35];
        if definition.kind == ItemKind::Pet && item.pet_aptitude > 0 {
            let idx = (item.pet_aptitude as usize)
                .saturating_sub(1)
                .min(PET_APTITUDE_PCT.len() - 1);
            let pct = PET_APTITUDE_PCT[idx];
            let raise = |value: &mut i64| {
                *value = *value * (100 + pct) / 100;
            };
            raise(&mut result.life);
            raise(&mut result.accuracy);
            raise(&mut result.dodge);
            for index in 0..result.attack.len() {
                raise(&mut result.attack[index]);
                raise(&mut result.defend[index]);
            }
        }
        // (attack, defend, accuracy, dodge) per 坐骑升阶 1..=10
        const MOUNT_TIER_BONUS: [(i64, i64, i64, i64); 10] = [
            (8, 10, 4, 4),
            (16, 20, 8, 8),
            (24, 30, 12, 12),
            (32, 40, 16, 16),
            (40, 50, 20, 20),
            (50, 62, 25, 25),
            (60, 74, 30, 30),
            (72, 88, 36, 36),
            (84, 102, 42, 42),
            (100, 120, 50, 50),
        ];
        if definition.kind == ItemKind::Mount && item.mount_tier > 0 {
            let idx = (item.mount_tier as usize)
                .saturating_sub(1)
                .min(MOUNT_TIER_BONUS.len() - 1);
            let (attack, defend, accuracy, dodge) = MOUNT_TIER_BONUS[idx];
            result.accuracy = result.accuracy.saturating_add(accuracy);
            result.dodge = result.dodge.saturating_add(dodge);
            for index in 0..=1 {
                result.attack[index] = result.attack[index].saturating_add(attack);
                result.defend[index] = result.defend[index].saturating_add(defend);
            }
        }
        result
    }
}
