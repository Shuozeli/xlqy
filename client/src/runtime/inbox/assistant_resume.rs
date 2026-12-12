//! 断线续挂 on the desktop and Godot clients: remember a running 仙侣助手
//! across the automatic reconnect and start it again once the new session's
//! assistant status arrived (decision in `xlqy_app::AssistantResume`). The
//! session loop clears the status at a drop, so a cleared status never
//! counts as a stop.

use std::sync::Mutex;

use xlqy_app::{AssistantResume, AssistantResumeView, SessionState};

use crate::assistant::AssistantServerStatus;

use super::{ASSISTANT_CLIENT_REQUEST_ID, ASSISTANT_SERVER_VIEW};

static ASSISTANT_RESUME: Mutex<AssistantResume> = Mutex::new(AssistantResume::new());

/// What resuming needs from the server-authored status.
pub(crate) fn resume_view(status: &AssistantServerStatus) -> AssistantResumeView {
    AssistantResumeView {
        synchronized: status.synchronized,
        running: status.synchronized && status.run_checkbox_checked,
        can_start: status.can_start(),
    }
}

/// Every frame after the session events: open or close the send gate for
/// the session, then send 开始挂机 when an interrupted run is due to resume.
pub(crate) fn follow_session(session: &SessionState, send: fn(&[u8])) {
    crate::runtime::send_gate::follow(session);
    let frame = {
        let mut resume = ASSISTANT_RESUME.lock().unwrap();
        let status = ASSISTANT_SERVER_VIEW.lock().unwrap();
        resume.follow(session, resume_view(&status)).then(|| {
            xlqy_wire::encode_assistant_start(
                ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                status.runtime_revision,
                status.config_revision,
            )
        })
    };
    if let Some(frame) = frame {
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
