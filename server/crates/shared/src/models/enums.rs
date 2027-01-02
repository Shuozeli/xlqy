use serde::{Deserialize, Serialize};

// ── Enums ─────────────────────────────────────────────────────────────────────

/// Which client a session logged in with (`ClientKind` in common.fbs).
///
/// `Unspecified` is sent by every client built before the web client. It is
/// shown like `Desktop` but may not take over a live session of the same
/// account. In presence projections it means "not connected / unknown".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ClientKind {
    #[default]
    Unspecified = 0,
    /// Graphical client: 客户端在线.
    Desktop = 1,
    /// Text-only web client: 网页端在线.
    Web = 2,
}

impl ClientKind {
    /// Unknown wire values fail closed to `Unspecified` (no takeover right).
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Desktop,
            2 => Self::Web,
            _ => Self::Unspecified,
        }
    }

    /// The kind a logged-in session is shown as: legacy clients are desktop.
    pub fn presented(self) -> Self {
        match self {
            Self::Web => Self::Web,
            Self::Desktop | Self::Unspecified => Self::Desktop,
        }
    }

    /// Presence indicator text shown to self, friends, guild and team.
    pub fn presence_label(self) -> &'static str {
        match self {
            Self::Web => crate::tr!("网页端在线"),
            Self::Desktop => crate::tr!("客户端在线"),
            Self::Unspecified => crate::tr!("在线"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum Profession {
    #[default]
    None = 0, // 散人
    Buddhist = 1, // 释家 (武道·密宗·禅宗)
    Taoist = 2,   // 道家 (剑术·咒术·符术)
    Scholar = 3,  // 儒家 (冰系·火系·电系)
}

impl Profession {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Buddhist,
            2 => Self::Taoist,
            3 => Self::Scholar,
            _ => Self::None,
        }
    }

    /// Canonical player-facing profession name from the selected XLQY client.
    /// Keep transport and UI projections on these exact labels; combat/story
    /// prose may still use words such as “佛门”, but that is not a profession.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Buddhist => "释家",
            Self::Taoist => "道家",
            Self::Scholar => "儒家",
            Self::None => "",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum Gender {
    #[default]
    Male = 0,
    Female = 1,
}

impl Gender {
    pub fn from_u8(v: u8) -> Self {
        if v == 1 {
            Self::Female
        } else {
            Self::Male
        }
    }
}

/// Source Team.cpp controls that were previously absent from the web wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TeamControlKind {
    #[default]
    Unspecified = 0,
    Create = 1,
    RejectInvite = 2,
    TransferLeader = 3,
    SetExpMode = 4,
    SetItemMode = 5,
    InspectAttributes = 6,
    InspectEquipment = 7,
    InspectCoordinates = 8,
    Apply = 9,
    AcceptApplication = 10,
    RejectApplication = 11,
}

impl TeamControlKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Create,
            2 => Self::RejectInvite,
            3 => Self::TransferLeader,
            4 => Self::SetExpMode,
            5 => Self::SetItemMode,
            6 => Self::InspectAttributes,
            7 => Self::InspectEquipment,
            8 => Self::InspectCoordinates,
            9 => Self::Apply,
            10 => Self::AcceptApplication,
            11 => Self::RejectApplication,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TeamInspectionKind {
    #[default]
    Unspecified = 0,
    Attributes = 1,
    Equipment = 2,
    Coordinates = 3,
}

impl TeamInspectionKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Attributes,
            2 => Self::Equipment,
            3 => Self::Coordinates,
            _ => Self::Unspecified,
        }
    }
}

/// Shared semantic entity categories. Source interaction objects remain
/// distinct from characters and owned combat entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum EntityKind {
    #[default]
    Unspecified = 0,
    Player = 1,
    FriendlyNpc = 2,
    TaskObject = 3,
    Enemy = 4,
    Pet = 5,
    Summon = 6,
}

impl EntityKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Player,
            2 => Self::FriendlyNpc,
            3 => Self::TaskObject,
            4 => Self::Enemy,
            5 => Self::Pet,
            6 => Self::Summon,
            _ => Self::Unspecified,
        }
    }
}

/// Runtime animation/motion state, mapped from the original `NPC_*` states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum EntityState {
    #[default]
    Unspecified = 0,
    Stand = 1,
    Run = 2,
    Sit = 3,
    MountedStand = 4,
    MountedRun = 5,
    Jump = 6,
    Attack = 7,
    Dead = 8,
    Dig = 9,
    Gather = 10,
    Trade = 11,
    Channel = 12,
    Magic = 13,
}

impl EntityState {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Stand,
            2 => Self::Run,
            3 => Self::Sit,
            4 => Self::MountedStand,
            5 => Self::MountedRun,
            6 => Self::Jump,
            7 => Self::Attack,
            8 => Self::Dead,
            9 => Self::Dig,
            10 => Self::Gather,
            11 => Self::Trade,
            12 => Self::Channel,
            13 => Self::Magic,
            _ => Self::Unspecified,
        }
    }
}

