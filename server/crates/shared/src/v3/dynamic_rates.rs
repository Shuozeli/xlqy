//! XLQY 3.0 4-layer dynamic drop-rate engine (`data/v3/dynamic_rates.json`).
//!
//! Combines:
//! 1. Calendar schedule (weekday / prime-time 20:00–22:00 / weekend / holiday)
//! 2. 90-minute rotating 华中 「灵气潮汐」 (2 active maps, +30% gold/rare, +25% elite speed)
//! 3. Personal soft-pity dry-streak protection (3 independent counters, resets on hit)
//! 4. Hard caps from config + HUD 「天时灵气看板」 snapshot for player transparency.

use serde::{Deserialize, Serialize};

use super::config::{DynamicRatesConfig, MapPolicyConfig, MapTrack};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarPeriodKind {
    Weekday,
    PrimeTime,
    Weekend,
    Holiday,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivePeriodInfo {
    pub kind: CalendarPeriodKind,
    pub label: String,
    pub equip_drop_mult: f64,
    pub gold_affix_mult: f64,
    pub rare_drop_mult: f64,
    pub boss_respawn_mult: f64,
    pub bonus_beast_token_chance: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LuckTideSnapshot {
    pub window_index: u64,
    pub active_maps: Vec<String>,
    pub next_rotation_ms: u64,
    pub gold_affix_mult: f64,
    pub rare_drop_mult: f64,
    pub elite_respawn_speedup: f64,
}

impl LuckTideSnapshot {
    pub fn is_map_active(&self, map_name: &str) -> bool {
        self.active_maps.iter().any(|m| m == map_name)
    }

    /// Seconds that the clock of a dead elite gains on `secs` ordinary ones
    /// ending at `now_secs`. Whole seconds; the fractions are not lost, they
    /// come with a later call.
    pub fn extra_elite_secs(&self, now_secs: u64, secs: u32) -> u32 {
        let gained = |at: u64| (at as f64 * self.elite_respawn_speedup).floor();
        (gained(now_secs) - gained(now_secs.saturating_sub(secs.into()))) as u32
    }
}

/// Player-visible 「天时灵气看板」 HUD snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkyBoardSnapshot {
    pub period: ActivePeriodInfo,
    pub luck_tide: LuckTideSnapshot,
    pub server_now_ms: u64,
}

/// Per-player dry-streak counters (only increments on manual 华中 kills).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftPityState {
    pub gold_equip_dry: u32,
    pub enhance_gem_dry: u32,
    pub rare_consumable_dry: u32,
}

impl SoftPityState {
    pub fn record_gold_equip(&mut self, hit: bool) {
        if hit {
            self.gold_equip_dry = 0;
        } else {
            self.gold_equip_dry = self.gold_equip_dry.saturating_add(1);
        }
    }

    pub fn record_enhance_gem(&mut self, hit: bool) {
        if hit {
            self.enhance_gem_dry = 0;
        } else {
            self.enhance_gem_dry = self.enhance_gem_dry.saturating_add(1);
        }
    }

    pub fn record_rare_consumable(&mut self, hit: bool) {
        if hit {
            self.rare_consumable_dry = 0;
        } else {
            self.rare_consumable_dry = self.rare_consumable_dry.saturating_add(1);
        }
    }

    fn compute_mult(dry: u32, threshold: u32, batch: u32, step_bonus: f64, max_mult: f64, speedup_pct: i32) -> f64 {
        if dry < threshold || batch == 0 {
            return 1.0;
        }
        let batches = ((dry - threshold) / batch) + 1;
        let eff_step = step_bonus * (1.0 + (speedup_pct.max(0) as f64) / 100.0);
        (1.0 + (batches as f64) * eff_step).min(max_mult)
    }

    pub fn gold_equip_mult(&self, cfg: &DynamicRatesConfig, pity_speedup_pct: i32) -> f64 {
        let sp = &cfg.soft_pity;
        Self::compute_mult(
            self.gold_equip_dry,
            sp.gold_equip_dry_threshold,
            sp.gold_equip_batch_size,
            sp.step_bonus,
            sp.max_multiplier,
            pity_speedup_pct,
        )
    }

