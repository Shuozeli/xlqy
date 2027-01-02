//! Pure-CPU 60fps animation state machine, easing functions, particle system,
//! shockwave rings, and damped screen shake for the Scheme A 16-slot gacha UI.
//!
//! Zero GPU compute shaders required — runs identically on Native Desktop,
//! WebGL2 WASM, and `EguiSoftwareRenderer` headless snapshot tests. The phone
//! reads this file too, so it knows nothing of egui.

use std::f32::consts::TAU;

use xlqy_core::v3_ui::{
    resolve_slot_for_outcome, wheel_slots, GachaOutcomeUiView, GachaTier, GachaWheelUiView,
};

#[path = "state/particles.rs"]
mod particles;
#[path = "state/spin.rs"]
mod spin;

/// A place on the screen, in pixels.
pub type Place = [f32; 2];
pub type Rgb = [u8; 3];

/// Build explicit cumulative arrival times (`len == total_steps + 1`, `times[0] == 0.0`,
/// `times[total_steps] == target_secs`) for arcade-crisp deceleration without ever
/// stalling on `target_slot - 1` like `floor(QuartOut * N)` does.
pub fn build_step_timeline(total_steps: usize, target_secs: f32) -> Vec<f32> {
    let mut weights = Vec::with_capacity(total_steps);
    let launch = [2.2_f32, 1.5, 1.15];
    let decel = [1.25_f32, 1.55, 1.95, 2.45, 3.05, 3.8, 4.7, 5.8, 7.2, 8.8];
    for step in 1..=total_steps {
        let rem = total_steps - step; // 0 = final tick landing directly onto target_slot
        let w = if step <= 3 {
            launch[step - 1]
        } else if rem >= decel.len() {
            1.0
        } else {
            decel[decel.len() - 1 - rem]
        };
        weights.push(w);
    }
    let sum: f32 = weights.iter().sum::<f32>().max(0.001);
    let scale = target_secs / sum;
    let mut times = Vec::with_capacity(total_steps + 1);
    times.push(0.0);
    let mut acc = 0.0;
    for w in weights {
        acc += w * scale;
        times.push(acc);
    }
    times
}

/// `EaseFunction::QuartOut`: snappy launch with long suspenseful creep at the end.
pub fn ease_quart_out(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u * u
}

/// `EaseFunction::BackOut`: elastic spring overshoot for climax reveal cards.
pub fn ease_back_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.70158_f32;
    let c3 = c1 + 1.0;
    let u = t - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub size: f32,
    pub life: f32,
    pub max_life: f32,
    pub color: Rgb,
    pub gravity: f32,
}

#[derive(Debug, Clone)]
pub struct Shockwave {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub max_r: f32,
    pub life: f32,
    pub max_life: f32,
    pub color: Rgb,
}

#[derive(Debug, Clone)]
pub enum GachaPhase {
    Idle,
    Spinning {
        started_at: f64,
        charge_secs: f32,
        start_slot: usize,
        total_steps: usize,
        /// Exact cumulative arrival timestamps for steps `0..=total_steps`.
        step_times: Vec<f32>,
        target_slot: usize,
        outcome: GachaOutcomeUiView,
        /// Visible lock-on duration directly ON `target_slot` before opening reveal modal.
        lock_on_secs: f32,
        lock_burst_fired: bool,
    },
    SingleReveal {
        started_at: f64,
        outcome: GachaOutcomeUiView,
    },
    TenPull {
        outcomes: Vec<GachaOutcomeUiView>,
        flipped: [bool; 10],
        next_auto_idx: usize,
        next_auto_at: f64,
        mythic_burst_at: f64,
    },
}

impl Default for GachaPhase {
    fn default() -> Self {
        Self::Idle
    }
}

