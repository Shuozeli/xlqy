//! What an account did in 2.0, and how its mail tells of it.
//!
//! Level, 飞升 and 元宝 are left out: 2.0 gave them to everybody, so they say
//! nothing about the player.

use xlqy3_shared::models::PlayerState;

use crate::pet_mount::{MOUNT_KIND, PET_KIND};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Past {
    /// All characters together.
    pub online_hours: u32,
    /// The highest floor of the 通天塔.
    pub tower_floor: u32,
    /// Of the gear the best character wears, without mount and pet.
    pub enhance_stars: u32,
    /// The best 宠物资质 of a pet that is with a character.
    pub pet_aptitude: u32,
    /// Money beyond what every character got, in 万, all together.
    pub saved_wan: u32,
}

impl Past {
    pub(super) fn of(characters: &[PlayerState], free_money: u64) -> Self {
        let best = |value: fn(&PlayerState) -> u32| characters.iter().map(value).max().unwrap_or(0);
        let seconds: u64 = characters
            .iter()
            .map(|player| u64::try_from(player.online_time_secs).unwrap_or(0))
            .fold(0, u64::saturating_add);
        let saved = characters
            .iter()
            .map(|player| player.gold.saturating_add(player.store_gold))
            .map(|money| money.saturating_sub(free_money))
            .fold(0, u64::saturating_add);
        Self {
            online_hours: u32::try_from(seconds / 3600).unwrap_or(u32::MAX),
            tower_floor: best(|player| u32::from(player.tower.all_time_best_floor)),
            enhance_stars: best(|player| {
                let worn = player.inventory.equip.iter().flatten();
                worn.filter(|slot| !matches!(slot.kind, MOUNT_KIND | PET_KIND))
                    .map(|slot| u32::from(slot.enchant))
                    .sum()
            }),
            pet_aptitude: best(|player| {
                let worn = player.inventory.equip.iter().flatten();
                worn.map(|slot| u32::from(slot.pet_aptitude))
                    .max()
                    .unwrap_or(0)
            }),
            saved_wan: u32::try_from(saved / 10_000).unwrap_or(u32::MAX),
        }
    }

    /// The mail: a line for everything there is to tell.
    pub(super) fn letter(&self) -> String {
        let mut lines = vec![xlqy3_shared::tr!(
            "感谢你陪仙侣奇缘走到今天。这份礼物是按你在 2.0 的经历单独准备的："
        )
        .to_owned()];
        if self.online_hours > 0 {
            lines.push(xlqy3_shared::tr!("在线{}小时", self.online_hours));
        }
        if self.tower_floor > 0 {
            lines.push(xlqy3_shared::tr!("通天塔到过第{}层", self.tower_floor));
        }
        if self.enhance_stars > 0 {
            lines.push(xlqy3_shared::tr!("身上装备强化{}星", self.enhance_stars));
        }
        if self.pet_aptitude > 0 {
            lines.push(xlqy3_shared::tr!("宠物资质{}", self.pet_aptitude));
        }
        if self.saved_wan > 0 {
            lines.push(xlqy3_shared::tr!("自己攒下{}万钱", self.saved_wan));
        }
        lines.push(xlqy3_shared::tr!("祝你在 3.0 玩得开心！").to_owned());
        lines.join("\n")
    }
}
