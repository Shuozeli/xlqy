//! 挂机设置 pages beyond the basics: 目标过滤 (name lists, legacy rules),
//! 自动打坐 rows, 自动逃跑 colours, 效率保护 and 自动聊天. Every edit goes
//! through the shared `AssistantConfigEditor` exactly like the graphical
//! assistant window, so drafts, validation and the save frame are the same.

use xlqy_core::assistant::chat::Edit as ChatEdit;
use xlqy_core::assistant::filters::{Command as FilterCommand, Edit as FilterEdit, Kind, MONSTER_GRADES};
use xlqy_core::assistant::protection::{Color, Edit as ProtectionEdit, Resource};
use xlqy_wire::assistant_editor::AssistantConfigEditor;

/// Source 自动打坐 rows in form order.
pub const MEDITATION_RESOURCES: [(Resource, &str); 4] = [
    (Resource::Life, "生命"),
    (Resource::Thew, "体力"),
    (Resource::Mana, "法力"),
    (Resource::PetLife, "宠血"),
];

/// Source 自动逃跑 colours in form order.
pub const ESCAPE_COLORS: [(Color, &str); 4] = [
    (Color::Green, "遇绿怪逃跑"),
    (Color::Blue, "遇蓝怪逃跑"),
    (Color::Purple, "遇紫怪逃跑"),
    (Color::Gold, "遇金怪逃跑"),
];

/// Source 目标过滤 groups: kind, title, checkbox caption.
pub fn filter_groups() -> [(Kind, &'static str, &'static str); 4] {
    [
        (Kind::Pickup, xlqy_core::tr!("拾取过滤"), xlqy_core::tr!("只拾取名单中的物品（全名）")),
        (Kind::Combat, xlqy_core::tr!("打怪过滤"), xlqy_core::tr!("按全名过滤（每行一个）")),
        (Kind::Gather, xlqy_core::tr!("采集过滤"), xlqy_core::tr!("只采集名单中的资源（全名）")),
        (Kind::Mine, xlqy_core::tr!("挖矿过滤"), xlqy_core::tr!("只挖掘名单中的矿藏（全名）")),
    ]
}

/// Source 自动聊天 channels (公聊 … 帮派; 私聊 is not offered).
pub const CHAT_CHANNELS: [&str; 5] = ["公聊", "区域", "附近", "组队", "帮派"];

/// Source 效率保护 interval choices in seconds.
pub const EFFICIENCY_INTERVALS: [i32; 8] = [10, 20, 30, 60, 90, 120, 180, 300];

/// One edit of a 挂机设置 page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistantPageEdit {
    /// `activity` is the filter's activity code (0 拾取, 4 打怪, 2 采集, 3 挖矿).
    FilterEnabled { activity: u8, enabled: bool },
    /// One name per line, kept as typed (blank and duplicate lines too).
    FilterLines { activity: u8, lines: String },
    /// Whether 自动打怪 attacks this grade; `row` indexes `MONSTER_GRADES`.
    AttackGrade { row: u32, attack: bool },
    AllGrades,
    /// 清除此组旧规则 (draft only; saved with 保存).
    DiscardLegacyFilter { activity: u8 },
    /// `row` indexes [`MEDITATION_RESOURCES`].
    Meditation {
        row: u32,
        enabled: bool,
        threshold: i32,
    },
    /// `row` indexes [`ESCAPE_COLORS`].
    EscapeColor { row: u32, enabled: bool },
    Efficiency {
        enabled: bool,
        interval_seconds: i32,
    },
    /// `channel` indexes [`CHAT_CHANNELS`]; `lines` one sentence per line.
    Chat {
        enabled: bool,
        channel: u8,
        interval_seconds: u32,
        lines: String,
    },
}

pub(crate) fn apply(editor: &mut AssistantConfigEditor, edit: AssistantPageEdit) {
    match edit {
        AssistantPageEdit::FilterEnabled { activity, enabled } => {
            if let Some(kind) = Kind::from_activity(activity) {
                editor.edit_filters(FilterCommand::Edit(FilterEdit::Enabled(kind, enabled)));
            }
        }
        AssistantPageEdit::FilterLines { activity, lines } => {
            if let Some(kind) = Kind::from_activity(activity) {
                editor.edit_filters(FilterCommand::Edit(FilterEdit::Lines(kind, lines)));
            }
        }
        AssistantPageEdit::AllGrades => {
            editor.edit_filters(FilterCommand::Edit(FilterEdit::AllGrades));
        }
        AssistantPageEdit::AttackGrade { row, attack } => {
            if let Some((grade, _)) = MONSTER_GRADES.get(row as usize) {
                editor.edit_filters(FilterCommand::Edit(FilterEdit::AttackGrade(*grade, attack)));
            }
        }
        AssistantPageEdit::DiscardLegacyFilter { activity } => {
            editor.edit_filters(FilterCommand::DiscardLegacy { activity })
        }
        AssistantPageEdit::Meditation {
            row,
            enabled,
            threshold,
        } => {
            if let Some((resource, _)) = MEDITATION_RESOURCES.get(row as usize) {
                editor.edit_protection(ProtectionEdit::MeditationEnabled(*resource, enabled));
                editor.edit_protection(ProtectionEdit::MeditationThreshold(*resource, threshold));
            }
        }
        AssistantPageEdit::EscapeColor { row, enabled } => {
            if let Some((color, _)) = ESCAPE_COLORS.get(row as usize) {
                editor.edit_protection(ProtectionEdit::EscapeColor(*color, enabled));
            }
        }
        AssistantPageEdit::Efficiency {
            enabled,
            interval_seconds,
        } => {
            editor.edit_protection(ProtectionEdit::EfficiencyEnabled(enabled));
            editor.edit_protection(ProtectionEdit::EfficiencyInterval(interval_seconds));
        }
        AssistantPageEdit::Chat {
            enabled,
            channel,
            interval_seconds,
            lines,
        } => {
            editor.edit_chat(ChatEdit::Enabled(enabled));
            editor.edit_chat(ChatEdit::Channel(channel));
            editor.edit_chat(ChatEdit::Interval(interval_seconds));
            editor.edit_chat(ChatEdit::Lines(lines));
        }
    }
}
