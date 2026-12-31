//! The small 【系】 box: how many rows it has, which kinds of line it leaves
//! out and from where on it was cleared. All of it is about that box alone; the
//! log and the 系统 tab of the chat popup keep every line.
use crate::world::SystemLineKind;
use crate::ChatLine;

/// The original shows three rows; the owner wants six.
pub const DEFAULT_ROWS: u8 = 6;
pub const MIN_ROWS: u8 = 3;
pub const MAX_ROWS: u8 = 12;

/// The kinds that can be hidden, in the order they are offered.
///
/// New kinds MUST be appended at the end so persisted `hidden=01001` strings
/// keep exact bit-index compatibility.
pub const HIDEABLE_KINDS: [SystemLineKind; 6] = [
    SystemLineKind::Gain,
    SystemLineKind::Loot,
    SystemLineKind::Refusal,
    SystemLineKind::Assistant,
    SystemLineKind::Social,
    SystemLineKind::Celebration,
];

/// The kinds the 系统 tab can be narrowed to; what was picked up has a tab of
/// its own.
pub const LISTED_KINDS: [SystemLineKind; 7] = [
    SystemLineKind::Announcement,
    SystemLineKind::Refusal,
    SystemLineKind::Gain,
    SystemLineKind::Assistant,
    SystemLineKind::Social,
    SystemLineKind::Celebration,
    SystemLineKind::Other,
];

/// Quick filter tiers for the system notification box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SystemFilterPreset {
    /// Show every system line.
    All,
    /// Hide other players' celebrations and exp/gold gain spam.
    Compact,
    /// Show only announcements and general system notices.
    Important,
}

impl SystemFilterPreset {
    pub const ALL: [Self; 3] = [Self::All, Self::Compact, Self::Important];

