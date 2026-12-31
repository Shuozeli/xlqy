//! Typed XLQY 3.0 client→server binary FlatBuffers actions (`C2sV3Action`).

use super::UiEquipFilterRule;

/// Typed XLQY 3.0 client→server binary FlatBuffers action (`C2sV3Action`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum V3ActionRequest {
    Status,
    SecretRealmTravel(String),
    GachaPull,
    GachaPull10,
    OneClickRecycle,
    /// Recycle a single equipment piece in `equip_bag` by `item_uid`.
    RecycleSingleEquip(u64),
    /// Summon/equip a pet or mount from the V3 Infinite Vault (`item_bag`) by `item_uid`.
    SummonV3Pet(u64),
    UpdateEquipFilter {
        min_tier: u8,
        min_affixes: u8,
        min_gold_affixes: u8,
    },
    /// Save full composable multi-dimensional equipment filter rule.
    UpdateEquipFilterRule(UiEquipFilterRule),
    TempEnchant24h {
        item_uid: u64,
        enchant_id: String,
    },
    /// The same for an ordinary item: `<enchantment>@equip:<n>` or
    /// `<enchantment>@bag:<n>`.
    TempEnchantOrdinary(String),
    /// Put on a piece from 3.0's own bag (`item_uid`).
    WearEquipment(u64),
    TowerChallenge,
    /// Equip an owned title overhead by ID, or pass `""` to hide the overhead title.
    EquipTitle(String),
    /// Move a V3 Infinite Equipment Bag item (`item_uid`) onto the player's stall (`SlotRef::Sale`).
    ListEquipToStall(u64),
    /// Move a tradable V3 Infinite Vault stack item (`item_name`, `quantity`, 0 = up to 99) onto the player's stall.
    ListStackToStall {
        item_name: String,
        quantity: u64,
    },
    /// Instant 「灵气滤鼎」 seawater-filter purification (`batches == 0` means filter all).
    FilterPurify {
        recipe_id: String,
        batches: u64,
    },
    /// Player alchemy / pharmacy / talisman / repair-kit crafting.
    AlchemyCraft {
        recipe_id: String,
        batches: u64,
    },
    /// 0-money pure-material equipment repair (`"all"` or `"tier:<0..4>"`).
    MaterialRepair(String),
    /// Teleport to the entrance of a Land Scroll map (`土地卷轴`, entrance-only).
    LandScrollTravel(String),
    /// Clear a transformed body (`ChangeBody`/`SetBody`, high byte 1..=6).
    RevertBody,
}
