//! The `!` / `?` marks over task NPC heads, as the server computed them for
//! this character (source `KmTaskLog::NpcCanTask` / `KmTaskLog::VIPFlag`,
//! GameClient TaskLog.cpp:538-606). `xlqy_wire::npc_task_marks` converts the
//! `npc_task_mark.fbs` frame; clients only look the marks up by NPC name.

/// The source `\Face\` image of `KmNpc::m_Image[5]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NpcTaskMarkKind {
    /// `\Face\任务标志.Img`: yellow `!`, a task the level allows.
    Offer,
    /// `\Face\任务标志1.Img`: grey `!`, a task 1..=4 levels away.
    NearOffer,
    /// `\Face\问号.Img`: yellow `?`, an NPC of a running task's current step.
    Question,
    /// `\Face\蓝问号.Img`: blue `?`, a flagged VIP.ini NPC.
    VipQuestion,
}

impl NpcTaskMarkKind {
    /// Wire value -> mark; 0 and unknown values draw nothing.
    pub fn from_wire(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Offer),
            2 => Some(Self::NearOffer),
            3 => Some(Self::Question),
            4 => Some(Self::VipQuestion),
            _ => None,
        }
    }

    /// The extracted strip id under `assets/ui/tasks/` (`<id>_fNNN.png`).
    pub fn asset_id(self) -> &'static str {
        match self {
            Self::Offer => "offer_marker",
            Self::NearOffer => "near_level_marker",
            Self::Question => "question_marker",
            Self::VipQuestion => "vip_question_marker",
        }
    }

    /// The text form for clients without the images.
    pub fn text(self) -> &'static str {
        match self {
            Self::Offer | Self::NearOffer => "!",
            Self::Question | Self::VipQuestion => "?",
        }
    }
}

/// Frames in each source mark image (all four are 10-frame strips).
pub const MARK_FRAMES: u64 = 10;
/// Source image centre of each mark (`任务标志1.Img` is one pixel up-left).
pub fn mark_center(kind: NpcTaskMarkKind) -> (f32, f32) {
    match kind {
        NpcTaskMarkKind::NearOffer => (38.0, 61.0),
        _ => (39.0, 62.0),
    }
}
/// Mark image canvas (80 x 80 for all four).
pub const MARK_SIZE: f32 = 80.0;
/// `Y - GetCenterY() + pFrame->OffsetY - 25 - m_Z` (blade2 KmObj.cpp:102):
/// the mark centre sits 25 source pixels above the body's first-frame top.
pub const MARK_ABOVE_FRAME_TOP: f32 = 25.0;

/// The complete mark list of one map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NpcTaskMarks {
    pub map_id: String,
    pub marks: Vec<(String, NpcTaskMarkKind)>,
}

impl NpcTaskMarks {
    /// The mark of `npc` on `map` (marks of another map never apply).
    pub fn mark(&self, map: &str, npc: &str) -> Option<NpcTaskMarkKind> {
        if self.map_id != map {
            return None;
        }
        self.marks
            .iter()
            .find(|(name, _)| name == npc)
            .map(|(_, kind)| *kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks() -> NpcTaskMarks {
        NpcTaskMarks {
            map_id: "杭州城".into(),
            marks: vec![
                ("新手指导员".into(), NpcTaskMarkKind::Offer),
                ("禄星".into(), NpcTaskMarkKind::VipQuestion),
            ],
        }
    }

    #[test]
    fn mark_looks_up_the_exact_npc_name_on_the_current_map() {
        // Arrange
        let marks = marks();

        // Act
        let found = marks.mark("杭州城", "禄星");

        // Assert
        assert_eq!(found, Some(NpcTaskMarkKind::VipQuestion));
    }

    #[test]
    fn marks_of_another_map_never_apply() {
        // Arrange
        let marks = marks();

        // Act
        let found = marks.mark("江陵府", "新手指导员");

        // Assert
        assert_eq!(found, None);
    }

    #[test]
    fn exclamation_and_question_text_follow_the_kind() {
        // Arrange
        let kinds = [
            NpcTaskMarkKind::Offer,
            NpcTaskMarkKind::NearOffer,
            NpcTaskMarkKind::Question,
            NpcTaskMarkKind::VipQuestion,
        ];

        // Act
        let text: Vec<_> = kinds.iter().map(|kind| kind.text()).collect();

        // Assert
        assert_eq!(text, ["!", "!", "?", "?"]);
    }

    #[test]
    fn unknown_wire_value_has_no_mark() {
        // Arrange
        let values = [0_u8, 5, 255];

        // Act
        let kinds: Vec<_> = values
            .iter()
            .map(|value| NpcTaskMarkKind::from_wire(*value))
            .collect();

        // Assert
        assert_eq!(kinds, [None, None, None]);
    }
}
