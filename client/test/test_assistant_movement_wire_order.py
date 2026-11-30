"""Offline guard for the source order of mixed movement packets in one frame."""

from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def test_typed_and_raw_movement_share_one_wire_ordered_inbox() -> None:
    # Arrange: a raw PlayerRun may be followed by ActorRunReaffirmed before the
    # next render frame. Replaying all typed messages first reverses source
    # order and resurrects a manual turn that the callback already cancelled.
    main = (ROOT / "src/main.rs").read_text()
    browser = (ROOT / "src/platform/web/mod.rs").read_text()

    # Act / Assert: the transport boundary has one FIFO for both packet kinds.
    assert "MOVEMENT_TRANSPORT_INBOX" in main
    assert "ACTOR_MOTION_INBOX" not in main
    assert "PEER_MANUAL_INBOX" not in main
    assert "MOVEMENT_TRANSPORT_INBOX" in browser
    assert "ACTOR_MOTION_INBOX" not in browser
    assert "PEER_MANUAL_INBOX" not in browser
