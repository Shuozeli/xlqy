//! Source Assistant.cpp counters: attempts and received quantities are distinct.
use super::{ActivityKind, Phase, PlayerObservation, Runtime, Statistics};
use xlqy3_shared::models::{AssistantNamedCount, AssistantStatistics};

fn add_named(counts: &mut Vec<AssistantNamedCount>, name: &str, amount: u64) {
    if amount == 0 {
        return;
    }
    if let Some(entry) = counts.iter_mut().find(|entry| entry.name == name) {
        entry.amount = entry.amount.saturating_add(amount);
    } else {
        counts.push(AssistantNamedCount {
            name: name.to_owned(),
            amount,
        });
    }
}

fn signed_delta(current: i64, previous: i64) -> i64 {
    (i128::from(current) - i128::from(previous)).clamp(i128::from(i64::MIN), i128::from(i64::MAX))
        as i64
}

impl Runtime {
    /// Live counters are saved even when the source minute-long UI cache is old.
    pub fn export_statistics(&self) -> AssistantStatistics {
        let mut model = super::statistics_to_model(&self.statistics);
        model.sequence = self.presented_statistics.sequence;
        model
    }

    /// Called once at login, never on a Run/Stop transition.
    pub fn restore_statistics(&mut self, saved: &AssistantStatistics) {
        let amounts = |values: &[xlqy3_shared::models::AssistantAmount]| {
            values
                .iter()
                .map(|entry| (entry.stable_id.clone(), entry.amount))
                .collect()
        };
        self.statistics = Statistics {
            running_ms: saved.running_ms,
            combat_ms: saved.combat_ms,
            suspended_ms: saved.suspended_ms,
            deaths: saved.deaths,
            kills: saved.kills,
            experience: saved.experience,
            numen: saved.numen,
            pickup_attempts: saved.pickup_attempts,
            gather_attempts: saved.gather_attempts,
            mining_attempts: saved.mining_attempts,
            skinning_attempts: saved.skinning_attempts,
            named_items: saved.named_items.clone(),
            named_kills: saved.named_kills.clone(),
            named_uses: saved.named_uses.clone(),
            currencies: amounts(&saved.currencies),
            items_gained: amounts(&saved.items_gained),
            items_consumed: amounts(&saved.items_consumed),
            ..Statistics::default()
        };
        self.item_use_attempts = saved
            .named_uses
            .iter()
            .map(|entry| (entry.name.clone(), entry.amount))
            .collect();
        self.presented_statistics = saved.clone();
        self.statistics_refresh_due = false;
        self.seen_item_receipts.clear();
    }

    pub fn reset_statistics_baseline(&mut self, experience: i64, numen: i64) {
        self.statistics_baseline = (experience, numen);
    }

    #[cfg(test)]
    pub(crate) fn statistics_baseline_for_test(&self) -> (i64, i64) {
        self.statistics_baseline
    }

    pub fn clear_statistics_with_baseline(&mut self, experience: i64, numen: i64) {
        self.reset_statistics_baseline(experience, numen);
        self.clear_statistics();
    }

    pub fn presented_statistics(&self) -> &AssistantStatistics {
        &self.presented_statistics
    }

    pub fn refresh_statistics(&mut self) {
        let sequence = self.presented_statistics.sequence.saturating_add(1);
        self.presented_statistics = self.export_statistics();
        self.presented_statistics.sequence = sequence;
        self.statistics_refresh_due = true;
    }

    #[cfg(test)]
    pub fn take_statistics_refresh_due(&mut self) -> bool {
        std::mem::take(&mut self.statistics_refresh_due)
    }

    /// MainLoop counts one second per admitted live callback, not wall time.
    /// Its global m_Timer also advances while stopped/dead; Run never resets it.
    pub(super) fn record_statistics_callback(&mut self, player: &PlayerObservation, timer: u64) {
        if self.phase == Phase::Idle || player.dead {
            return;
        }
        self.statistics.running_ms = self.statistics.running_ms.saturating_add(1_000);
        let (exp, numen) = self.statistics_baseline;
        if exp != 0 {
            self.statistics.experience = self
                .statistics
                .experience
                .saturating_add(signed_delta(player.experience, exp));
        }
        if numen != 0 {
            self.statistics.numen = self
                .statistics
                .numen
                .saturating_add(signed_delta(player.numen, numen));
        }
        self.reset_statistics_baseline(player.experience, player.numen);
        if timer % 60 == 0 {
            self.refresh_statistics();
        }
    }

    pub(super) fn record_observed_kill(&mut self, name: &str) {
        self.statistics.kills = self.statistics.kills.saturating_add(1);
        add_named(&mut self.statistics.named_kills, name, 1);
    }

    pub(super) fn record_activity_attempt(&mut self, activity: ActivityKind) {
        let counter = match activity {
            ActivityKind::Pickup => &mut self.statistics.pickup_attempts,
            ActivityKind::Gather => &mut self.statistics.gather_attempts,
            ActivityKind::Mine => &mut self.statistics.mining_attempts,
            ActivityKind::Skin => &mut self.statistics.skinning_attempts,
            ActivityKind::OpenTreasure | ActivityKind::Combat => return,
        };
        *counter = counter.saturating_add(1);
    }

    /// RecvSpcGetItem counts successful new receipts while running, including
    /// grants unrelated to automation. Inventory resync/moves are not receipts.
    pub(crate) fn record_item_received(&mut self, name: &str, quantity: u64) {
        if self.phase != Phase::Idle {
            add_named(&mut self.statistics.named_items, name, quantity);
        }
    }

    pub(crate) fn record_item_receipt(
        &mut self,
        receipt: &xlqy3_shared::models::SourceItemReceipt,
    ) {
        // Mark stopped receipts too: a delayed copy must not count after Run.
        if self.seen_item_receipts.insert(receipt.id) {
            self.record_item_received(&receipt.name, receipt.quantity);
        }
    }

    pub(super) fn record_named_use_attempt(&mut self, name: &str) {
        add_named(&mut self.statistics.named_uses, name, 1);
    }

    /// Source `AddUseItemStat` follows any assistant `AutoUseItem` call while
    /// running, including medicine, charms, and auto-opened packages.
    pub(crate) fn record_item_use_attempt(&mut self, item_name: &str) {
        if self.phase != Phase::Idle {
            self.record_named_use_attempt(item_name);
            let count = self
                .item_use_attempts
                .entry(item_name.to_owned())
                .or_default();
            *count = count.saturating_add(1);
        }
    }
}
