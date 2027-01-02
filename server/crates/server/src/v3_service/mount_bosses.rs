//! 坐骑首领: three bosses that exist for their mount (owner request
//! 2026-12-28). Every kill gives the highest damage exactly one, made for the
//! winner's profession. Everything about them that can be tuned is in
//! `data/v3/world_bosses.json`.

use super::*;
use crate::equipment_progression::classes;
use crate::items::ItemCatalogue;
use xlqy3_shared::models::ItemSlot;
use xlqy3_shared::v3::bag::{MountMake, V3InfiniteBag};
use xlqy3_shared::v3::equipment::V3Affix;
use xlqy3_shared::v3::world_boss::{
    format_mount_boss_announcement, next_mount_boss_ms, roll_mount_boss_loot,
};

/// 坐骑灵羽, which 坐骑升阶 and 坐骑升级 take.
const FEATHER: &str = xlqy3_shared::tr!("坐骑灵羽");

/// `slot`, a mount as the item catalogue describes it, made as `make` says.
pub(super) fn made(catalogue: &ItemCatalogue, slot: ItemSlot, make: MountMake) -> Option<ItemSlot> {
    if make.is_plain() {
        return Some(slot);
    }
    let class = i32::from(make.item_class);
    let made = catalogue.new_task_reward_slot(
        &slot.name,
        class,
        classes::TOP_QUALITY,
        make.appearance_flags,
        slot.bound,
        0,
    );
    made.ok()
}

/// 宝器, 仙器: as every item with a class is called.
fn tier_name(tier: EquipTier) -> &'static str {
    match tier {
        EquipTier::Mortal => xlqy3_shared::tr!("凡器"),
        EquipTier::Spirit => xlqy3_shared::tr!("法器"),
        EquipTier::Treasure => xlqy3_shared::tr!("宝器"),
        EquipTier::Immortal => xlqy3_shared::tr!("仙器"),
        EquipTier::Divine => xlqy3_shared::tr!("神器"),
    }
}

/// Every mount of a boss goes into a bag here, with 附加属性 as the game rolls
/// them for the class (`SetItemAppe`).
pub(super) fn give_mount<R: Rng + ?Sized>(
    bag: &mut V3InfiniteBag,
    name: &str,
    tier: EquipTier,
    affixes: Vec<V3Affix>,
    rng: &mut R,
) {
    let make = MountMake {
        item_class: tier as u8,
        appearance_flags: classes::roll_appearance(tier as i32, rng),
    };
    bag.add_mount(name, make, affixes);
}

impl V3RuntimeService {
    /// Remember what `player` can wear, for when he is away.
    pub(super) fn see(&mut self, player: &PlayerState) {
        let wearer = Wearer::from(player);
        if self.seen.get(&player.name) != Some(&wearer) {
            self.seen.insert(player.name.clone(), wearer);
        }
    }

    /// `name` as `online` knows him, or as he was when he left.
    pub(super) fn wearer(
        &self,
        name: &str,
        online: &dyn Fn(&str) -> Option<Wearer>,
    ) -> Option<Wearer> {
        online(name).or_else(|| self.seen.get(name).copied())
    }

    /// The mount bosses keep to the clock; a test does not wait for it.
    #[cfg(test)]
    pub(crate) fn mount_bosses_are_due(&mut self) {
        let bosses = self.bosses.values_mut();
        for boss in bosses.filter(|boss| boss.kind == BossKind::Mount) {
            boss.next_spawn_ms = 0;
        }
    }

    /// Lets every mount boss appear whose time has come.
    pub(super) fn tick_mount_bosses<R: Rng + ?Sized>(
        &mut self,
        now_ms: u64,
        rng: &mut R,
        broadcasts: &mut Vec<String>,
    ) {
        let cfg = v3_config::current();
        let hours = cfg.dynamic_rates.timezone_offset_hours;
        for boss in &cfg.world_bosses.mount_bosses {
            let entry = self.bosses.entry(boss.id.clone());
            let entry = entry.or_insert_with(|| LiveBossInstance {
                boss_id: boss.id.clone(),
                name: boss.name.clone(),
                map_name: boss.map_name.clone(),
                coord: boss.spawn_points[0],
                kind: BossKind::Mount,
                alive: false,
                next_spawn_ms: next_mount_boss_ms(boss, now_ms, hours),
                damage_ledger: BossDamageLedger::default(),
            });
            if entry.alive || now_ms < entry.next_spawn_ms {
                continue;
            }
            entry.coord = boss.spawn_points[rng.gen_range(0..boss.spawn_points.len())];
            entry.alive = true;
            entry.damage_ledger = BossDamageLedger::default();
            broadcasts.push(format_mount_boss_announcement(
                &boss.name,
                &boss.map_name,
                entry.coord,
            ));
            self.unsaved.bosses = true;
        }
    }

