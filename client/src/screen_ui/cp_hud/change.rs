//! When the combat power changes, what is celebrated and how far the
//! celebration is. The phone reads this file too.

use xlqy_core::v3_ui::{CombatPowerUiView, MapRecUiView};

pub const SURGE_DURATION: f64 = 2.75;
pub const DROP_DURATION: f64 = 1.15;
const COALESCE_WINDOW: f64 = 0.55;

#[derive(Clone, Debug)]
pub struct ActiveCpDelta {
    pub started_at: f64,
    pub from_cp: u64,
    pub to_cp: u64,
    pub delta: i64,
    pub milestone_text: Option<String>,
}

#[derive(Default)]
pub struct CpSurgeRuntime {
    initialized: bool,
    last_cp: u64,
    last_tier: u8,
    pub active: Option<ActiveCpDelta>,
    emblem_pulse_until: f64,
}

impl CpSurgeRuntime {
    /// Observe authoritative Combat Power & best recommended map each frame.
    pub fn observe(
        &mut self,
        cp: &CombatPowerUiView,
        recs: &[MapRecUiView],
        now: f64,
    ) {
        if cp.total_cp == 0 {
            return;
        }
        let new_tier = cp_tier_for(cp.total_cp);
        if !self.initialized {
            self.initialized = true;
            self.last_cp = cp.total_cp;
            self.last_tier = new_tier;
            return;
        }
        if cp.total_cp == self.last_cp {
            return;
        }

        let prev_cp = self.last_cp;
        let prev_tier = self.last_tier;
        self.last_cp = cp.total_cp;
        self.last_tier = new_tier;

        let milestone = if new_tier > prev_tier {
            let best_map = recs
                .iter()
                .rev()
                .find(|m| m.status_code == 1 && m.land_scroll_selectable)
                .map(|m| m.map_name.as_str())
                .unwrap_or("");
            if best_map.is_empty() {
                Some(xlqy_core::tr!("境界突破 · {}！", cp.realm_label))
            } else {
                Some(xlqy_core::tr!(
                    "境界突破 · {} · 已达「{}」推荐战力！",
                    cp.realm_label,
                    xlqy_core::i18n::display_name(best_map)
                ))
            }
        } else {
            None
        };

        // Coalesce rapid multi-slot changes into one clean continuous roll
        if let Some(existing) = self.active.as_mut() {
            let same_sign = (existing.delta > 0) == (cp.total_cp > prev_cp);
            if same_sign && now - existing.started_at < COALESCE_WINDOW {
                existing.to_cp = cp.total_cp;
                existing.delta = cp.total_cp as i64 - existing.from_cp as i64;
                if milestone.is_some() {
                    existing.milestone_text = milestone;
                }
                self.emblem_pulse_until = now + SURGE_DURATION;
                return;
            }
        }

        self.active = Some(ActiveCpDelta {
            started_at: now,
            from_cp: prev_cp,
            to_cp: cp.total_cp,
            delta: cp.total_cp as i64 - prev_cp as i64,
            milestone_text: milestone,
        });
        if cp.total_cp > prev_cp {
            self.emblem_pulse_until = now + SURGE_DURATION;
        }
    }

    /// Return the currently animated display CP for the top-left emblem.
    pub fn displayed_cp(&self, authoritative_cp: u64, now: f64) -> u64 {
        let Some(act) = self.active.as_ref() else {
            return authoritative_cp;
        };
        if act.delta <= 0 {
            return authoritative_cp;
        }
        let age = (now - act.started_at).max(0.0);
        if age >= SURGE_DURATION {
            return authoritative_cp;
        }
        let roll_u = ((age - 0.16) / 1.18).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - roll_u).powi(4);
        let cur = act.from_cp as f64 + (act.delta as f64) * ease;
        cur.round().max(0.0) as u64
    }

    pub fn emblem_pulsing(&self, now: f64) -> bool {
        now < self.emblem_pulse_until
    }

    #[allow(dead_code)]
    pub fn is_active(&self, now: f64) -> bool {
        self.active.as_ref().is_some_and(|a| {
            let dur = if a.delta > 0 { SURGE_DURATION } else { DROP_DURATION };
            now - a.started_at < dur
        })
    }
}

/// Where the celebration of a gain stands `age` seconds after it began.
pub struct Moment {
    /// The number shown while it rolls up.
    pub shown_cp: u64,
    /// The words slam in and give a small punch when the number stands still.
    pub scale: f32,
    pub alpha: f32,
    /// Upwards at the end, in pixels of the original screen.
    pub lift: f32,
}

impl ActiveCpDelta {
    pub fn moment(&self, age: f64) -> Moment {
        let age_f = age as f32;
        let slam = if age_f < 0.46 {
            1.0 + 1.05 * (-10.5 * age_f).exp() * (21.0 * age_f).cos()
        } else {
            1.0
        };
        let roll_u = ((age - 0.16) / 1.18).clamp(0.0, 1.0);
        let ease_quart = 1.0 - (1.0 - roll_u).powi(4);
        let shown_cp = (self.from_cp as f64 + (self.delta as f64) * ease_quart).round().max(0.0) as u64;
        let lock_punch = if age_f > 1.32 && age_f < 1.72 {
            let lu = (age_f - 1.32) / 0.40;
            1.0 + 0.15 * (lu * std::f32::consts::PI).sin() * (1.0 - lu * 0.5)
        } else {
            1.0
        };
        let exit_u = ((age_f - 2.18) / 0.57).clamp(0.0, 1.0);
        Moment {
            shown_cp,
            scale: slam * lock_punch,
            alpha: (1.0 - exit_u * exit_u).clamp(0.0, 1.0),
            lift: exit_u * 20.0,
        }
    }
}

pub fn cp_tier_for(cp: u64) -> u8 {
    if cp >= 180_000 {
        3
    } else if cp >= 52_000 {
        2
    } else if cp >= 10_000 {
        1
    } else {
        0
    }
}
