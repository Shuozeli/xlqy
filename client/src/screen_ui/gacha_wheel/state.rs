//! Pure-CPU 60fps animation state machine, easing functions, particle system,
//! shockwave rings, and damped screen shake for the Scheme A 16-slot gacha UI.
//!
//! Zero GPU compute shaders required — runs identically on Native Desktop,
//! WebGL2 WASM, and `EguiSoftwareRenderer` headless snapshot tests.

use std::f32::consts::TAU;

use bevy_egui::egui::{self, Color32, Pos2};
use xlqy_core::v3_ui::{GachaOutcomeUiView, GachaWheelUiView};

use super::catalog::{resolve_slot_for_outcome, wheel_slots, GachaTier};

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
    pub color: Color32,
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
    pub color: Color32,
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
    fn next_f32(&mut self) -> f32 {
        // Fast deterministic SplitMix64 for particle trajectories (zero RNG lock).
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / ((1u32 << 24) as f32)
    }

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

    /// Mark a pull request as in-flight with a timestamp so a dropped packet
    /// or server refusal can never permanently lock the pull buttons.
    pub fn begin_pending(&mut self, pulls: u8, now: f64) {
        self.pending_pulls = pulls;
        self.pending_started_at = now;
    }

    /// Observe authoritative server `GachaWheelUiView` and launch spin/ten-pull
    /// animation whenever a fresh `pull_seq` arrives. Unlocks `pending_pulls`
    /// immediately on server refusal (`server_ok == false`) or 5s timeout.
    pub fn sync_server_state(
        &mut self,
        view: &GachaWheelUiView,
        server_ok: bool,
        now: f64,
        stage_center: Pos2,
    ) {
        if !self.initialized {
            self.initialized = true;
            if self.pending_pulls == 0 {
                self.last_seen_pull_seq = view.pull_seq;
                return;
            }
        }
        if view.pull_seq > self.last_seen_pull_seq && !view.last_batch.is_empty() {
            self.last_seen_pull_seq = view.pull_seq;
            self.pending_pulls = 0;
            for item in &view.last_batch {
                self.history.insert(0, item.clone());
            }
            self.history.truncate(60);

            if view.last_batch.len() == 1 {
                self.start_single_spin(view.last_batch[0].clone(), now, stage_center);
            } else {
                self.start_ten_pull(view.last_batch.clone(), now, stage_center);
            }
            return;
        }
        if self.pending_pulls > 0
            && (!server_ok || (now - self.pending_started_at) >= 5.0)
        {
            self.pending_pulls = 0;
        }
    }

    pub fn start_single_spin(
        &mut self,
        outcome: GachaOutcomeUiView,
        now: f64,
        stage_center: Pos2,
    ) {
        let target_slot = resolve_slot_for_outcome(&outcome.item_name, outcome.tier);
        let default_slots = wheel_slots();
        let exact_on_ring = default_slots[target_slot].canonical_item == outcome.item_name
            || default_slots[target_slot].short_label == outcome.item_name;
        self.slot_override = if exact_on_ring {
            None
        } else {
            Some((
                target_slot,
                outcome.item_name.clone(),
                GachaTier::from_u8(outcome.tier),
            ))
        };

        if self.skip_animation {
            self.cursor_slot = target_slot;
            self.trail_1 = None;
            self.trail_2 = None;
            self.lock_on_highlight = true;
            self.finish_into_single_reveal(outcome, now, stage_center);
            return;
        }

        let start_slot = self.cursor_slot % 16;
        let is_mythic = GachaTier::from_u8(outcome.tier) == GachaTier::Mythic;
        let delta = (target_slot + 16 - start_slot) % 16;
        let laps = if is_mythic { 4 } else { 3 };
        let total_steps = laps * 16 + delta;
        let spin_secs = if is_mythic { 2.75 } else { 2.35 };
        let step_times = build_step_timeline(total_steps, spin_secs);

        self.lock_on_highlight = false;
        self.spawn_burst(stage_center, 22, Color32::from_rgb(246, 206, 108), 115.0);
        self.phase = GachaPhase::Spinning {
            started_at: now,
            charge_secs: 0.24,
            start_slot,
            total_steps,
            step_times,
            target_slot,
            outcome,
            lock_on_secs: if is_mythic { 0.65 } else { 0.42 },
            lock_burst_fired: false,
        };
    }

    pub fn start_ten_pull(
        &mut self,
        outcomes: Vec<GachaOutcomeUiView>,
        now: f64,
        stage_center: Pos2,
    ) {
        self.slot_override = None;
        let mut flipped = [false; 10];
        let has_mythic = outcomes.iter().any(|o| o.tier == 2);
        let has_rare = outcomes.iter().any(|o| o.tier == 1);
        if self.skip_animation {
            for f in flipped.iter_mut().take(outcomes.len()) {
                *f = true;
            }
            if has_mythic {
                self.spawn_mythic_burst(stage_center);
            } else if has_rare {
                self.spawn_rare_burst(stage_center);
            }
            self.phase = GachaPhase::TenPull {
                outcomes,
                flipped,
                next_auto_idx: 10,
                next_auto_at: now,
                mythic_burst_at: if has_mythic { now } else { 0.0 },
            };
            return;
        }
        self.spawn_burst(stage_center, 30, Color32::from_rgb(246, 206, 108), 150.0);
        self.phase = GachaPhase::TenPull {
            outcomes,
            flipped,
            next_auto_idx: 0,
            next_auto_at: now + 0.20,
            mythic_burst_at: 0.0,
        };
    }

    pub fn skip_active(&mut self, now: f64, stage_center: Pos2) {
        let phase = std::mem::take(&mut self.phase);
        match phase {
            GachaPhase::Spinning {
                target_slot,
                outcome,
                ..
            } => {
                self.cursor_slot = target_slot;
                self.trail_1 = None;
                self.trail_2 = None;
                self.lock_on_highlight = true;
                self.finish_into_single_reveal(outcome, now, stage_center);
            }
            other => {
                self.phase = other;
            }
        }
    }

    pub fn flip_ten_card(&mut self, idx: usize, now: f64, card_center: Pos2) {
        let mut trigger_tier = None;
        if let GachaPhase::TenPull {
            outcomes,
            flipped,
            mythic_burst_at,
            ..
        } = &mut self.phase
        {
            if idx < outcomes.len() && idx < 10 && !flipped[idx] {
                flipped[idx] = true;
                trigger_tier = Some(outcomes[idx].tier);
                if outcomes[idx].tier == 2 {
                    *mythic_burst_at = now;
                }
            }
        }
        if let Some(t) = trigger_tier {
            match GachaTier::from_u8(t) {
                GachaTier::Mythic => self.spawn_mythic_burst(card_center),
                GachaTier::Rare => self.spawn_rare_burst(card_center),
                GachaTier::Growth => {
                    self.spawn_burst(card_center, 10, Color32::from_rgb(104, 206, 196), 75.0)
                }
            }
        }
    }

    pub fn flip_all_ten(&mut self, now: f64, stage_center: Pos2) {
        let mut best_tier = 0u8;
        if let GachaPhase::TenPull {
            outcomes,
            flipped,
            next_auto_idx,
            mythic_burst_at,
            ..
        } = &mut self.phase
        {
            for (i, o) in outcomes.iter().take(10).enumerate() {
                if !flipped[i] {
                    flipped[i] = true;
                    best_tier = best_tier.max(o.tier);
                }
            }
            *next_auto_idx = 10;
            if best_tier == 2 {
                *mythic_burst_at = now;
            }
        }
        match GachaTier::from_u8(best_tier) {
            GachaTier::Mythic => self.spawn_mythic_burst(stage_center),
            GachaTier::Rare => self.spawn_rare_burst(stage_center),
            GachaTier::Growth => {
                self.spawn_burst(stage_center, 18, Color32::from_rgb(104, 206, 196), 110.0)
            }
        }
    }

    fn finish_into_single_reveal(
        &mut self,
        outcome: GachaOutcomeUiView,
        now: f64,
        stage_center: Pos2,
    ) {
        match GachaTier::from_u8(outcome.tier) {
            GachaTier::Mythic => self.spawn_mythic_burst(stage_center),
            GachaTier::Rare => self.spawn_rare_burst(stage_center),
            GachaTier::Growth => {
                self.spawn_burst(stage_center, 22, Color32::from_rgb(104, 206, 196), 115.0)
            }
        }
        self.phase = GachaPhase::SingleReveal {
            started_at: now,
            outcome,
        };
    }

    pub fn spawn_mythic_burst(&mut self, origin: Pos2) {
        self.shake_power = 7.5;
        self.spawn_burst(origin, 72, Color32::from_rgb(255, 224, 118), 235.0);
        self.spawn_burst(origin, 44, Color32::from_rgb(255, 168, 56), 175.0);
        self.shockwaves.push(Shockwave {
            x: origin.x,
            y: origin.y,
            r: 12.0,
            max_r: 230.0,
            life: 0.0,
            max_life: 0.65,
            color: Color32::from_rgb(255, 224, 118),
        });
        self.shockwaves.push(Shockwave {
            x: origin.x,
            y: origin.y,
            r: 8.0,
            max_r: 165.0,
            life: 0.0,
            max_life: 0.45,
            color: Color32::from_rgb(255, 248, 210),
        });
    }

    pub fn spawn_rare_burst(&mut self, origin: Pos2) {
        self.shake_power = 3.2;
        self.spawn_burst(origin, 46, Color32::from_rgb(206, 152, 255), 185.0);
        self.shockwaves.push(Shockwave {
            x: origin.x,
            y: origin.y,
            r: 10.0,
            max_r: 155.0,
            life: 0.0,
            max_life: 0.52,
            color: Color32::from_rgb(198, 144, 248),
        });
    }

    pub fn spawn_burst(&mut self, origin: Pos2, count: usize, color: Color32, max_speed: f32) {
        let cap = 160usize;
        for _ in 0..count {
            if self.particles.len() >= cap {
                self.particles.remove(0);
            }
            let ang = self.next_f32() * TAU;
            let spd = (0.28 + 0.72 * self.next_f32()) * max_speed;
            let life = 0.45 + 0.55 * self.next_f32();
            let size = 2.0 + 3.2 * self.next_f32();
            let gravity = 120.0 + 90.0 * self.next_f32();
            self.particles.push(Particle {
                x: origin.x,
                y: origin.y,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd - 24.0,
                size,
                life: 0.0,
                max_life: life,
                color,
                gravity,
            });
        }
    }

    /// Advance animation state, auto-flip cards, particle physics, and screen shake.
    pub fn tick(&mut self, now: f64, stage_center: Pos2) {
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
                    self.spawn_burst(stage_center, 24, Color32::from_rgb(104, 206, 196), 125.0)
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

    pub fn shake_offset(&self, now: f64) -> egui::Vec2 {
        if self.shake_power <= 0.08 {
            return egui::Vec2::ZERO;
        }
        let t = now as f32 * 52.0;
        egui::vec2(t.sin() * self.shake_power, (t * 1.37).cos() * self.shake_power)
    }
}