    pub fn enhance_gem_mult(&self, cfg: &DynamicRatesConfig, pity_speedup_pct: i32) -> f64 {
        let sp = &cfg.soft_pity;
        Self::compute_mult(
            self.enhance_gem_dry,
            sp.enhance_gem_dry_threshold,
            sp.enhance_gem_batch_size,
            sp.step_bonus,
            sp.max_multiplier,
            pity_speedup_pct,
        )
    }

    pub fn rare_consumable_mult(&self, cfg: &DynamicRatesConfig, pity_speedup_pct: i32) -> f64 {
        let sp = &cfg.soft_pity;
        Self::compute_mult(
            self.rare_consumable_dry,
            sp.rare_consumable_dry_threshold,
            sp.rare_consumable_batch_size,
            sp.step_bonus,
            sp.max_multiplier,
            pity_speedup_pct,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectiveDropMultipliers {
    pub equip_drop_mult: f64,
    pub gold_affix_mult: f64,
    pub enhance_gem_mult: f64,
    pub rare_consumable_mult: f64,
    pub boss_respawn_mult: f64,
}

/// Convert Unix seconds + timezone offset into `(month 1..=12, day 1..=31, weekday 0=Mon..6=Sun, hour 0..=23)`.
fn civil_from_unix_secs(unix_secs: u64, tz_offset_hours: i32) -> (u32, u32, u32, u32) {
    let shifted = (unix_secs as i64) + (tz_offset_hours as i64) * 3600;
    let days = shifted.div_euclid(86_400);
    let secs_of_day = shifted.rem_euclid(86_400) as u32;
    let hour = secs_of_day / 3600;
    // 1970-01-01 was Thursday (3 if Mon=0).
    let weekday = (days + 3).rem_euclid(7) as u32;
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (month, day, weekday, hour)
}

pub fn resolve_calendar_period(now_ms: u64, cfg: &DynamicRatesConfig) -> ActivePeriodInfo {
    let (month, day, weekday, hour) = civil_from_unix_secs(now_ms / 1_000, cfg.timezone_offset_hours);
    let mm_dd = format!("{month:02}-{day:02}");
    if cfg.schedules.holiday.dates_mm_dd.iter().any(|d| d == &mm_dd) {
        let h = &cfg.schedules.holiday;
        return ActivePeriodInfo {
            kind: CalendarPeriodKind::Holiday,
            label: h.label.clone(),
            equip_drop_mult: h.equip_drop_mult,
            gold_affix_mult: h.gold_affix_mult,
            rare_drop_mult: h.rare_drop_mult,
            boss_respawn_mult: h.boss_respawn_mult,
            bonus_beast_token_chance: h.bonus_beast_token_chance,
        };
    }
    if weekday == 5 || weekday == 6 {
        let w = &cfg.schedules.weekend;
        return ActivePeriodInfo {
            kind: CalendarPeriodKind::Weekend,
            label: w.label.clone(),
            equip_drop_mult: w.equip_drop_mult,
            gold_affix_mult: w.gold_affix_mult,
            rare_drop_mult: w.rare_drop_mult,
            boss_respawn_mult: w.boss_respawn_mult,
            bonus_beast_token_chance: w.bonus_beast_token_chance,
        };
    }
    let pt = &cfg.schedules.prime_time;
    if hour >= pt.start_hour && hour < pt.end_hour {
        return ActivePeriodInfo {
            kind: CalendarPeriodKind::PrimeTime,
            label: pt.label.clone(),
            equip_drop_mult: pt.equip_drop_mult,
            gold_affix_mult: pt.gold_affix_mult,
            rare_drop_mult: pt.rare_drop_mult,
            boss_respawn_mult: pt.boss_respawn_mult,
            bonus_beast_token_chance: pt.bonus_beast_token_chance,
        };
    }
    let wd = &cfg.schedules.weekday;
    ActivePeriodInfo {
        kind: CalendarPeriodKind::Weekday,
        label: wd.label.clone(),
        equip_drop_mult: wd.equip_drop_mult,
        gold_affix_mult: wd.gold_affix_mult,
        rare_drop_mult: wd.rare_drop_mult,
        boss_respawn_mult: wd.boss_respawn_mult,
        bonus_beast_token_chance: wd.bonus_beast_token_chance,
    }
}

/// Deterministically select the active 华中 「灵气潮汐」 maps for the current
/// `interval_minutes` window so all server shards & HUD clients agree cleanly.
pub fn resolve_luck_tide(now_ms: u64, cfg: &DynamicRatesConfig) -> LuckTideSnapshot {
    let lt = &cfg.luck_tide;
    let window_ms = lt.interval_minutes.max(1) * 60_000;
    let window_index = now_ms / window_ms;
    let next_rotation_ms = (window_index + 1) * window_ms;
    let n = lt.candidate_maps.len();
    let pick_count = lt.active_map_count.min(n);
    let mut active_maps = Vec::with_capacity(pick_count);
    // SplitMix64-style hash of window_index for uniform non-repeating selection.
    // When selecting 2+ maps from >=4 candidates (ordered mid-low -> high tier),
    // pick the first slot from the lower half and the second from the upper half
    // so both mid-tier and high-tier players always have a suitable tide map.
    let mut seed = window_index.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut used = vec![false; n];
    let split_half = pick_count == 2 && n >= 4;
    while active_maps.len() < pick_count {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let idx = if split_half {
            let mid = n / 2;
            if active_maps.is_empty() {
                (z as usize) % mid
            } else {
                mid + ((z as usize) % (n - mid))
            }
        } else {
            (z as usize) % n
        };
        if !used[idx] {
            used[idx] = true;
            active_maps.push(lt.candidate_maps[idx].clone());
        }
    }
    LuckTideSnapshot {
        window_index,
        active_maps,
        next_rotation_ms,
        gold_affix_mult: lt.gold_affix_mult,
        rare_drop_mult: lt.rare_drop_mult,
        elite_respawn_speedup: lt.elite_respawn_speedup,
    }
}

pub fn build_sky_board_snapshot(now_ms: u64, cfg: &DynamicRatesConfig) -> SkyBoardSnapshot {
    SkyBoardSnapshot {
        period: resolve_calendar_period(now_ms, cfg),
        luck_tide: resolve_luck_tide(now_ms, cfg),
        server_now_ms: now_ms,
    }
}

pub fn compute_effective_multipliers(
    now_ms: u64,
    map_name: &str,
    map_policies: &MapPolicyConfig,
    cfg: &DynamicRatesConfig,
    pity: &SoftPityState,
    pet_equip_drop_bonus_pct: i32,
    pet_pity_speedup_pct: i32,
) -> EffectiveDropMultipliers {
    let period = resolve_calendar_period(now_ms, cfg);
    let tide = resolve_luck_tide(now_ms, cfg);
    let in_tide = tide.is_map_active(map_name);
    let map_entry = map_policies.maps.iter().find(|m| m.map_name == map_name);
    let is_central = map_entry
        .map(|m| m.track == MapTrack::CentralChina)
        .unwrap_or(false);
    let map_equip_mult = map_entry
        .map(|m| m.equip_drop_mult.max(0.1))
        .unwrap_or(map_policies.default_policy.equip_drop_mult.max(0.1));
    let map_gold_mult = map_entry
        .map(|m| m.gold_affix_mult.max(0.1))
        .unwrap_or(map_policies.default_policy.gold_affix_mult.max(0.1));
    let map_rare_mult = map_entry
        .map(|m| m.rare_drop_mult.max(0.1))
        .unwrap_or(map_policies.default_policy.rare_drop_mult.max(0.1));

    let tide_gold = if in_tide { tide.gold_affix_mult } else { 1.0 };
    let tide_rare = if in_tide { tide.rare_drop_mult } else { 1.0 };

    let apply_pity = !cfg.soft_pity.manual_central_only || is_central;
    let pity_gold = if apply_pity {
        pity.gold_equip_mult(cfg, pet_pity_speedup_pct)
    } else {
        1.0
    };
    let pity_gem = if apply_pity {
        pity.enhance_gem_mult(cfg, pet_pity_speedup_pct)
    } else {
        1.0
    };
    let pity_cons = if apply_pity {
        pity.rare_consumable_mult(cfg, pet_pity_speedup_pct)
    } else {
        1.0
    };

    let pet_drop = 1.0 + (pet_equip_drop_bonus_pct.max(0) as f64) / 100.0;
    let cap_rare = cfg.caps.max_rare_drop_multiplier;

    EffectiveDropMultipliers {
        equip_drop_mult: period.equip_drop_mult * map_equip_mult * pet_drop,
        gold_affix_mult: period.gold_affix_mult * map_gold_mult * tide_gold * pity_gold,
        enhance_gem_mult: (period.rare_drop_mult * map_rare_mult * tide_rare * pity_gem)
            .min(cap_rare),
        rare_consumable_mult: (period.rare_drop_mult * map_rare_mult * tide_rare * pity_cons)
            .min(cap_rare),
        boss_respawn_mult: period.boss_respawn_mult,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::config::V3ConfigBundle;
    use std::path::PathBuf;

    fn load_cfg() -> V3ConfigBundle {
        V3ConfigBundle::load_from_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3"),
        )
        .unwrap()
    }

    #[test]
    fn resolves_weekday_primetime_weekend_and_holiday() {
        let cfg = load_cfg();
        // 2026-10-01 12:00 UTC+8 (National Day holiday) = 2026-10-01 04:00 UTC
        let oct1_ms = 1_790_827_200_000_u64;
        let hol = resolve_calendar_period(oct1_ms, &cfg.dynamic_rates);
        assert_eq!(hol.kind, CalendarPeriodKind::Holiday);
        assert_eq!(hol.rare_drop_mult, 2.0);

        // 2026-06-06 (Saturday) 15:00 UTC+8 = 07:00 UTC
        let sat_ms = 1_780_729_200_000_u64;
        let wknd = resolve_calendar_period(sat_ms, &cfg.dynamic_rates);
        assert_eq!(wknd.kind, CalendarPeriodKind::Weekend);
        assert_eq!(wknd.gold_affix_mult, 1.4);

        // 2026-06-03 (Wednesday) 20:30 UTC+8 = 12:30 UTC (prime time)
        let wed_prime_ms = 1_780_489_800_000_u64;
        let pt = resolve_calendar_period(wed_prime_ms, &cfg.dynamic_rates);
        assert_eq!(pt.kind, CalendarPeriodKind::PrimeTime);
        assert_eq!(pt.equip_drop_mult, 1.15);

        // 2026-06-03 (Wednesday) 14:00 UTC+8 = 06:00 UTC (weekday)
        let wed_day_ms = 1_780_466_400_000_u64;
        let wd = resolve_calendar_period(wed_day_ms, &cfg.dynamic_rates);
        assert_eq!(wd.kind, CalendarPeriodKind::Weekday);
        assert_eq!(wd.equip_drop_mult, 1.0);
    }

    #[test]
    fn luck_tide_picks_two_distinct_central_maps_and_rotates() {
        let cfg = load_cfg();
        let t0 = resolve_luck_tide(0, &cfg.dynamic_rates);
        assert_eq!(t0.active_maps.len(), 2);
        assert_ne!(t0.active_maps[0], t0.active_maps[1]);
        assert_eq!(t0.next_rotation_ms, 90 * 60_000);
        let t1 = resolve_luck_tide(90 * 60_000, &cfg.dynamic_rates);
        assert_eq!(t1.window_index, 1);
        assert_eq!(t1.active_maps.len(), 2);
    }

    #[test]
    fn soft_pity_ramps_smoothly_and_resets_on_hit() {
        let cfg = load_cfg();
        let mut pity = SoftPityState::default();
        assert_eq!(pity.gold_equip_mult(&cfg.dynamic_rates, 0), 1.0);
        for _ in 0..80 {
            pity.record_gold_equip(false);
        }
        let ramped = pity.gold_equip_mult(&cfg.dynamic_rates, 0);
        assert!(ramped > 1.15 && ramped <= 2.5);
        // 高乐 passive speeds up pity ramp by 30%.
        let faster = pity.gold_equip_mult(&cfg.dynamic_rates, 30);
        assert!(faster > ramped);
        pity.record_gold_equip(true);
        assert_eq!(pity.gold_equip_dry, 0);
        assert_eq!(pity.gold_equip_mult(&cfg.dynamic_rates, 0), 1.0);
    }
}
