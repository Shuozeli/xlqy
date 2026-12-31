//! World bosses over a restart: a dead one comes back at its old time, a
//! living one stands where it was announced, with all its life. Without this
//! every restart let all of them appear at once, a gift to whoever was near.

use xlqy3_shared::v3::config::WorldBossesConfig;
use xlqy3_shared::v3::world_boss::{effective_boss_respawn_ms, BossDamageLedger};

use super::{BossKind, LiveBossInstance, V3RuntimeService};

/// After a longer stop everything starts anew. All bosses are due by then;
/// a living one gets a new place, which is announced.
const STALE_MS: u64 = 12 * 3_600_000;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct KeptBosses {
    pub(crate) saved_at_ms: u64,
    pub(crate) rare_wave_ms: Option<u64>,
    pub(crate) bosses: Vec<KeptBoss>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeptBoss {
    pub(crate) id: String,
    pub(crate) alive: bool,
    pub(crate) coord: [i32; 2],
    /// When a dead one comes back.
    pub(crate) due_ms: u64,
}

impl V3RuntimeService {
    pub(crate) fn kept_bosses(&self, now_ms: u64) -> KeptBosses {
        let bosses = self.bosses.values().map(|boss| KeptBoss {
            id: boss.boss_id.clone(),
            alive: boss.alive,
            coord: boss.coord,
            due_ms: boss.next_spawn_ms,
        });
        KeptBosses {
            saved_at_ms: now_ms,
            rare_wave_ms: self.next_rare_wave_ms,
            bosses: bosses.collect(),
        }
    }

    /// The bosses of the last server. Whatever fell due meanwhile appears
    /// with the first [`Self::tick`], once.
    pub(crate) fn bring_bosses_back(&mut self, kept: KeptBosses, now_ms: u64) {
        if now_ms.abs_diff(kept.saved_at_ms) > STALE_MS {
            return;
        }
        let config = crate::v3_config::current();
        let config = &config.world_bosses;
        let latest = |minutes| now_ms.saturating_add(effective_boss_respawn_ms(minutes, 1.0));
        for boss in kept.bosses {
            if let Some((boss, minutes)) = declared(config, &boss) {
                let boss = LiveBossInstance {
                    // A clock that was set back must not hold a boss for ever.
                    next_spawn_ms: boss.next_spawn_ms.min(latest(minutes)),
                    ..boss
                };
                self.bosses.insert(boss.boss_id.clone(), boss);
            }
        }
        let rare = config.rare_world_bosses.iter().map(|boss| boss.respawn_minutes);
        let wave = rare.fold(config.rare_wave_interval_minutes, u64::max);
        self.next_rare_wave_ms = kept.rare_wave_ms.map(|due| due.min(latest(wave)));
    }
}

/// `kept` as the settings declare it now, and how long it stays dead. A
/// living boss whose place is no longer one of its places appears anew, a rare
/// one with the next wave.
fn declared(config: &WorldBossesConfig, kept: &KeptBoss) -> Option<(LiveBossInstance, u64)> {
    let fixed = config.fixed_bosses.iter().find(|boss| boss.id == kept.id);
    let rare = config.rare_world_bosses.iter().find(|boss| boss.id == kept.id);
    let mount = config.mount_bosses.iter().find(|boss| boss.id == kept.id);
    let (kind, minutes) = match (fixed, rare, mount) {
        (Some(boss), _, _) => (BossKind::Fixed, boss.respawn_minutes),
        (_, Some(boss), _) => (BossKind::Rare, boss.respawn_minutes),
        (_, _, Some(boss)) => (BossKind::Mount, boss.respawn_minutes),
        _ => return None,
    };
    let places = config.places().find(|boss| boss.id == kept.id)?;
    let stands = kept.alive && places.spawn_points.contains(&kept.coord);
    let boss = LiveBossInstance {
        boss_id: kept.id.clone(),
        name: places.name.to_owned(),
        map_name: places.map_name.to_owned(),
        coord: kept.coord,
        kind,
        alive: stands,
        next_spawn_ms: if kept.alive { 0 } else { kept.due_ms },
        damage_ledger: BossDamageLedger::default(),
    };
    Some((boss, minutes))
}

#[cfg(test)]
#[path = "kept_bosses_tests.rs"]
mod tests;
