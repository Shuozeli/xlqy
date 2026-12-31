//! Starting a pull: the server batch, the wheel and the ten cards.

use super::*;

impl GachaWheelState {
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
        stage_center: Place,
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
        stage_center: Place,
    ) {
        let target_slot = resolve_slot_for_outcome(&outcome.item_name, outcome.tier);
        let default_slots = wheel_slots();
        let exact_on_ring = default_slots[target_slot].canonical_item == outcome.item_name;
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
        self.spawn_burst(stage_center, 22, [246, 206, 108], 115.0);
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
        stage_center: Place,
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
        self.spawn_burst(stage_center, 30, [246, 206, 108], 150.0);
        self.phase = GachaPhase::TenPull {
            outcomes,
            flipped,
            next_auto_idx: 0,
            next_auto_at: now + 0.20,
            mythic_burst_at: 0.0,
        };
    }

    pub fn skip_active(&mut self, now: f64, stage_center: Place) {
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

    pub fn flip_ten_card(&mut self, idx: usize, now: f64, card_center: Place) {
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
                    self.spawn_burst(card_center, 10, [104, 206, 196], 75.0)
                }
            }
        }
    }

    pub fn flip_all_ten(&mut self, now: f64, stage_center: Place) {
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
                self.spawn_burst(stage_center, 18, [104, 206, 196], 110.0)
            }
        }
    }

    pub(super) fn finish_into_single_reveal(
        &mut self,
        outcome: GachaOutcomeUiView,
        now: f64,
        stage_center: Place,
    ) {
        match GachaTier::from_u8(outcome.tier) {
            GachaTier::Mythic => self.spawn_mythic_burst(stage_center),
            GachaTier::Rare => self.spawn_rare_burst(stage_center),
            GachaTier::Growth => {
                self.spawn_burst(stage_center, 22, [104, 206, 196], 115.0)
            }
        }
        self.phase = GachaPhase::SingleReveal {
            started_at: now,
            outcome,
        };
    }
}
