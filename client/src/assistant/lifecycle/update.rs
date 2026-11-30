use crate::assistant::{AssistantPhase, AssistantServerStatus};
use xlqy_core::assistant::lifecycle::{transition, Decision, Notice, Observation, Source};

impl AssistantServerStatus {
    pub fn apply_change(&mut self, state: xlqy_wire::AssistantServerState) -> Option<Notice> {
        match self.apply_observation(
            if state.phase == 12 {
                Source::ExchangeStart
            } else if state.reason == 1 {
                Source::UserStop
            } else {
                Source::Change
            },
            state.run_id,
            state.runtime_revision,
            state.config_revision,
            state.phase,
            state.run_checkbox_checked,
            state.reason,
            state.target_entity_id,
            state.current_skill_id,
        ) {
            Decision::Apply(notice) => notice,
            Decision::Ignore => None,
        }
    }

    pub(in crate::assistant) fn apply_observation(
        &mut self,
        source: Source,
        run_id: u64,
        revision: u64,
        config_revision: u64,
        phase: u8,
        run_checkbox_checked: bool,
        reason: u8,
        target: String,
        skill: String,
    ) -> Decision {
        let phase = AssistantPhase::from_wire(phase);
        if phase == AssistantPhase::Unknown {
            return Decision::Ignore;
        }
        let previous = self.synchronized.then_some(Observation {
            run_id: self.run_id,
            revision: self.runtime_revision,
            running: self.phase.is_running(),
        });
        let next = Observation {
            run_id,
            revision,
            running: phase.is_running(),
        };
        let decision = transition(previous, next, source);
        if decision == Decision::Ignore {
            return decision;
        }
        if self.run_id != run_id {
            self.started_at_server_ms = None;
        }
        self.synchronized = true;
        self.run_id = run_id;
        self.runtime_revision = revision;
        self.config_revision = self.config_revision.max(config_revision);
        self.phase = phase;
        self.run_checkbox_checked = run_checkbox_checked;
        self.stop_reason = super::super::status::AssistantStopReason::from_wire(reason);
        self.target_entity_id = target;
        self.current_skill_id = skill;
        decision
    }

    pub fn apply_control_receipt(&mut self, request: u64, kind: u8, reason: String) {
        self.statistics_receipt(request, kind, &reason);
        // A receipt carries no phase. Advancing the observed runtime clock here
        // could swallow the immediately following state edge or roll it back.
        self.last_control_kind = kind;
        self.last_control_reason = reason;
        self.config_editor
            .apply_control_result(request, kind, &self.last_control_reason);
    }
}
