//! `npc_task_mark.fbs` -> `xlqy_core::npc_task_marks`: the server's complete
//! per-map list of `!` / `?` marks over task NPC heads. The frame is outside
//! `S2cKind` (`decode_s2c` reports it as `Other`), so clients without the
//! marks ignore it.

use xlqy_core::npc_task_marks::{NpcTaskMarkKind, NpcTaskMarks};

use crate::proto::wrapper::xlqy3::proto as p;

/// Whether an `S2cKind::Other` discriminant is an NPC mark list.
pub fn is_npc_task_marks_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cNpcTaskMarks.0
}

/// Decode a size-prefixed `S2cNpcTaskMarks`; `None` for anything else or a
/// frame that fails verification. Rows with an unknown kind are dropped.
pub fn decode_npc_task_marks_frame(frame: &[u8]) -> Option<NpcTaskMarks> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let body = wrapper.msg_as_s2c_npc_task_marks()?;
    Some(NpcTaskMarks {
        map_id: body.map_id().unwrap_or_default().to_owned(),
        marks: body
            .marks()
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| {
                        let kind = NpcTaskMarkKind::from_wire(row.kind().0)?;
                        Some((row.name().unwrap_or_default().to_owned(), kind))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(rows: &[(&str, u8)]) -> Vec<u8> {
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let rows: Vec<_> = rows
            .iter()
            .map(|(name, kind)| {
                let name = b.create_string(name);
                p::NpcTaskMark::create(
                    &mut b,
                    &p::NpcTaskMarkArgs {
                        name: Some(name),
                        kind: p::NpcTaskMarkKind(*kind),
                    },
                )
            })
            .collect();
        let rows = b.create_vector(&rows);
        let map_id = b.create_string("杭州城");
        let body = p::S2cNpcTaskMarks::create(
            &mut b,
            &p::S2cNpcTaskMarksArgs {
                map_id: Some(map_id),
                marks: Some(rows),
            },
        );
        let wrapper = p::S2cWrapper::create(
            &mut b,
            &p::S2cWrapperArgs {
                msg_type: p::AnyS2c::S2cNpcTaskMarks,
                msg: Some(body.as_union_value()),
            },
        );
        b.finish_size_prefixed(wrapper, None);
        b.finished_data().to_vec()
    }

    #[test]
    fn marks_frame_decodes_into_the_core_model() {
        // Arrange
        let frame = frame(&[("新手指导员", 1), ("翠兰", 2), ("村长", 3), ("禄星", 4)]);

        // Act
        let marks = decode_npc_task_marks_frame(&frame).expect("marks");

        // Assert
        assert_eq!(marks.map_id, "杭州城");
        assert_eq!(
            marks.marks,
            vec![
                ("新手指导员".to_owned(), NpcTaskMarkKind::Offer),
                ("翠兰".to_owned(), NpcTaskMarkKind::NearOffer),
                ("村长".to_owned(), NpcTaskMarkKind::Question),
                ("禄星".to_owned(), NpcTaskMarkKind::VipQuestion),
            ]
        );
    }

    #[test]
    fn unknown_mark_kinds_are_dropped() {
        // Arrange
        let frame = frame(&[("甲", 0), ("乙", 9)]);

        // Act
        let marks = decode_npc_task_marks_frame(&frame).expect("marks");

        // Assert
        assert!(marks.marks.is_empty());
    }

    #[test]
    fn marks_frame_is_an_other_kind_for_s2c_consumers() {
        // Arrange
        let frame = frame(&[]);

        // Act
        let kind = crate::decode_s2c(&frame);

        // Assert
        assert!(matches!(kind, crate::S2cKind::Other(value) if is_npc_task_marks_kind(value)));
    }

    #[test]
    fn malformed_frames_are_rejected() {
        // Arrange
        let frame = [4u8, 0, 0, 0, 1, 2, 3, 4];

        // Act
        let marks = decode_npc_task_marks_frame(&frame);

        // Assert
        assert_eq!(marks, None);
    }
}