pub struct GachaWheelState {
    pub phase: GachaPhase,
    pub cursor_slot: usize,
    pub trail_1: Option<usize>,
    pub trail_2: Option<usize>,
    /// True once the cursor has ticked onto the exact winning slot and is holding
    /// the celebratory lock-on burst right before opening the reveal modal.
    pub lock_on_highlight: bool,
    /// When the server rolls an item from `data/v3` pets & gacha pool that isn't one of
    /// the 16 default labels on the ring (e.g. one of the other 11 Rare pets or `极品高乐`),
    /// temporarily project that exact item & sprite onto `target_slot` so the ring stop
    /// slot and awarded item ALWAYS match 1:1.
    pub slot_override: Option<(usize, String, GachaTier)>,
    pub hovered_slot: Option<usize>,
    pub skip_animation: bool,
    pub rates_modal_open: bool,
    pub history_modal_open: bool,
    pub open_titles_requested: bool,
    pub open_wardrobe_requested: bool,
    pub initialized: bool,
    pub last_seen_pull_seq: u64,
    pub pending_pulls: u8,
    pub pending_started_at: f64,
    pub history: Vec<GachaOutcomeUiView>,
    pub particles: Vec<Particle>,
    pub shockwaves: Vec<Shockwave>,
    pub shake_power: f32,
    pub last_tick_time: f64,
    rng_state: u64,
}

