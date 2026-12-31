//! Enum parsers from JSON string tags to FlatBuffers enums.

use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, Result};

pub fn parse_entity_kind(s: &str) -> Result<fb::EntityKindStorage> {
    Ok(match s {
        "Unspecified" | "" => fb::EntityKindStorage::Unspecified,
        "Player" => fb::EntityKindStorage::Player,
        "FriendlyNpc" => fb::EntityKindStorage::FriendlyNpc,
        "TaskObject" => fb::EntityKindStorage::TaskObject,
        "Enemy" => fb::EntityKindStorage::Enemy,
        "Pet" => fb::EntityKindStorage::Pet,
        "Summon" => fb::EntityKindStorage::Summon,
        other => bail!("unknown EntityKind '{other}'"),
    })
}

pub fn parse_entity_interaction(s: &str) -> Result<fb::EntityInteractionStorage> {
    Ok(match s {
        "Unspecified" | "" => fb::EntityInteractionStorage::Unspecified,
        "Talk" => fb::EntityInteractionStorage::Talk,
        "PassiveAttack" => fb::EntityInteractionStorage::PassiveAttack,
        "ActiveAttack" => fb::EntityInteractionStorage::ActiveAttack,
        "Item" => fb::EntityInteractionStorage::Item,
        "Dig" => fb::EntityInteractionStorage::Dig,
        "Gather" => fb::EntityInteractionStorage::Gather,
        other => bail!("unknown EntityInteraction '{other}'"),
    })
}

pub fn parse_wu_xing(s: &str) -> Result<fb::WuXingStorage> {
    Ok(match s {
        "Unspecified" | "" => fb::WuXingStorage::Unspecified,
        "None" => fb::WuXingStorage::None,
        "Metal" => fb::WuXingStorage::Metal,
        "Wood" => fb::WuXingStorage::Wood,
        "Water" => fb::WuXingStorage::Water,
        "Fire" => fb::WuXingStorage::Fire,
        "Earth" => fb::WuXingStorage::Earth,
        other => bail!("unknown WuXing '{other}'"),
    })
}

pub fn parse_shop_currency(s: &str) -> Result<fb::ShopCurrencyStorage> {
    Ok(match s {
        "unspecified" | "" => fb::ShopCurrencyStorage::Unspecified,
        "gold" | "仙币" => fb::ShopCurrencyStorage::Gold,
        "item_gold" | "元宝" => fb::ShopCurrencyStorage::ItemGold,
        other => bail!("unknown ShopCurrency '{other}'"),
    })
}

pub fn parse_shop_kind(s: &str) -> Result<fb::ShopKindStorage> {
    Ok(match s {
        "unspecified" | "" => fb::ShopKindStorage::Unspecified,
        "normal" => fb::ShopKindStorage::Normal,
        "cash" => fb::ShopKindStorage::Cash,
        other => bail!("unknown ShopKind '{other}'"),
    })
}

pub fn parse_map_track(s: &str) -> Result<fb::MapTrackKind> {
    Ok(match s {
        "city" => fb::MapTrackKind::City,
        "east_china" => fb::MapTrackKind::EastChina,
        "central_china" => fb::MapTrackKind::CentralChina,
        "secret_realm" => fb::MapTrackKind::SecretRealm,
        other => bail!("unknown MapTrack '{other}'"),
    })
}

pub fn parse_equip_tier(s: &str) -> Result<fb::EquipTierKind> {
    Ok(match s {
        "mortal" => fb::EquipTierKind::Mortal,
        "spirit" => fb::EquipTierKind::Spirit,
        "treasure" => fb::EquipTierKind::Treasure,
        "immortal" => fb::EquipTierKind::Immortal,
        "divine" => fb::EquipTierKind::Divine,
        other => bail!("unknown EquipTier '{other}'"),
    })
}
