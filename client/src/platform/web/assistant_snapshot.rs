//! The state of the 仙侣助手 as the server sends it.

use super::*;

/// The server's view of the 仙侣助手. While the window waits for a sync the
/// answer replaces what it shows.
pub(super) fn apply_assistant_snapshot(state: xlqy_wire::AssistantServerState) {
    let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
    let syncing = view.config_editor.syncing;
    let runtime_applied = if syncing {
        view.apply_authoritative_pull(
            state.run_id,
            state.runtime_revision,
            state.config_revision,
            state.phase,
            state.run_checkbox_checked,
            state.reason,
            state.target_entity_id,
            state.current_skill_id,
        )
    } else {
        view.apply_runtime(
            state.run_id,
            state.runtime_revision,
            state.config_revision,
            state.phase,
            state.run_checkbox_checked,
            state.reason,
            state.target_entity_id,
            state.current_skill_id,
        )
    };
    if let Some(statistics) = state.statistics {
        view.apply_statistics(state.run_id, statistics);
    }
    if !runtime_applied {
        return;
    }
    view.observe_snapshot_start(state.run_id, state.started_at_server_ms);
    if let Some(config) = state.validated_config.clone() {
        view.config_revision = state.config_revision;
        let pending = view.config_editor.pending_request_id;
        view.config_editor.apply_server(
            state.config_version,
            state.config_revision,
            config,
        );
        if let Some(request) = pending {
            if !view.config_editor.saving {
                crate::assistant_window::finish(
                    request,
                    !view.config_editor.dirty && !view.config_editor.conflict,
                );
            }
        }
    } else if syncing {
        view.config_editor.cancel_sync("");
    }
}
