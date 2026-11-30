//! The server's latest `S2cNpcTaskMarks` list (! / ? over task NPC heads),
//! from either transport. The actor renderer reads it every frame.
//!
//! The frame sits outside `S2cKind` (`decode_s2c` reports it as `Other`).

use std::sync::{LazyLock, Mutex};

use xlqy_core::npc_task_marks::{NpcTaskMarkKind, NpcTaskMarks};

static CURRENT: LazyLock<Mutex<NpcTaskMarks>> =
    LazyLock::new(|| Mutex::new(NpcTaskMarks::default()));

/// Keep a mark list. Returns whether `kind` was one (a malformed frame is
/// dropped: it fails closed and keeps the previous list).
pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_npc_task_marks_kind(kind) {
        return false;
    }
    store(xlqy_wire::decode_npc_task_marks_frame(frame));
    true
}

fn store(marks: Option<NpcTaskMarks>) {
    if let Some(marks) = marks {
        *CURRENT.lock().unwrap() = marks;
    }
}

/// A new session: forget the previous character's marks.
pub(crate) fn reset() {
    *CURRENT.lock().unwrap() = NpcTaskMarks::default();
}

/// The mark of `npc` on `map`.
pub(crate) fn mark(map: &str, npc: &str) -> Option<NpcTaskMarkKind> {
    CURRENT.lock().unwrap().mark(map, npc)
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test: the store is process-wide, so its steps must not interleave.
    #[test]
    fn only_mark_frames_replace_the_list_and_malformed_ones_keep_it() {
        // Arrange
        reset();
        let kind = xlqy_wire::proto::wrapper::xlqy3::proto::AnyS2c::S2cNpcTaskMarks.0;

        // Act
        let other = receive(kind.wrapping_add(1), &[]);
        store(Some(NpcTaskMarks {
            map_id: "杭州城".into(),
            marks: vec![("新手指导员".into(), NpcTaskMarkKind::Offer)],
        }));
        let malformed = receive(kind, &[0, 0, 0, 0]);
        let found = mark("杭州城", "新手指导员");
        reset();
        let after_reset = mark("杭州城", "新手指导员");

        // Assert
        assert!(!other && malformed);
        assert_eq!(found, Some(NpcTaskMarkKind::Offer));
        assert_eq!(after_reset, None);
    }
}
