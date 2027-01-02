//! Typed direct-trade input and the 合成 list identities.

/// 交易窗按钮 (Trade.cpp): 锁定/交易/取消
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeAct {
    Lock,
    Unlock,
    Confirm,
    Cancel,
}
impl TradeAct {
    pub fn verb(self) -> &'static str {
        match self {
            TradeAct::Lock => "tradelock",
            TradeAct::Unlock => "tradeunlock",
            TradeAct::Confirm => "tradeok",
            TradeAct::Cancel => "tradecancel",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            TradeAct::Lock => "锁定",
            TradeAct::Unlock => "解锁",
            TradeAct::Confirm => "交易",
            TradeAct::Cancel => "取消",
        }
    }
}

/// Complete typed direct-trade input. Unlike the historical generic action
/// strings, slot and gold identities remain structured through the app and
/// FlatBuffers boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeIntent {
    Lock,
    Unlock,
    Confirm,
    Cancel,
    AddItem { bag_slot: u16, offer_slot: u8 },
    RemoveItem { offer_slot: u8 },
    SetGold { gold: u64 },
}

/// The three independent `KmUiListBox` instances in `Combined.cpp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraftList {
    Operations,
    Recipes,
    Requirements,
}

impl From<TradeAct> for TradeIntent {
    fn from(value: TradeAct) -> Self {
        match value {
            TradeAct::Lock => Self::Lock,
            TradeAct::Unlock => Self::Unlock,
            TradeAct::Confirm => Self::Confirm,
            TradeAct::Cancel => Self::Cancel,
        }
    }
}

impl TradeIntent {
    pub fn verb(self) -> &'static str {
        match self {
            Self::Lock => "tradelock",
            Self::Unlock => "tradeunlock",
            Self::Confirm => "tradeok",
            Self::Cancel => "tradecancel",
            Self::AddItem { .. } => "tradeadd",
            Self::RemoveItem { .. } => "traderemove",
            Self::SetGold { .. } => "tradegold",
        }
    }
}
