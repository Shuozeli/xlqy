//! 过关特效 frames (`S2cStageCleared`) from either transport, buffered for
//! the HUD fireworks player.
//!
//! The frame sits outside `S2cKind` (`decode_s2c` reports it as `Other`);
//! the transports hand it here, and the screen frame drains it into
//! `xlqy_core::fireworks::FireworksPlayer`, which stamps it with the HUD
//! clock.

use std::sync::{LazyLock, Mutex};

use xlqy_core::{fireworks::FireworksEvent, stage_clear::StageCleared};

static INBOX: LazyLock<Mutex<Vec<FireworksEvent>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// The inbox is process-wide; tests that fill or drain it take turns.
#[cfg(test)]
pub(crate) static SERIAL: Mutex<()> = Mutex::new(());

/// Queue a 过关特效 frame. Returns whether `kind` was one (a malformed one
/// is dropped: it fails closed and plays nothing).
pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_stage_clear_kind(kind) {
        return false;
    }
    queue(xlqy_wire::decode_stage_clear_frame(frame));
    true
}

pub(crate) fn queue(cleared: Option<StageCleared>) {
    if let Some(cleared) = cleared {
        INBOX.lock().unwrap().push(FireworksEvent::Cleared(cleared));
    }
}

/// A new session: drop queued frames of the previous one and stop its show.
pub(crate) fn reset() {
    let mut inbox = INBOX.lock().unwrap();
    inbox.clear();
    inbox.push(FireworksEvent::Reset);
}

pub(crate) fn drain() -> Vec<FireworksEvent> {
    INBOX.lock().unwrap().drain(..).collect()
}

#[cfg(test)]
mod tests {
    use xlqy_core::fireworks::FireworksPlayer;

    use super::*;

    fn stage_clear_kind() -> u8 {
        xlqy_wire::proto::wrapper::xlqy3::proto::AnyS2c::S2cStageCleared.0
    }

    fn floor(stage: u16) -> StageCleared {
        StageCleared { stage, title: format!("通天塔第{stage}层通关"), ..StageCleared::default() }
    }

    #[test]
    fn a_decoded_frame_reaches_the_player_on_the_hud_clock() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();
        queue(Some(floor(3)));
        let mut player = FireworksPlayer::default();

        // Act
        player.receive(drain(), 42.0);

        // Assert
        assert_eq!(player.last(), Some((&floor(3), 42.0)));
        assert!(drain().is_empty(), "drained once");
    }

    #[test]
    fn other_kinds_are_left_for_the_next_inbox() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();
        let other = stage_clear_kind().wrapping_add(1);

        // Act
        let taken = receive(other, b"not a stage clear frame");

        // Assert
        assert!(!taken);
        assert!(drain().is_empty());
    }

    #[test]
    fn a_malformed_frame_is_taken_but_fails_closed() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();

        // Act
        let taken = receive(stage_clear_kind(), b"\x04\x00\x00\x00junk");

        // Assert
        assert!(taken, "a 过关特效 kind is claimed even when malformed");
        assert!(drain().is_empty());
    }

    #[test]
    fn the_other_frame_chain_hands_stage_clear_frames_to_this_inbox() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();

        // Act
        let taken = crate::runtime::inbox::receive_other(stage_clear_kind(), &[0, 0, 0, 0]);

        // Assert
        assert!(taken);
        assert!(drain().is_empty());
    }

    #[test]
    fn reset_drops_queued_frames_and_stops_the_show() {
        // Arrange
        let _serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        drain();
        let mut player = FireworksPlayer::default();
        player.receive([FireworksEvent::Cleared(floor(1))], 1.0);
        queue(Some(floor(2)));

        // Act
        reset();

        // Assert
        let events = drain();
        assert_eq!(events, [FireworksEvent::Reset]);
        player.receive(events, 1.5);
        assert!(player.show(1.5).is_none());
    }
}
