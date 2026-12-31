#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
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

    /// The kinds the source `KmDialog` itself draws, which take Space and
    /// Escape to turn the page. Input and choice-table nodes are separate
    /// source windows without this rule.
    pub fn pages_with_keyboard(self) -> bool {
        matches!(self, Self::Line | Self::Choice | Self::Unspecified)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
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

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DialogueChoice {
    pub id: String,
    pub label: String,
    pub columns: Vec<String>,
    pub source_ordinal: i32,
}

impl DialogueChoice {
    pub fn display_text(&self) -> String {
        if self.columns.is_empty() {
            return self.label.clone();
        }
        self.columns
            .iter()
            .filter(|column| !column.trim().is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::DialogueChoice;

    #[test]
    fn choice_table_display_preserves_all_source_columns() {
        let row = DialogueChoice {
            label: "2.".into(),
            columns: vec!["2.".into(), "新手任务".into(), String::new()],
            ..Default::default()
        };
        assert_eq!(row.display_text(), "2. 新手任务");

        let compact = DialogueChoice {
            label: "都记下来了".into(),
            ..Default::default()
        };
        assert_eq!(compact.display_text(), "都记下来了");
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DialogueGlyph {
    pub source_offset: u16,
    pub x: u16,
    pub line: u8,
    pub advance: u8,
    pub font_index: u16,
    pub color_rgb: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DialoguePage {
    pub source_start: u16,
    pub source_end: u16,
    pub plain_text: String,
    pub glyphs: Vec<DialogueGlyph>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DialoguePresentation {
    pub portrait_kind: DialoguePortraitKind,
    pub speaker_text: String,
    pub resolved_portrait: String,
    pub portrait_loaded: bool,
    pub pages: Vec<DialoguePage>,
}
