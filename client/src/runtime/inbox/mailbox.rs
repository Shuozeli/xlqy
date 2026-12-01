//! 邮箱 status frames (`S2cMailboxStatus`) from either transport, buffered as
//! typed screen events for the HUD 邮箱 button and window.
//!
//! The frame sits outside `S2cKind` (`decode_s2c` reports it as `Other`);
//! the transports hand it here and the UI system drains it into the shared
//! `core` reducer.

use std::sync::{LazyLock, Mutex};

use xlqy_core::{mailbox::MailboxStatus, mailbox_window::MailboxEvent, UiEvent};

static INBOX: LazyLock<Mutex<Vec<UiEvent>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// Queue a 邮箱 status frame. Returns whether `kind` was one (a malformed
/// one is dropped: it fails closed and changes nothing).
pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_mailbox_kind(kind) {
        return false;
    }
    queue(xlqy_wire::decode_mailbox_frame(frame));
    true
}

fn queue(status: Option<MailboxStatus>) {
    if let Some(status) = status {
        let event = MailboxEvent::Status(Box::new(status));
        INBOX.lock().unwrap().push(UiEvent::Mailbox(event));
    }
}

/// A new session: drop queued frames of the previous one and forget its
/// mailbox (the server pushes the new character's status on login).
pub(crate) fn reset() {
    let mut inbox = INBOX.lock().unwrap();
    inbox.clear();
    inbox.push(UiEvent::Mailbox(MailboxEvent::Reset));
}

pub(crate) fn drain() -> Vec<UiEvent> {
    INBOX.lock().unwrap().drain(..).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The inbox is process-wide; these tests take turns.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn mailbox_kind() -> u8 {
        xlqy_wire::proto::wrapper::xlqy3::proto::AnyS2c::S2cMailboxStatus.0
    }

    fn statuses(events: &[UiEvent]) -> Vec<Option<u16>> {
        events
            .iter()
            .map(|event| match event {
                UiEvent::Mailbox(MailboxEvent::Status(status)) => Some(status.unclaimed),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_decoded_status_queues_one_typed_mailbox_event() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();
        let status = MailboxStatus { unclaimed: 3, ..MailboxStatus::default() };

        // Act
        queue(Some(status));

        // Assert
        assert_eq!(statuses(&drain()), [Some(3)]);
    }

    #[test]
    fn other_kinds_are_left_for_the_next_inbox() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();
        let other = mailbox_kind().wrapping_add(1);

        // Act
        let taken = receive(other, b"not a mailbox frame");

        // Assert
        assert!(!taken);
        assert!(drain().is_empty());
    }

    #[test]
    fn a_malformed_status_frame_is_taken_but_fails_closed() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();

        // Act
        let taken = receive(mailbox_kind(), b"\x04\x00\x00\x00junk");

        // Assert
        assert!(taken, "a 邮箱 kind is claimed even when malformed");
        assert!(drain().is_empty());
    }

    #[test]
    fn the_other_frame_chain_hands_mailbox_frames_to_this_inbox() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();

        // Act
        let taken = crate::runtime::inbox::receive_other(mailbox_kind(), &[0, 0, 0, 0]);

        // Assert
        assert!(taken);
        assert!(drain().is_empty());
    }

    #[test]
    fn reset_drops_queued_frames_and_forgets_the_previous_mailbox() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();
        queue(Some(MailboxStatus { unclaimed: 2, ..MailboxStatus::default() }));

        // Act
        reset();

        // Assert
        let events = drain();
        assert_eq!(statuses(&events), [None]);
        assert!(matches!(events.as_slice(), [UiEvent::Mailbox(MailboxEvent::Reset)]));
    }
}
