//! Authoritative assistant replies for the native desktop client.
//! The screen consumes the same typed status and UI events as the web client.

use std::sync::atomic::Ordering;

use crate::{
    assistant::AssistantServerStatus, ASSISTANT_SERVER_VIEW, FBS_WORLD, FBS_WORLD_REVISION,
};

type ApplyFinished = Option<(u64, bool)>;

pub(super) fn snapshot(state: xlqy_wire::AssistantServerState) {
    let finished = apply_snapshot(&mut ASSISTANT_SERVER_VIEW.lock().unwrap(), state);
    publish_finished(finished);
}

fn apply_snapshot(
    view: &mut AssistantServerStatus,
    state: xlqy_wire::AssistantServerState,
) -> ApplyFinished {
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
    // A first snapshot establishes the run baseline, so its statistics are
    // eligible immediately. A stale snapshot cannot replace runtime/config.
    if let Some(statistics) = state.statistics {
        view.apply_statistics(state.run_id, statistics);
    }
    if !runtime_applied {
        return None;
    }
    view.observe_snapshot_start(state.run_id, state.started_at_server_ms);
    let Some(config) = state.validated_config else {
        if syncing {
            view.config_editor.cancel_sync("");
        }
        return None;
    };
    if syncing {
        view.config_revision = state.config_revision;
        view.config_editor
            .apply_server(state.config_version, state.config_revision, config);
        return None;
    }
    apply_config(view, state.config_revision, state.config_version, config)
}

