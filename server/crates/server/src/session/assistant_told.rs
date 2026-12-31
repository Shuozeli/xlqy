//! What one client knows of its 仙侣助手.
//!
//! While the 仙侣助手 works, every callback (ten a second) offers a whole
//! snapshot: its settings and its lists of kills and loot, which grow to
//! kilobytes. Most of the time the client knows all of it, from the snapshot
//! before and from the small `AssistantStateChanged` after it.

use std::time::{Duration, Instant};

use xlqy3_shared::models::{
    AssistantRuntimePhase, AssistantRuntimeStopReason, AssistantStatistics, S2cMsg,
    StoredAssistantConfig,
};

/// A snapshot without news goes out again after this time.
const AGAIN: Duration = Duration::from_secs(30);

/// What a client still has to be told of a snapshot.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum News {
    Nothing,
    /// Only what [`small`] says.
    Small,
    Whole,
}

#[derive(Default)]
pub(super) struct AssistantTold {
    doing: Option<Doing>,
    rest: Option<Rest>,
}

/// What `AssistantStateChanged` tells as well.
#[derive(Clone, PartialEq)]
struct Doing {
    run_id: u64,
    runtime_revision: u64,
    config_revision: u64,
    phase: AssistantRuntimePhase,
    reason: AssistantRuntimeStopReason,
    target_entity_id: String,
    current_skill_id: String,
    run_checkbox_checked: bool,
}

struct Rest {
    started_at_server_ms: u64,
    config_version: u32,
    config: StoredAssistantConfig,
    statistics: AssistantStatistics,
    at: Instant,
}

impl AssistantTold {
    /// What of `message` the client does not know yet. It is taken to be told
    /// now.
    pub(super) fn news(&mut self, message: &S2cMsg, now: Instant) -> News {
        let S2cMsg::AssistantSnapshot {
            started_at_server_ms,
            config_version,
            validated_config,
            statistics,
            ..
        } = message
        else {
            return News::Whole;
        };
        let next = doing(message);
        let before = std::mem::replace(&mut self.doing, next.clone());
        let rest_known = self.rest.as_ref().is_some_and(|rest| {
            now.saturating_duration_since(rest.at) < AGAIN
                && rest.started_at_server_ms == *started_at_server_ms
                && rest.config_version == *config_version
                && rest.statistics == *statistics
                && rest.config == *validated_config
        });
        if let (true, Some(before), Some(next)) = (rest_known, before, next) {
            if before == next {
                return News::Nothing;
            }
            if before.is_a_step_before(&next) {
                return News::Small;
            }
        }
        self.rest = Some(Rest {
            started_at_server_ms: *started_at_server_ms,
            config_version: *config_version,
            config: validated_config.clone(),
            statistics: statistics.clone(),
            at: now,
        });
        News::Whole
    }

    /// Any other `message` goes out.
    pub(super) fn sent(&mut self, message: &S2cMsg) {
        match message {
            S2cMsg::AssistantStateChanged { .. } => self.doing = doing(message),
            // The answer to a setting or an order: the whole follows at once.
            S2cMsg::AssistantControlResult { .. } | S2cMsg::AssistantConfigChanged { .. } => {
                *self = Self::default();
            }
            _ => {}
        }
    }

    /// The client asked for the whole.
    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }
}

impl Doing {
    /// Whether it is the same work with another phase, target or skill. A
    /// start, a stop and a setting have a revision of their own.
    fn is_a_step_before(&self, next: &Self) -> bool {
        self.run_id == next.run_id
            && self.runtime_revision == next.runtime_revision
            && self.config_revision == next.config_revision
            && self.reason == next.reason
            && self.run_checkbox_checked == next.run_checkbox_checked
    }
}

/// The small message with what the snapshot `message` says about the work.
pub(super) fn small(message: S2cMsg, now_ms: u64) -> S2cMsg {
    match message {
        S2cMsg::AssistantSnapshot {
            run_id,
            runtime_revision,
            config_revision,
            phase,
            reason,
            target_entity_id,
            current_skill_id,
            run_checkbox_checked,
            ..
        } => S2cMsg::AssistantStateChanged {
            run_id,
            runtime_revision,
            config_revision,
            phase,
            reason,
            target_entity_id,
            current_skill_id,
            changed_at_server_ms: now_ms,
            run_checkbox_checked,
        },
        other => other,
    }
}

fn doing(message: &S2cMsg) -> Option<Doing> {
    match message {
        S2cMsg::AssistantSnapshot {
            run_id,
            runtime_revision,
            config_revision,
            phase,
            reason,
            target_entity_id,
            current_skill_id,
            run_checkbox_checked,
            ..
        }
        | S2cMsg::AssistantStateChanged {
            run_id,
            runtime_revision,
            config_revision,
            phase,
            reason,
            target_entity_id,
            current_skill_id,
            run_checkbox_checked,
            ..
        } => Some(Doing {
            run_id: *run_id,
            runtime_revision: *runtime_revision,
            config_revision: *config_revision,
            phase: *phase,
            reason: *reason,
            target_entity_id: target_entity_id.clone(),
            current_skill_id: current_skill_id.clone(),
            run_checkbox_checked: *run_checkbox_checked,
        }),
        _ => None,
    }
}

#[cfg(test)]
#[path = "assistant_told_tests.rs"]
mod tests;
