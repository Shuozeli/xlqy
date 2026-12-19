use serde::{Deserialize, Serialize};

use crate::models::AssistantRuntimeStopReason;

/// The `assistant.fbs` `AssistantStopReason` value of a stop reason (the
/// same mapping the assistant state frames use).
pub fn stop_reason_code(reason: AssistantRuntimeStopReason) -> u8 {
    crate::encode::assistant_stop_reason_to_gen(reason).0
}

/// 日志 category (`player_log.fbs` `PlayerLogCategory`; 0 = all, filter only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum PlayerLogCategory {
    #[default]
    All = 0,
    Combat = 1,
    Drop = 2,
    Item = 3,
    Upgrade = 4,
    Trade = 5,
    Quest = 6,
    Level = 7,
    Death = 8,
    Gold = 9,
    System = 10,
}

impl PlayerLogCategory {
    pub const ENTRY_CATEGORIES: [Self; 10] = [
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
    pub fn from_u8(value: u8) -> Self {
        Self::ENTRY_CATEGORIES
            .into_iter()
            .find(|category| *category as u8 == value)
            .unwrap_or(Self::All)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::tr!("全部"),
            Self::Combat => crate::tr!("战斗"),
            Self::Drop => crate::tr!("掉落"),
            Self::Item => crate::tr!("物品"),
            Self::Upgrade => crate::tr!("强化"),
            Self::Trade => crate::tr!("交易"),
            Self::Quest => "任务",
            Self::Level => crate::tr!("升级"),
            Self::Death => crate::tr!("死亡"),
            Self::Gold => crate::tr!("金钱"),
            Self::System => "系统",
        }
    }
}

/// What happened (`player_log.fbs` `PlayerLogKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum PlayerLogKind {
    #[default]
    Unknown = 0,
    Kill = 1,
    Pickup = 2,
    ItemGained = 3,
    ItemLost = 4,
    ShopBuy = 5,
    ShopSell = 6,
    TradeGold = 7,
    UpgradeSucceeded = 8,
    UpgradeFailed = 9,
    ItemTierUp = 10,
    QuestAccepted = 11,
    QuestCompleted = 12,
    PlayerLevelUp = 13,
    PetLevelUp = 14,
    Died = 15,
    GoldChanged = 16,
    AssistantStarted = 17,
    AssistantStopped = 18,
    /// 40-49: equipment progression v2 (`player_log.fbs`).
    EquipmentEffectExpired = 40,
    EquipmentEffectApplied = 41,
    EquipmentForged = 42,
    EquipmentRefined = 43,
    /// 60-69: 挂机 batch 3 (`player_log.fbs`). 60 and 61 were written by the
    /// removed 任务挂机 (2026-11-23): no longer recorded, but entries already
    /// in a save still decode and render.
    AfkTaskSkipped = 60,
    AfkQuestStopped = 61,
    OfflineSettled = 62,
}

impl PlayerLogKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Kill,
            2 => Self::Pickup,
            3 => Self::ItemGained,
            4 => Self::ItemLost,
            5 => Self::ShopBuy,
            6 => Self::ShopSell,
            7 => Self::TradeGold,
            8 => Self::UpgradeSucceeded,
            9 => Self::UpgradeFailed,
            10 => Self::ItemTierUp,
            11 => Self::QuestAccepted,
            12 => Self::QuestCompleted,
            13 => Self::PlayerLevelUp,
            14 => Self::PetLevelUp,
            15 => Self::Died,
            16 => Self::GoldChanged,
            17 => Self::AssistantStarted,
            18 => Self::AssistantStopped,
            40 => Self::EquipmentEffectExpired,
            41 => Self::EquipmentEffectApplied,
            42 => Self::EquipmentForged,
            43 => Self::EquipmentRefined,
            60 => Self::AfkTaskSkipped,
            61 => Self::AfkQuestStopped,
            62 => Self::OfflineSettled,
            _ => Self::Unknown,
        }
    }
}

/// `ShopBuy`/`ShopSell` keep the shop currency in `before`.
pub const CURRENCY_GOLD: i32 = 1;
pub const CURRENCY_ITEM_GOLD: i32 = 2;

/// `Died` keeps the killer's kind in `before` (0 = unknown, e.g. poison).
pub const KILLER_MONSTER: i32 = 1;
pub const KILLER_PLAYER: i32 = 2;

