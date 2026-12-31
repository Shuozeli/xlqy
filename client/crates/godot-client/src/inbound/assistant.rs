//! The state and the settings of the assistant.

use crate::ASSISTANT_SERVER_VIEW;

pub(super) fn dispatch_assistant_snapshot(state: xlqy_wire::AssistantServerState) {
    let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
    let applied = view.apply_runtime(
        state.run_id,
        state.runtime_revision,
        state.config_revision,
        state.phase,
        state.run_checkbox_checked,
        state.reason,
        state.target_entity_id,
        state.current_skill_id,
    );
    if let Some(stats) = state.statistics {
        view.apply_statistics(state.run_id, stats);
    }
    if !applied {
        return;
    }
    view.observe_snapshot_start(state.run_id, state.started_at_server_ms);
    if let Some(cfg) = state.validated_config {
        let finished =
            apply_assistant_config(&mut view, state.config_revision, state.config_version, cfg);
        drop(view);
        if let Some((req_id, ok)) = finished {
            crate::assistant_window::finish(req_id, ok);
        }
    }
}

pub(super) fn apply_assistant_config(
    view: &mut crate::assistant::AssistantServerStatus,
    revision: u64,
    version: u32,
    config: xlqy_wire::AssistantConfigState,
) -> Option<(u64, bool)> {
    if revision < view.config_revision || revision < view.config_editor.server_revision {
        return None;
    }
    view.config_revision = revision;
    let pending = view.config_editor.pending_request_id;
    view.config_editor.apply_server(version, revision, config);
    pending.filter(|_| !view.config_editor.saving).map(|req| {
        (
            req,
            !view.config_editor.dirty && !view.config_editor.conflict,
        )
    })
}
