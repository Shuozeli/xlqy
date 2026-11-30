//! `npc_task_mark.fbs`: the per-character `!` / `?` marks over task NPC heads
//! (source `KmTaskLog::NpcCanTask` / `KmTaskLog::VIPFlag`, TaskLog.cpp:538-606).
//!
//! The frame is built directly (like the 福利 / 挂机 frames), so it never
//! passes through the legacy `S2cMsg` model. The rules live in the server's
//! `npc_task_marks` module; this crate only owns the wire format.

use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;

/// Which `\Face\` image the source assigns to `KmNpc::m_Image[5]`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum NpcTaskMarkKind {
    #[default]
    None = 0,
    /// `\Face\任务标志.Img` (yellow `!`): a TaskNPC.ini task the level allows.
    Offer = 1,
    /// `\Face\任务标志1.Img` (grey `!`): the task needs 1..=4 more levels.
    NearOffer = 2,
    /// `\Face\问号.Img` (yellow `?`): an NPC of a logged task's current step.
    Question = 3,
    /// `\Face\蓝问号.Img` (blue `?`): a VIP.ini NPC whose 标识 is set.
    VipQuestion = 4,
}

impl NpcTaskMarkKind {
    /// Unknown wire values carry no mark (fail closed: nothing is drawn).
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Offer,
            2 => Self::NearOffer,
            3 => Self::Question,
            4 => Self::VipQuestion,
            _ => Self::None,
        }
    }
}

/// One NPC display name and its mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcTaskMark {
    pub name: String,
    pub kind: NpcTaskMarkKind,
}

/// The complete mark list of one map.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NpcTaskMarks {
    pub map_id: String,
    pub marks: Vec<NpcTaskMark>,
}

/// Size-prefixed `S2cWrapper { S2cNpcTaskMarks }`.
pub fn marks_frame(marks: &NpcTaskMarks) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(64 + marks.marks.len() * 32);
    let rows: Vec<_> = marks
        .marks
        .iter()
        .map(|mark| {
            let name = b.create_string(&mark.name);
            p::NpcTaskMark::create(
                &mut b,
                &p::NpcTaskMarkArgs {
                    name: Some(name),
                    kind: p::NpcTaskMarkKind(mark.kind as u8),
                },
            )
        })
        .collect();
    let rows = b.create_vector(&rows);
    let map_id = b.create_string(&marks.map_id);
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

/// Decode a size-prefixed `S2cNpcTaskMarks` (tests and tools; clients use
/// their own wire crate). `None` for any other or unverifiable frame.
pub fn decode_marks_frame(frame: &[u8]) -> Option<NpcTaskMarks> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let body = wrapper.msg_as_s2c_npc_task_marks()?;
    Some(NpcTaskMarks {
        map_id: body.map_id().unwrap_or_default().to_owned(),
        marks: body
            .marks()
            .map(|rows| {
                rows.iter()
                    .map(|row| NpcTaskMark {
                        name: row.name().unwrap_or_default().to_owned(),
                        kind: NpcTaskMarkKind::from_u8(row.kind().0),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_frame_round_trips_every_kind() {
        // Arrange
        let marks = NpcTaskMarks {
            map_id: "杭州城".into(),
            marks: [
                ("新手指导员", NpcTaskMarkKind::Offer),
                ("翠兰", NpcTaskMarkKind::NearOffer),
                ("村长", NpcTaskMarkKind::Question),
                ("禄星", NpcTaskMarkKind::VipQuestion),
            ]
            .into_iter()
            .map(|(name, kind)| NpcTaskMark {
                name: name.into(),
                kind,
            })
            .collect(),
        };

        // Act
        let decoded = decode_marks_frame(&marks_frame(&marks));

        // Assert
        assert_eq!(decoded, Some(marks));
    }

    #[test]
    fn marks_frame_is_an_fbs_only_frame_with_a_new_union_slot() {
        // Arrange
        let frame = marks_frame(&NpcTaskMarks::default());

        // Act
        let fbs_only = crate::encode::is_world_snapshot_frame(&frame);

        // Assert
        assert!(fbs_only);
        assert_eq!(p::AnyS2c::S2cNpcTaskMarks.0, p::AnyS2c::S2cAfkStatus.0 + 1);
    }

    #[test]
    fn unknown_wire_kind_carries_no_mark() {
        // Arrange
        let value = 200;

        // Act
        let kind = NpcTaskMarkKind::from_u8(value);

        // Assert
        assert_eq!(kind, NpcTaskMarkKind::None);
    }
}