/// One durable entry. Short serde keys keep the 1,000-entry save small.
/// `subject`: monster / item / quest / pet name; `subject_id`: item template
/// id when known; `counterpart`: trade partner or an item's previous name;
/// `place`: map. `quantity`: item count or a kill's experience; `amount`: a
/// price or the gold balance; `before`/`after`: level, star, tier or currency.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerLogEntry {
    pub seq: u64,
    pub at: u64,
    pub cat: PlayerLogCategory,
    pub kind: PlayerLogKind,
    #[serde(default, rename = "subj", skip_serializing_if = "String::is_empty")]
    pub subject: String,
    #[serde(default, rename = "id", skip_serializing_if = "String::is_empty")]
    pub subject_id: String,
    #[serde(default, rename = "who", skip_serializing_if = "String::is_empty")]
    pub counterpart: String,
    #[serde(default, rename = "map", skip_serializing_if = "String::is_empty")]
    pub place: String,
    #[serde(default, rename = "qty", skip_serializing_if = "is_zero")]
    pub quantity: i64,
    #[serde(default, rename = "amt", skip_serializing_if = "is_zero")]
    pub amount: i64,
    #[serde(default, rename = "gold", skip_serializing_if = "is_zero")]
    pub gold_delta: i64,
    #[serde(default, rename = "from", skip_serializing_if = "is_zero_i32")]
    pub before: i32,
    #[serde(default, rename = "to", skip_serializing_if = "is_zero_i32")]
    pub after: i32,
}

