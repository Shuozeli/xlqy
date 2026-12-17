use std::sync::{LazyLock, Mutex};
use xlqy_core::{assistant::window::WindowEvent, UiEvent};
static INBOX: LazyLock<Mutex<Vec<UiEvent>>> = LazyLock::new(|| Mutex::new(Vec::new()));

pub(crate) fn finish(request_id: u64, success: bool) {
    INBOX
        .lock()
        .unwrap()
        .push(UiEvent::AssistantWindow(WindowEvent::Applied {
            request_id,
            success,
        }));
}

#[cfg(any(target_arch = "wasm32", feature = "godot_host"))]
pub(crate) fn imported(show_life: bool) {
    INBOX
        .lock()
        .unwrap()
        .push(UiEvent::AssistantWindow(WindowEvent::ImportedFile {
            show_life,
        }));
}
pub(crate) fn drain() -> Vec<UiEvent> {
    let session_life = crate::ASSISTANT_SERVER_VIEW
        .lock()
        .unwrap()
        .config_editor
        .take_session_life_display();
    let mut events = session_life
        .map(|show_life| UiEvent::AssistantWindow(WindowEvent::SessionLifeDisplay(show_life)))
        .into_iter()
        .collect::<Vec<_>>();
    events.extend(INBOX.lock().unwrap().drain(..));
    events
}

fn reset_events(inbox: &mut Vec<UiEvent>) {
    inbox.clear();
    inbox.push(UiEvent::AssistantWindow(WindowEvent::CancelPending));
}

pub(crate) fn reset() {
    reset_events(&mut INBOX.lock().unwrap());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_reset_discards_queued_save_success_before_cancelling_pending() {
        // Arrange
        let mut inbox = vec![UiEvent::AssistantWindow(WindowEvent::Applied {
            request_id: 7,
            success: true,
        })];
        // Act
        reset_events(&mut inbox);
        // Assert
        assert!(matches!(
            inbox.as_slice(),
            [UiEvent::AssistantWindow(WindowEvent::CancelPending)]
        ));
    }
}