pub(super) fn state_changed(state: xlqy_wire::AssistantServerState) {
    let notice = ASSISTANT_SERVER_VIEW.lock().unwrap().apply_change(state);
    if let Some(notice) = notice {
        if let Some(world) = FBS_WORLD.lock().unwrap().as_mut() {
            if xlqy_core::assistant::lifecycle::record(world, notice) {
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

pub(super) fn control_result(result: xlqy_wire::decode::AssistantControlResult) {
    eprintln!(
        "native assistant control request={} kind={} reason={} runtime_rev={} config_rev={}",
        result.client_request_id,
        result.kind,
        result.reason,
        result.runtime_revision,
        result.config_revision,
    );
    crate::runtime::inbox::assistant_answered(result.client_request_id, result.kind);
    let finished = apply_control_result(&mut ASSISTANT_SERVER_VIEW.lock().unwrap(), result);
    publish_finished(finished);
}

fn apply_control_result(
    view: &mut AssistantServerStatus,
    result: xlqy_wire::decode::AssistantControlResult,
) -> ApplyFinished {
    let pending = view.config_editor.pending_request_id == Some(result.client_request_id);
    view.apply_control_receipt(result.client_request_id, result.kind, result.reason);
    (result.kind != 0 && pending).then_some((result.client_request_id, false))
}

pub(super) fn config_changed(
    config_revision: u64,
    config_version: u32,
    validated_config: xlqy_wire::AssistantConfigState,
) {
    let finished = apply_config(
        &mut ASSISTANT_SERVER_VIEW.lock().unwrap(),
        config_revision,
        config_version,
        validated_config,
    );
    publish_finished(finished);
}

fn apply_config(
    view: &mut AssistantServerStatus,
    revision: u64,
    version: u32,
    config: xlqy_wire::AssistantConfigState,
) -> ApplyFinished {
    // ConfigChanged carries no run id. Its revision is the only freshness
    // proof; never let a delayed packet rewind a newer runtime/editor view.
    if revision < view.config_revision || revision < view.config_editor.server_revision {
        return None;
    }
    view.config_revision = revision;
    let pending = view.config_editor.pending_request_id;
    view.config_editor.apply_server(version, revision, config);
    pending
        .filter(|_| !view.config_editor.saving)
        .map(|request| {
            (
                request,
                !view.config_editor.dirty && !view.config_editor.conflict,
            )
        })
}

fn publish_finished(finished: ApplyFinished) {
    if let Some((request_id, success)) = finished {
        crate::assistant_window::finish(request_id, success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(
        run_id: u64,
        runtime_revision: u64,
        config_revision: u64,
    ) -> xlqy_wire::AssistantServerState {
        xlqy_wire::AssistantServerState {
            run_id,
            runtime_revision,
            config_revision,
            started_at_server_ms: Some(1234),
            phase: 1,
            run_checkbox_checked: true,
            reason: 0,
            target_entity_id: "entity/monster/1".into(),
            current_skill_id: String::new(),
            config_version: xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            validated_config: Some(Default::default()),
            statistics: None,
        }
    }

    #[test]
    fn initial_snapshot_publishes_runtime_and_configuration() {
        // Arrange
        let mut view = AssistantServerStatus::default();
        let snapshot = state(7, 3, 2);
        // Act
        let finished = apply_snapshot(&mut view, snapshot);
        // Assert
        assert_eq!(finished, None);
        assert!(view.synchronized);
        assert_eq!(view.run_id, 7);
        assert_eq!(view.runtime_revision, 3);
        assert_eq!(view.started_at_server_ms, Some(1234));
        assert!(view.config_editor.initialized);
        assert_eq!(view.config_editor.server_revision, 2);
    }

    #[test]
    fn delayed_snapshot_cannot_roll_back_runtime_or_config() {
        // Arrange
        let mut view = AssistantServerStatus::default();
        apply_snapshot(&mut view, state(7, 5, 5));
        let stale = state(7, 4, 4);
        // Act
        let finished = apply_snapshot(&mut view, stale);
        // Assert
        assert_eq!(finished, None);
        assert_eq!(view.runtime_revision, 5);
        assert_eq!(view.config_revision, 5);
        assert_eq!(view.config_editor.server_revision, 5);
    }

    #[test]
    fn matching_new_config_acknowledges_pending_save() {
        // Arrange
        let mut view = AssistantServerStatus::default();
        apply_snapshot(&mut view, state(7, 5, 4));
        view.config_editor.begin_save(77).unwrap();
        // Act
        let finished = apply_config(
            &mut view,
            5,
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            Default::default(),
        );
        // Assert
        assert_eq!(finished, Some((77, true)));
        assert!(!view.config_editor.saving);
        assert_eq!(view.config_editor.server_revision, 5);
    }

    #[test]
    fn delayed_config_does_not_acknowledge_or_rewind_pending_save() {
        // Arrange
        let mut view = AssistantServerStatus::default();
        apply_snapshot(&mut view, state(7, 5, 4));
        view.config_editor.begin_save(77).unwrap();
        // Act
        let finished = apply_config(
            &mut view,
            3,
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            Default::default(),
        );
        // Assert
        assert_eq!(finished, None);
        assert!(view.config_editor.saving);
        assert_eq!(view.config_editor.server_revision, 4);
    }

    #[test]
    fn matching_rejection_finishes_save_but_stale_receipt_does_not() {
        // Arrange
        let mut view = AssistantServerStatus::default();
        apply_snapshot(&mut view, state(7, 5, 4));
        view.config_editor.begin_save(77).unwrap();
        let result = |client_request_id| xlqy_wire::decode::AssistantControlResult {
            client_request_id,
            run_id: 7,
            runtime_revision: 5,
            config_revision: 4,
            kind: 1,
            reason: "stale-revision".into(),
        };
        // Act
        let stale = apply_control_result(&mut view, result(76));
        let matching = apply_control_result(&mut view, result(77));
        // Assert
        assert_eq!(stale, None);
        assert_eq!(matching, Some((77, false)));
        assert!(!view.config_editor.saving);
    }

    #[test]
    fn explicit_pull_sync_adopts_authoritative_snapshot_and_clears_stale_draft() {
        // Arrange: client has dirty local draft + conflict at old revision 4.
        let mut view = AssistantServerStatus::default();
        apply_snapshot(&mut view, state(7, 5, 4));
        view.config_editor
            .edit_basic(xlqy_core::assistant::basic::Edit::AutoTeam(true));
        view.config_editor.conflict = true;

        // Act: user reopens Assistant -> begin_sync, then server replies with
        // authoritative snapshot at revision 8.
        view.config_editor.begin_sync();
        assert!(view.config_editor.syncing);
        let mut latest = state(7, 9, 8);
        latest.validated_config.as_mut().unwrap().auto_capture = true;
        let finished = apply_snapshot(&mut view, latest);

        // Assert: dirty draft and conflict are replaced cleanly with server truth.
        assert_eq!(finished, None);
        assert!(!view.config_editor.syncing);
        assert!(!view.config_editor.conflict);
        assert!(!view.config_editor.dirty);
        assert_eq!(view.runtime_revision, 9);
        assert_eq!(view.config_revision, 8);
        assert_eq!(view.config_editor.server_revision, 8);
        assert!(view.config_editor.draft.auto_capture);
        assert!(!view.config_editor.draft.auto_team);
    }
}