impl Default for GachaWheelState {
    fn default() -> Self {
        Self {
            phase: GachaPhase::Idle,
            cursor_slot: 0,
            trail_1: None,
            trail_2: None,
            lock_on_highlight: false,
            slot_override: None,
            hovered_slot: None,
            skip_animation: false,
            rates_modal_open: false,
            history_modal_open: false,
            open_titles_requested: false,
            open_wardrobe_requested: false,
            initialized: false,
            last_seen_pull_seq: 0,
            pending_pulls: 0,
            pending_started_at: 0.0,
            history: Vec::new(),
            particles: Vec::new(),
            shockwaves: Vec::new(),
            shake_power: 0.0,
            last_tick_time: 0.0,
            rng_state: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

impl GachaWheelState {
    pub fn is_spinning(&self) -> bool {
        matches!(self.phase, GachaPhase::Spinning { .. })
    }

    pub fn is_animating(&self, now: f64) -> bool {
        if !self.particles.is_empty() || !self.shockwaves.is_empty() || self.shake_power > 0.15 {
            return true;
        }
        match &self.phase {
            GachaPhase::Idle => false,
            GachaPhase::Spinning { .. } => true,
            GachaPhase::SingleReveal { started_at, .. } => (now - *started_at) < 1.2,
            GachaPhase::TenPull { flipped, outcomes, .. } => {
                flipped.iter().take(outcomes.len()).any(|f| !*f)
            }
        }
    }

    /// Advance animation state, auto-flip cards, particle physics, and screen shake.
    pub fn tick(&mut self, now: f64, stage_center: Place) {
        let dt = if self.last_tick_time <= 0.0 || now < self.last_tick_time {
            1.0 / 60.0
        } else {
            ((now - self.last_tick_time) as f32).clamp(0.0, 0.05)
        };
        self.last_tick_time = now;

        // 1. Advance spinning state machine
        let mut complete_outcome: Option<GachaOutcomeUiView> = None;
        let mut fire_lock_burst: Option<GachaTier> = None;
        let mut fire_ten_card: Option<usize> = None;

        match &mut self.phase {
            GachaPhase::Spinning {
                started_at,
                charge_secs,
                start_slot,
                total_steps,
                step_times,
                target_slot,
                outcome,
                lock_on_secs,
                lock_burst_fired,
            } => {
                let elapsed = (now - *started_at) as f32;
                let spin_dur = *step_times.last().unwrap_or(&0.0);
                let spin_end = *charge_secs + spin_dur;
                let reveal_at = spin_end + *lock_on_secs;

                if elapsed < *charge_secs {
                    self.cursor_slot = *start_slot;
                    self.trail_1 = None;
                    self.trail_2 = None;
                    self.lock_on_highlight = false;
                } else if elapsed < spin_end {
                    let spin_elapsed = elapsed - *charge_secs;
                    // Find highest step index k whose arrival time <= spin_elapsed (strictly < total_steps until spin_end).
                    let step = step_times
                        .partition_point(|&t| t <= spin_elapsed)
                        .saturating_sub(1)
                        .min(total_steps.saturating_sub(1));
                    let cur = (*start_slot + step) % 16;
                    let remaining = total_steps.saturating_sub(step);
                    self.cursor_slot = cur;
                    self.trail_1 = (step >= 1 && remaining > 2).then_some((cur + 15) % 16);
                    self.trail_2 = (step >= 2 && remaining > 5).then_some((cur + 14) % 16);
                    self.lock_on_highlight = false;
                } else if elapsed < reveal_at {
                    // Landed dead-on `target_slot` — lock visibly with tier burst before reveal modal!
                    self.cursor_slot = *target_slot;
                    self.trail_1 = None;
                    self.trail_2 = None;
                    self.lock_on_highlight = true;
                    if !*lock_burst_fired {
                        *lock_burst_fired = true;
                        fire_lock_burst = Some(GachaTier::from_u8(outcome.tier));
                    }
                } else {
                    self.cursor_slot = *target_slot;
                    self.trail_1 = None;
                    self.trail_2 = None;
                    self.lock_on_highlight = true;
                    complete_outcome = Some(outcome.clone());
                }
            }
            GachaPhase::TenPull {
                outcomes,
                flipped,
                next_auto_idx,
                next_auto_at,
                ..
            } => {
                while *next_auto_idx < outcomes.len().min(10) && flipped[*next_auto_idx] {
                    *next_auto_idx += 1;
                }
                if *next_auto_idx < outcomes.len().min(10) && now >= *next_auto_at {
                    let idx = *next_auto_idx;
                    let is_mythic = outcomes[idx].tier == 2;
                    let is_rare = outcomes[idx].tier == 1;
                    *next_auto_idx += 1;
                    *next_auto_at = now + if is_mythic {
                        0.68
                    } else if is_rare {
                        0.32
                    } else {
                        0.15
                    };
                    fire_ten_card = Some(idx);
                }
            }
            _ => {}
        }

        if let Some(tier) = fire_lock_burst {
            match tier {
                GachaTier::Mythic => self.spawn_mythic_burst(stage_center),
                GachaTier::Rare => self.spawn_rare_burst(stage_center),
                GachaTier::Growth => {
                    self.spawn_burst(stage_center, 24, [104, 206, 196], 125.0)
                }
            }
        }
        if let Some(outcome) = complete_outcome {
            self.finish_into_single_reveal(outcome, now, stage_center);
        }
        if let Some(idx) = fire_ten_card {
            self.flip_ten_card(idx, now, stage_center);
        }

        // 2. Integrate particles, shockwaves, and damped screen shake
        for p in &mut self.particles {
            p.life += dt;
            p.vy += p.gravity * dt;
            p.vx *= 1.0 - 1.4 * dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
        }
        self.particles.retain(|p| p.life < p.max_life);

        for sw in &mut self.shockwaves {
            sw.life += dt;
            let t = (sw.life / sw.max_life).clamp(0.0, 1.0);
            sw.r = 12.0 + (sw.max_r - 12.0) * ease_quart_out(t);
        }
        self.shockwaves.retain(|sw| sw.life < sw.max_life);

        self.shake_power *= (-9.0 * dt).exp();
        if self.shake_power < 0.08 {
            self.shake_power = 0.0;
        }
    }

    pub fn shake_offset(&self, now: f64) -> Place {
        if self.shake_power <= 0.08 {
            return [0.0, 0.0];
        }
        let t = now as f32 * 52.0;
        [t.sin() * self.shake_power, (t * 1.37).cos() * self.shake_power]
    }
}
