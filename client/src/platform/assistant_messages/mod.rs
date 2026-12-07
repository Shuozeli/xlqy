//! Main.cpp `GM_SYS_MSG`: while `AutoForm->IsRunning()` the source client drops
//! every `KmSpc::SendSysMsg` line. Both platforms copy the client's confirmed
//! assistant phase into the world right before applying an action result, so
//! `xlqy_core::action_feedback::record_rejection` can apply that filter.

/// The client's knowledge of `AutoForm->IsRunning()`.
fn assistant_running(view: &crate::assistant::AssistantServerStatus) -> bool {
    view.synchronized && view.phase.is_running()
}

/// Lock order: the assistant view is released before the world is locked.
pub(crate) fn sync_world() {
    let running = assistant_running(&crate::ASSISTANT_SERVER_VIEW.lock().unwrap());
    if let Some(world) = crate::FBS_WORLD.lock().unwrap().as_mut() {
        if world.assistant_running != running {
            world.assistant_running = running;
            crate::runtime::inbox::FBS_WORLD_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::{AssistantPhase, AssistantServerStatus};

    #[test]
    fn synchronized_non_idle_phase_counts_as_running() {
        // Arrange
        let view = AssistantServerStatus {
            synchronized: true,
            phase: AssistantPhase::Searching,
            ..Default::default()
        };

        // Act
        let running = assistant_running(&view);

        // Assert
        assert!(running);
    }

    #[test]
    fn idle_or_unsynchronized_view_is_not_running() {
        // Arrange
        let idle = AssistantServerStatus {
            synchronized: true,
            ..Default::default()
        };
        let unsynchronized = AssistantServerStatus {
            phase: AssistantPhase::Searching,
            ..Default::default()
        };

        // Act
        let results = (assistant_running(&idle), assistant_running(&unsynchronized));

        // Assert
        assert_eq!(results, (false, false));
    }
}
