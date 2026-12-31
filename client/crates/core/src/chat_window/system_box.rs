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
pub const HIDEABLE_KINDS: [SystemLineKind; 5] = [
    SystemLineKind::Gain,
    SystemLineKind::Loot,
    SystemLineKind::Refusal,
    SystemLineKind::Assistant,
    SystemLineKind::Social,
];

/// The kinds the 系统 tab can be narrowed to; what was picked up has a tab of
/// its own.
pub const LISTED_KINDS: [SystemLineKind; 6] = [
    SystemLineKind::Announcement,
    SystemLineKind::Refusal,
    SystemLineKind::Gain,
    SystemLineKind::Assistant,
    SystemLineKind::Social,
    SystemLineKind::Other,
];

/// What 「精简」 hides with one click.
const SHORT_KINDS: [SystemLineKind; 1] = [SystemLineKind::Gain];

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

    /// 「精简」: whether experience, money and the like are left out.
    pub fn is_short(&self) -> bool {
        SHORT_KINDS.iter().all(|kind| self.hides(*kind))
    }

    pub fn toggle_short(&mut self) {
        let short = !self.is_short();
        for kind in SHORT_KINDS {
            self.set_hidden(kind, short);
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
    }
}