    pub fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Compact => "compact",
            Self::Important => "important",
        }
    }

    pub fn parse_id(id: &str) -> Option<Self> {
        Some(match id {
            "all" => Self::All,
            "compact" => Self::Compact,
            "important" => Self::Important,
            _ => return None,
        })
    }

    pub fn from_index(index: i32) -> Option<Self> {
        Self::ALL.get(usize::try_from(index).ok()?).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::tr!("全部"),
            Self::Compact => crate::tr!("精简"),
            Self::Important => crate::tr!("仅重要"),
        }
    }

    pub fn hides(self, kind: SystemLineKind) -> bool {
        match self {
            Self::All => false,
            Self::Compact => matches!(kind, SystemLineKind::Gain | SystemLineKind::Celebration),
            Self::Important => HIDEABLE_KINDS.contains(&kind),
        }
    }

    pub fn mask(self) -> u8 {
        HIDEABLE_KINDS.iter().enumerate().fold(0u8, |mask, (i, &kind)| {
            mask | (u8::from(self.hides(kind)) << i)
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemBox {
    rows: u8,
    hidden: [bool; HIDEABLE_KINDS.len()],
    /// The number of the last line that was cleared off the box.
    cleared: u64,
    /// Whether the list of kinds is open.
    pub menu_open: bool,
}

impl Default for SystemBox {
    fn default() -> Self {
        Self {
            rows: DEFAULT_ROWS,
            hidden: Default::default(),
            cleared: 0,
            menu_open: false,
        }
    }
}

impl SystemBox {
    pub fn rows(&self) -> u8 {
        self.rows
    }

    pub fn set_rows(&mut self, rows: u8) {
        self.rows = rows.clamp(MIN_ROWS, MAX_ROWS);
    }

    /// Back to six rows with every kind of line; what was cleared stays away.
    pub(crate) fn reset_choices(&mut self) {
        *self = Self {
            cleared: self.cleared,
            ..Self::default()
        };
    }

    pub fn hides(&self, kind: SystemLineKind) -> bool {
        HIDEABLE_KINDS
            .iter()
            .zip(self.hidden)
            .any(|(known, hidden)| *known == kind && hidden)
    }

    pub fn toggle(&mut self, kind: SystemLineKind) {
        let hidden = !self.hides(kind);
        self.set_hidden(kind, hidden);
    }

    fn set_hidden(&mut self, kind: SystemLineKind, hidden: bool) {
        for (known, stored) in HIDEABLE_KINDS.iter().zip(&mut self.hidden) {
            if *known == kind {
                *stored = hidden;
            }
        }
    }

    pub fn apply_preset(&mut self, preset: SystemFilterPreset) {
        for (kind, stored) in HIDEABLE_KINDS.iter().zip(&mut self.hidden) {
            *stored = preset.hides(*kind);
        }
    }

    pub fn active_preset(&self) -> Option<SystemFilterPreset> {
        let mask = self.hidden_mask();
        SystemFilterPreset::ALL
            .into_iter()
            .find(|preset| preset.mask() == mask)
    }

    /// 「精简」: whether the box is on the Compact preset (Gain + Celebration hidden).
    pub fn is_short(&self) -> bool {
        self.active_preset() == Some(SystemFilterPreset::Compact)
    }

    pub fn toggle_short(&mut self) {
        if self.is_short() {
            self.apply_preset(SystemFilterPreset::All);
        } else {
            self.apply_preset(SystemFilterPreset::Compact);
        }
    }

    /// 「清空」: the lines up to `serial` leave the box and nothing else.
    pub fn clear(&mut self, serial: u64) {
        self.cleared = serial;
    }

    pub fn cleared(&self) -> u64 {
        self.cleared
    }

    pub fn hidden_mask(&self) -> u8 {
        self.hidden
            .iter()
            .enumerate()
            .fold(0u8, |mask, (i, &hidden)| mask | (u8::from(hidden) << i))
    }

    pub(super) fn log_restarted(&mut self) {
        self.cleared = 0;
    }

    pub fn shows(&self, line: &ChatLine) -> bool {
        (self.cleared == 0 || line.serial > self.cleared) && !self.hides(line.kind())
    }

    pub(super) fn encode_hidden(&self) -> String {
        self.hidden.iter().map(|hidden| if *hidden { '1' } else { '0' }).collect()
    }

    pub(super) fn restore_hidden(&mut self, stored: &str) {
        self.hidden = Default::default();
        for (hidden, stored) in self.hidden.iter_mut().zip(stored.chars()) {
            *hidden = stored == '1';
        }
    }
}

/// How a kind is called where it is offered.
pub fn kind_label(kind: SystemLineKind) -> &'static str {
    match kind {
        SystemLineKind::Other => crate::tr!("其他"),
        SystemLineKind::Announcement => crate::tr!("公告"),
        SystemLineKind::Refusal => crate::tr!("操作提示"),
        SystemLineKind::Loot => crate::tr!("得到物品"),
        SystemLineKind::Gain => crate::tr!("经验和金钱"),
        SystemLineKind::Assistant => crate::tr!("仙侣助手"),
        SystemLineKind::Social => crate::tr!("好友和队伍"),
        SystemLineKind::Celebration => crate::tr!("他人喜报"),
    }
}

/// Visual severity/category color `(r, g, b)` shared by HUD, chat modal, side panel, and mobile.
pub fn kind_color_rgb(kind: SystemLineKind) -> (u8, u8, u8) {
    match kind {
        SystemLineKind::Announcement => (255, 216, 117), // #ffd875 gold/amber urgent alert
        SystemLineKind::Other => (120, 226, 240),        // #78e2f0 bright cyan notice
        SystemLineKind::Refusal => (255, 155, 130),      // #ff9b82 warm coral refusal/tip
        SystemLineKind::Loot => (134, 226, 156),         // #86e29c rare jade loot tint
        SystemLineKind::Celebration => (224, 176, 232),  // #e0b0e8 soft muted lavender celebration
        SystemLineKind::Gain => (194, 184, 156),         // #c2b89c muted parchment exp/gold
        SystemLineKind::Assistant => (146, 200, 255),    // #92c8ff calm sky blue assistant
        SystemLineKind::Social => (168, 224, 198),       // #a8e0c6 soft mint social
    }
}