fn is_zero(value: &i64) -> bool {
    *value == 0
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

fn entry(cat: PlayerLogCategory, kind: PlayerLogKind) -> PlayerLogEntry {
    PlayerLogEntry {
        cat,
        kind,
        ..PlayerLogEntry::default()
    }
}

fn count(quantity: u64) -> i64 {
    i64::try_from(quantity).unwrap_or(i64::MAX)
}

/// Typed constructors; `PlayerEventLog::push` assigns `seq` and `at`.
impl PlayerLogEntry {
    pub fn kill(monster: &str, map: &str, exp: i64) -> Self {
        Self {
            subject: monster.into(),
            place: crate::map_key::base_map_name(map).into(),
            quantity: exp.max(0),
            ..entry(PlayerLogCategory::Combat, PlayerLogKind::Kill)
        }
    }

    pub fn pickup(item: &str, template_id: &str, quantity: u64) -> Self {
        Self {
            subject: item.into(),
            subject_id: template_id.into(),
            quantity: count(quantity),
            ..entry(PlayerLogCategory::Drop, PlayerLogKind::Pickup)
        }
    }

    /// Any other committed item receipt (quest/NPC reward, craft, grant).
    pub fn item_gained(item: &str, quantity: u64) -> Self {
        Self {
            subject: item.into(),
            quantity: count(quantity),
            ..entry(PlayerLogCategory::Item, PlayerLogKind::ItemGained)
        }
    }

    /// One item handed over in a player trade (`received` from `partner`).
    pub fn trade_item(
        received: bool,
        item: &str,
        template_id: &str,
        quantity: u64,
        partner: &str,
    ) -> Self {
        let kind = if received {
            PlayerLogKind::ItemGained
        } else {
            PlayerLogKind::ItemLost
        };
        Self {
            subject: item.into(),
            subject_id: template_id.into(),
            counterpart: partner.into(),
            quantity: count(quantity),
            ..entry(PlayerLogCategory::Trade, kind)
        }
    }

    pub fn trade_gold(partner: &str, gold_delta: i64) -> Self {
        Self {
            counterpart: partner.into(),
            gold_delta,
            ..entry(PlayerLogCategory::Trade, PlayerLogKind::TradeGold)
        }
    }

    /// `currency`: [`CURRENCY_GOLD`] or [`CURRENCY_ITEM_GOLD`].
    pub fn shop(bought: bool, item: &str, quantity: u64, total_price: u64, currency: i32) -> Self {
        let kind = if bought {
            PlayerLogKind::ShopBuy
        } else {
            PlayerLogKind::ShopSell
        };
        let price = count(total_price);
        let gold_delta = match (currency == CURRENCY_GOLD, bought) {
            (false, _) => 0,
            (true, true) => -price,
            (true, false) => price,
        };
        Self {
            subject: item.into(),
            quantity: count(quantity),
            amount: price,
            gold_delta,
            before: currency,
            ..entry(PlayerLogCategory::Trade, kind)
        }
    }

    pub fn upgrade(
        item: &str,
        succeeded: bool,
        star_before: u8,
        star_after: u8,
        gold_spent: u64,
    ) -> Self {
        let kind = if succeeded {
            PlayerLogKind::UpgradeSucceeded
        } else {
            PlayerLogKind::UpgradeFailed
        };
        Self {
            subject: item.into(),
            before: i32::from(star_before),
            after: i32::from(star_after),
            gold_delta: -count(gold_spent),
            ..entry(PlayerLogCategory::Upgrade, kind)
        }
    }

    /// 欧冶子 one-step upgrade: the item became the next tier's template.
    pub fn tier_up(
        old_name: &str,
        new_name: &str,
        template_id: &str,
        tiers: (u8, u8),
        gold_spent: u64,
    ) -> Self {
        Self {
            subject: new_name.into(),
            subject_id: template_id.into(),
            counterpart: old_name.into(),
            before: i32::from(tiers.0),
            after: i32::from(tiers.1),
            gold_delta: -count(gold_spent),
            ..entry(PlayerLogCategory::Upgrade, PlayerLogKind::ItemTierUp)
        }
    }

    /// A timed scroll effect on `item` ran out (`effect` = its label).
    pub fn equipment_effect_expired(item: &str, effect: &str) -> Self {
        Self {
            subject: item.into(),
            counterpart: effect.into(),
            ..entry(PlayerLogCategory::Upgrade, PlayerLogKind::EquipmentEffectExpired)
        }
    }

    /// A timed scroll effect was added to or extended on `item`.
    pub fn equipment_effect_applied(item: &str, effect: &str, days_left: u16) -> Self {
        Self {
            subject: item.into(),
            counterpart: effect.into(),
            after: i32::from(days_left),
            ..entry(PlayerLogCategory::Upgrade, PlayerLogKind::EquipmentEffectApplied)
        }
    }

    /// 锻造神器: `item` became a 神器 (`before`/`after` = source class).
    pub fn equipment_forged(item: &str, template_id: &str, gold_spent: u64) -> Self {
        Self {
            subject: item.into(),
            subject_id: template_id.into(),
            before: 3,
            after: 4,
            gold_delta: -count(gold_spent),
            ..entry(PlayerLogCategory::Upgrade, PlayerLogKind::EquipmentForged)
        }
    }

    /// 洗练: the player kept a candidate on `item`; `lines` is its text.
    pub fn equipment_refined(item: &str, lines: &str, stones: u16) -> Self {
        Self {
            subject: item.into(),
            counterpart: lines.into(),
            quantity: i64::from(stones),
            ..entry(PlayerLogCategory::Upgrade, PlayerLogKind::EquipmentRefined)
        }
    }

    pub fn quest(accepted: bool, title: &str) -> Self {
        let kind = if accepted {
            PlayerLogKind::QuestAccepted
        } else {
            PlayerLogKind::QuestCompleted
        };
        Self {
            subject: title.into(),
            ..entry(PlayerLogCategory::Quest, kind)
        }
    }

    pub fn player_level(before: u8, after: u8) -> Self {
        Self {
            before: i32::from(before),
            after: i32::from(after),
            ..entry(PlayerLogCategory::Level, PlayerLogKind::PlayerLevelUp)
        }
    }

    pub fn pet_level(pet: &str, before: i32, after: i32) -> Self {
        Self {
            subject: pet.into(),
            before,
            after,
            ..entry(PlayerLogCategory::Level, PlayerLogKind::PetLevelUp)
        }
    }

    pub fn died(map: &str) -> Self {
        Self {
            place: crate::map_key::base_map_name(map).into(),
            ..entry(PlayerLogCategory::Death, PlayerLogKind::Died)
        }
    }

    /// Killed by a monster or a player (`killer_kind`: [`KILLER_MONSTER`] /
    /// [`KILLER_PLAYER`]); the killer's name is the counterpart.
    pub fn died_by(map: &str, killer: &str, killer_kind: i32) -> Self {
        Self {
            counterpart: killer.into(),
            before: killer_kind,
            ..Self::died(map)
        }
    }

    /// Items handed to an NPC or consumed by a quest script (`TakeItem`).
    pub fn item_handed_over(item: &str, template_id: &str, quantity: u64) -> Self {
        Self {
            subject: item.into(),
            subject_id: template_id.into(),
            quantity: count(quantity),
            ..entry(PlayerLogCategory::Item, PlayerLogKind::ItemLost)
        }
    }

    /// 挂机 stopped; `before` keeps the wire `AssistantStopReason` value
    /// (0 = none known).
    pub fn assistant_stopped(reason: AssistantRuntimeStopReason) -> Self {
        Self {
            before: i32::from(stop_reason_code(reason)),
            ..Self::assistant(false)
        }
    }

    pub fn gold_changed(gold_delta: i64, balance: u64) -> Self {
        Self {
            gold_delta,
            amount: count(balance),
            ..entry(PlayerLogCategory::Gold, PlayerLogKind::GoldChanged)
        }
    }

    /// 离线挂机结算: `minutes` paid, 元神 and 仙币 granted.
    pub fn offline_settled(minutes: u32, numen: i64, gold: i64) -> Self {
        Self {
            quantity: i64::from(minutes),
            amount: numen,
            gold_delta: gold,
            ..entry(PlayerLogCategory::System, PlayerLogKind::OfflineSettled)
        }
    }

    pub fn assistant(started: bool) -> Self {
        let kind = if started {
            PlayerLogKind::AssistantStarted
        } else {
            PlayerLogKind::AssistantStopped
        };
        entry(PlayerLogCategory::System, kind)
    }
}
