//! 断线续挂 on the desktop and Godot clients: remember a running 仙侣助手
//! across the automatic reconnect and start it again once the new session's
//! assistant status arrived (decision in `xlqy_app::AssistantResume`). The
//! session loop clears the status at a drop, so a cleared status never
//! counts as a stop. The player's own clicks on the run control go the same
//! way, so that a stop holds from the click on. Settings being saved when the
//! connection dropped are saved once more, and what waits for the server is
//! put into words here, for every page of the window.

use std::sync::Mutex;

use xlqy_app::{
    AssistantOrder, AssistantResume, AssistantResumeView, AssistantWaits, SessionState,
};
use xlqy_wire::assistant_editor::UnsavedSettings;

use crate::assistant::AssistantServerStatus;

use super::{next_assistant_request_id, ASSISTANT_SERVER_VIEW};

static ASSISTANT_RESUME: Mutex<AssistantResume> = Mutex::new(AssistantResume::new());
static UNSAVED_SETTINGS: Mutex<UnsavedSettings> = Mutex::new(UnsavedSettings::new());
static WAITS: Mutex<AssistantWaits> = Mutex::new(AssistantWaits::new());
/// The clicks of this frame: `true` starts, `false` stops.
static PRESSED: Mutex<Vec<bool>> = Mutex::new(Vec::new());

/// 开始挂机 or 停止挂机 by the player; the next frame sends it.
pub(crate) fn press_assistant(start: bool) {
    PRESSED.lock().unwrap().push(start);
}

/// The server's answer to a request; a refused start or stop is over.
pub(crate) fn assistant_answered(request: u64, kind: u8) {
    ASSISTANT_RESUME.lock().unwrap().answered(request, kind);
}

/// What resuming needs from the server-authored status.
pub(crate) fn resume_view(status: &AssistantServerStatus) -> AssistantResumeView {
    AssistantResumeView {
        synchronized: status.synchronized,
        running: status.synchronized && status.run_checkbox_checked,
        can_start: status.can_start(),
        saving: status.config_editor.saving,
        revision: status.runtime_revision,
    }
}

/// Every frame after the session events: open or close the send gate for
/// the session, then send what the player pressed or, when an interrupted
/// run is due to resume, 开始挂机. `now_ms` is any clock that only goes
/// forward.
pub(crate) fn follow_session(session: &SessionState, now_ms: u64, send: fn(&[u8])) {
    crate::runtime::send_gate::follow(session);
    let frames = {
        let mut resume = ASSISTANT_RESUME.lock().unwrap();
        let mut status = ASSISTANT_SERVER_VIEW.lock().unwrap();
        let mut unsaved = UNSAVED_SETTINGS.lock().unwrap();
        let saved_again =
            unsaved.follow(session, &mut status.config_editor, next_assistant_request_id);
        let save = saved_again.map(|request| status.save_frame(request));
        let view = resume_view(&status);
        for start in PRESSED.lock().unwrap().drain(..) {
            resume.press(start, session, view);
        }
        let order = resume.follow(session, view);
        status.asked = resume.asked();
        let mut pending = status.pending();
        pending.saving |= unsaved.waiting();
        status.notes = WAITS.lock().unwrap().follow(pending, session.reconnecting(), now_ms);
        let run = order.map(|order| {
            let request = next_assistant_request_id();
            resume.sent(request);
            match order {
                AssistantOrder::Start => xlqy_wire::encode_assistant_start(
                    request,
                    status.runtime_revision,
                    status.config_revision,
                ),
                AssistantOrder::Stop => {
                    xlqy_wire::encode_assistant_stop(request, status.run_id, status.runtime_revision)
                }
            }
        });
        [save, run]
    };
    for frame in frames.into_iter().flatten() {
        send(&frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synchronized(phase: u8, running: bool) -> AssistantServerStatus {
        let mut status = AssistantServerStatus::default();
        status.config_editor.apply_server(
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            1,
            Default::default(),
        );
        status.apply_runtime(7, 3, 1, phase, running, 0, String::new(), String::new());
        status
    }

    #[test]
    fn cleared_status_is_not_synchronized_and_not_running() {
        // Arrange
        let status = AssistantServerStatus::default();

        // Act
        let view = resume_view(&status);

        // Assert
        assert_eq!(view, AssistantResumeView::default());
    }

    #[test]
    fn running_status_reports_running_and_cannot_start() {
        // Arrange
        let status = synchronized(1, true);

        // Act
        let view = resume_view(&status);

        // Assert
        assert!(view.synchronized && view.running && !view.can_start);
    }

    #[test]
    fn idle_status_can_start() {
        // Arrange
        let status = synchronized(0, false);

        // Act
        let view = resume_view(&status);

        // Assert
        assert!(view.synchronized && !view.running && view.can_start);
    }
}
