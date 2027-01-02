//! Typed XLQY 3.0 client→server binary FlatBuffers actions (`C2sV3Action`).

use super::UiEquipFilterRule;

/// Typed XLQY 3.0 client→server binary FlatBuffers action (`C2sV3Action`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum V3ActionRequest {
    Status,
    SecretRealmTravel(String),
    /// Timed secret-realm travel/renewal (`minutes == 0` = free re-entry if active,
    /// `minutes > 0` = buy/extend that tier in place or enter).
    SecretRealmTravelTimed {
        id: String,
        minutes: u32,
    },
    GachaPull,
    GachaPull10,
    OneClickRecycle,
    /// Recycle a single equipment piece in `world.bag` by physical bag slot (`param_str = "bag:<slot>"`).
    RecycleBagSlot(u16),
    UpdateEquipFilter {
        min_tier: u8,
        min_affixes: u8,
        min_gold_affixes: u8,
    },
    /// Save full composable multi-dimensional equipment filter rule.
    UpdateEquipFilterRule(UiEquipFilterRule),
    /// 24h enchantment on an equipped or carried item: `<enchantment>@equip:<n>`
    /// or `<enchantment>@bag:<n>`.
    TempEnchantOrdinary(String),
    TowerChallenge,
    /// Equip an owned title overhead by ID, or pass `""` to hide the overhead title.
    EquipTitle(String),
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
    /// Unlock a permanent pure-gold exclusive wardrobe cosmetic by id.
    UnlockCosmetic(String),
    /// Apply a pay-per-change wardrobe override, free reset, or owned exclusive.
    ApplyCosmetic(String),
}