/// Semantic form of the original `KsNpc::m_Action` / `ACT_*` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum EntityInteraction {
    #[default]
    Unspecified = 0,
    Talk = 1,
    PassiveAttack = 2,
    ActiveAttack = 3,
    Item = 4,
    Dig = 5,
    Gather = 6,
}

impl EntityInteraction {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Talk,
            2 => Self::PassiveAttack,
            3 => Self::ActiveAttack,
            4 => Self::Item,
            5 => Self::Dig,
            6 => Self::Gather,
            _ => Self::Unspecified,
        }
    }

    pub fn from_source_action(v: u8) -> Self {
        match v {
            0 => Self::Talk,
            1 => Self::PassiveAttack,
            2 => Self::ActiveAttack,
            3 => Self::Item,
            4 => Self::Dig,
            5 => Self::Gather,
            _ => Self::Unspecified,
        }
    }
}

/// Typed projection of source `m_Class` for monster name colour/grade.
/// This is intentionally independent from BOSS identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum MonsterGrade {
    #[default]
    Unspecified = 0,
    White = 1,
    Green = 2,
    Blue = 3,
    Purple = 4,
    Gold = 5,
}

impl MonsterGrade {
    pub fn from_source_class(value: u8) -> Self {
        match value {
            0 => Self::White,
            1 => Self::Green,
            2 => Self::Blue,
            3 => Self::Purple,
            4 | 5 => Self::Gold,
            _ => Self::Unspecified,
        }
    }

    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::White,
            2 => Self::Green,
            3 => Self::Blue,
            4 => Self::Purple,
            5 => Self::Gold,
            _ => Self::Unspecified,
        }
    }
}

/// Explicit BOSS identity. It must never be inferred from MonsterGrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum BossKind {
    #[default]
    Unspecified = 0,
    NotBoss = 1,
    Boss = 2,
}

impl BossKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::NotBoss,
            2 => Self::Boss,
            _ => Self::Unspecified,
        }
    }

    pub fn is_boss(self) -> bool {
        self == Self::Boss
    }

    /// The selected assets give true BOSS bodies their own path segment.
    /// Matching a complete segment avoids name/colour heuristics.
    pub fn from_chr_file(chr_file: &str) -> Self {
        if chr_file
            .split(['/', '\\'])
            .any(|segment| segment.eq_ignore_ascii_case("boss"))
        {
            Self::Boss
        } else {
            Self::NotBoss
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum DialogueNodeKind {
    #[default]
    Unspecified = 0,
    Line = 1,
    Choice = 2,
    End = 3,
    Error = 4,
    Input = 5,
    ChoiceTable = 6,
}

impl DialogueNodeKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Line,
            2 => Self::Choice,
            3 => Self::End,
            4 => Self::Error,
            5 => Self::Input,
            6 => Self::ChoiceTable,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum DialoguePortraitKind {
    #[default]
    Unspecified = 0,
    Absent = 1,
    Protagonist = 2,
    Explicit = 3,
}

impl DialoguePortraitKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Absent,
            2 => Self::Protagonist,
            3 => Self::Explicit,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum DialogueResponseKind {
    #[default]
    Unspecified = 0,
    Continue = 1,
    Choose = 2,
    Close = 3,
    SubmitInput = 4,
    Cancel = 5,
}

/// Deprecated: the 知识问答 / 知识竞赛 quiz was removed on 2026-11-19. Kept
/// only so a stray `C2sQuestionCommand` from an old client still decodes and
/// is refused politely; the schema is append-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum QuestionCommandKind {
    #[default]
    Unspecified = 0,
    Start = 1,
    Answer = 2,
    Next = 3,
    Finish = 4,
    AcceptContest = 5,
    DeclineContest = 6,
}

impl QuestionCommandKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Start,
            2 => Self::Answer,
            3 => Self::Next,
            4 => Self::Finish,
            5 => Self::AcceptContest,
            6 => Self::DeclineContest,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum SkillCommandKind {
    #[default]
    Unspecified = 0,
    Upgrade = 1,
    AssignQuick = 2,
    ClearQuick = 3,
    AssistantLearning = 4,
}

impl SkillCommandKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Upgrade,
            2 => Self::AssignQuick,
            3 => Self::ClearQuick,
            4 => Self::AssistantLearning,
            _ => Self::Unspecified,
        }
    }
}

impl DialogueResponseKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Continue,
            2 => Self::Choose,
            3 => Self::Close,
            4 => Self::SubmitInput,
            5 => Self::Cancel,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DialogueChoice {
    pub id: String,
    pub label: String,
    pub columns: Vec<String>,
    pub source_ordinal: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DialogueGlyph {
    pub source_offset: u16,
    pub x: u16,
    pub line: u8,
    pub advance: u8,
    pub font_index: u16,
    pub color_rgb: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DialoguePage {
    pub source_start: u16,
    pub source_end: u16,
    pub plain_text: String,
    pub glyphs: Vec<DialogueGlyph>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DialoguePresentation {
    pub portrait_kind: DialoguePortraitKind,
    pub speaker_text: String,
    pub resolved_portrait: String,
    pub portrait_loaded: bool,
    pub pages: Vec<DialoguePage>,
}

