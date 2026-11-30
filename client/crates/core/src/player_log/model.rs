/// 日志 category (`PlayerLogCategory` on the wire; 0 = all, a filter only).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LogCategory {
    #[default]
    All,
    Combat,
    Drop,
    Item,
    Upgrade,
    Trade,
    Quest,
    Level,
    Death,
    Gold,
    System,
}

impl LogCategory {
    /// Filter chips in display order (全部 first).
    pub const FILTERS: [Self; 11] = [
        Self::All,
        Self::Combat,
        Self::Drop,
        Self::Item,
        Self::Upgrade,
        Self::Trade,
        Self::Quest,
        Self::Level,
        Self::Death,
        Self::Gold,
        Self::System,
    ];

    /// Unknown wire values filter nothing out (= `All`).
    pub fn from_wire(value: u8) -> Self {
        Self::FILTERS
            .get(usize::from(value))
            .copied()
            .unwrap_or(Self::All)
    }

    pub fn wire_value(self) -> u8 {
        Self::FILTERS
            .iter()
            .position(|category| *category == self)
            .unwrap_or(0) as u8
    }

    pub fn label(self) -> &'static str {
        [
            crate::tr!("全部"), crate::tr!("战斗"), crate::tr!("掉落"), crate::tr!("物品"), crate::tr!("强化"), "交易", "任务", crate::tr!("升级"), "死亡", crate::tr!("金钱"), "系统",
        ][usize::from(self.wire_value())]
    }

    fn matches(self, entry: &LogEntry) -> bool {
        self == Self::All || entry.category == self
    }
}

/// One entry as the server sent it: its line plus the typed fields clients
/// use (icons by `subject`, `kind` = wire `PlayerLogKind`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogEntry {
    pub seq: u64,
    pub at_unix_ms: u64,
    pub category: LogCategory,
    pub kind: u8,
    pub text: String,
    pub subject: String,
    pub quantity: i64,
}

impl LogEntry {
    pub(super) fn in_filter(&self, filter: LogCategory) -> bool {
        filter.matches(self)
    }
}

/// One `S2cPlayerLogPage`, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogPage {
    pub entries: Vec<LogEntry>,
    pub request_before_seq: u64,
    pub category: LogCategory,
    pub next_before_seq: u64,
    pub throttled: bool,
}
