//! A new authoritative placement baseline: the first world of a connection
//! or an explicit EnterMap / teleport.

use std::sync::atomic::Ordering;

use super::{MovementTransportEvent, FBS_PLACEMENT_REVISION, MOVEMENT_TRANSPORT_INBOX, MOVE_INBOX};

/// Starts a placement baseline for the next `ws_drain`.
///
/// Movement results still queued answer moves made at the previous
/// placement. `ws_drain` applies the baseline before it drains `MOVE_INBOX`,
/// so without dropping them the rejected MoveResult that stands the player
/// on a portal trap (sent just before EnterMap) snapped the walker back to
/// the old map's coordinates on the new map: client and server disagreed and
/// every later walk was planned from the wrong place until a reload.
pub(crate) fn begin_placement() {
    MOVE_INBOX.lock().unwrap().clear();
    MOVEMENT_TRANSPORT_INBOX
        .lock()
        .unwrap()
        .push(MovementTransportEvent::Typed(
            xlqy_core::ActorMotionEvent::Reset,
        ));
    FBS_PLACEMENT_REVISION.fetch_add(1, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_placement_drops_move_results_of_the_previous_one() {
        // Arrange: the portal-trap stand reply on the old map is queued.
        MOVE_INBOX.lock().unwrap().push((480, 304, false));
        let revision = FBS_PLACEMENT_REVISION.load(Ordering::Relaxed);

        // Act
        begin_placement();

        // Assert
        assert!(MOVE_INBOX.lock().unwrap().is_empty());
        assert!(FBS_PLACEMENT_REVISION.load(Ordering::Relaxed) > revision);
    }
}