    /// What the dead `boss_id` leaves, and when it comes back.
    pub(super) fn finish_mount_boss<R: Rng + ?Sized>(
        &mut self,
        boss_id: &str,
        owner: String,
        now_ms: u64,
        rng: &mut R,
    ) -> Result<BossKillOutcome, String> {
        let cfg = v3_config::current();
        let mut declared = cfg.world_bosses.mount_bosses.iter();
        let def = declared
            .find(|boss| boss.id == boss_id)
            .ok_or_else(|| "missing mount boss def".to_string())?;
        if let Some(boss) = self.bosses.get_mut(boss_id) {
            let hours = cfg.dynamic_rates.timezone_offset_hours;
            boss.next_spawn_ms = next_mount_boss_ms(def, now_ms, hours);
        }
        let loot = roll_mount_boss_loot(def, &cfg.world_bosses, rng);
        Ok(BossKillOutcome::Mount { owner, loot })
    }

    /// Settle a mount boss kill: returns `BossSettlement` with `ItemSlot`s for
    /// online winners or stores into drain-only `rec.bag` for offline winners.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn settle_mount_boss<R: Rng + ?Sized>(
        &mut self,
        boss_id: &str,
        boss_name: &str,
        owner: String,
        loot: MountBossLoot,
        wearer: Option<Wearer>,
        is_online: bool,
        catalogue: &ItemCatalogue,
        rng: &mut R,
    ) -> BossSettlement {
        let cfg = v3_config::current();
        let mut declared = cfg.world_bosses.mount_bosses.iter();
        let levels = declared
            .find(|boss| boss.id == boss_id)
            .map_or(&[][..], |boss| &boss.mount_levels);
        let mount = self.gear.mount(wearer, levels, rng).map(str::to_owned);
        let rec = self.ensure_record_by_name(&owner);
        let mut labels = Vec::new();
        let mut delivered = Vec::new();
        match mount {
            Some(mount) => {
                labels.push(xlqy3_shared::tr!(
                    "{}坐骑「{}」（{}条特殊属性）",
                    tier_name(loot.tier),
                    mount,
                    loot.affixes.len()
                ));
                if is_online {
                    if let Some((slot, _make)) = world_bag::make_boss_mount_slot(
                        catalogue,
                        &mount,
                        loot.tier,
                        loot.affixes.clone(),
                        rng,
                    ) {
                        delivered.push(slot);
                    } else {
                        give_mount(&mut rec.bag, &mount, loot.tier, loot.affixes, rng);
                    }
                } else {
                    give_mount(&mut rec.bag, &mount, loot.tier, loot.affixes, rng);
                }
            }
            None => tracing::error!(
                boss = boss_id,
                "no mount is known for the levels of this boss"
            ),
        }
        if loot.feathers > 0 {
            labels.push(format!("{FEATHER}×{}", loot.feathers));
            let count = u64::from(loot.feathers);
            if is_online {
                if let Ok(slot) = catalogue.new_source_slot(FEATHER, loot.feathers as u16) {
                    delivered.push(slot);
                } else {
                    rec.bag.add_item(FEATHER, 0, count, false, Vec::new());
                }
            } else {
                rec.bag.add_item(FEATHER, 0, count, false, Vec::new());
            }
        }
        let snapshot = rec.clone();
        self.unsaved.record(&snapshot);
        let notice = xlqy3_shared::tr!(
            "【坐骑首领击杀】「{}」以最高伤害独享「{}」归属，得到 {}！",
            owner,
            boss_name,
            labels.join(" + ")
        );
        BossSettlement {
            owner,
            notice,
            items: delivered,
        }
    }
}

#[cfg(test)]
#[path = "mount_bosses_tests.rs"]
mod tests;
