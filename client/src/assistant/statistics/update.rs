use crate::assistant::AssistantServerStatus;
use xlqy_core::assistant::statistics::{self, Snapshot, View};

impl AssistantServerStatus {
    pub fn apply_statistics(&mut self, run_id: u64, next: Snapshot) -> bool {
        if !self.synchronized || run_id != self.run_id {
            return false;
        }
        let changed =
            statistics::apply_snapshot(&mut self.statistics.0, &mut self.statistics_ready, next);
        if changed && (self.statistics_pending.is_none() || self.statistics_request_accepted) {
            self.statistics_pending = None;
            self.statistics_request_accepted = false;
            self.statistics_feedback.clear();
        }
        changed
    }

    pub fn statistics_view(&self) -> View {
        statistics::project(
            &self.statistics,
            self.synchronized && self.statistics_ready,
            self.statistics_pending.is_some(),
            &self.statistics_feedback,
        )
    }

    pub fn statistics_receipt(&mut self, request: u64, kind: u8, reason: &str) {
        if self.statistics_pending != Some(request) {
            return;
        }
        // Accepted is followed by an authoritative snapshot. Never clear locally.
        if kind == 0 {
            self.statistics_request_accepted = true;
        } else {
            self.statistics_pending = None;
            self.statistics_request_accepted = false;
            self.statistics_feedback = reason.into();
        }
    }
}
