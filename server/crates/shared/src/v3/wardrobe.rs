//! XLQY 3.0 Player Wardrobe (外观衣橱) & Pet Appearance Transmog (宠物外观幻化).
//!
//! Pure data structures, pricing, aura dye palettes, and cosmetic key parser.
//! Monetization rule: 100% pure in-game `钱` (zero RMB / zero Yuanbao).
//! - Standard fashion/transmog options use pay-per-change (`按次收费`).
//! - Resetting any slot back to equipment/pet default is always free (`0 钱`).
//! - Exclusive cosmetics (`owned_exclusives`) are permanently unlocked with
//!   high-price `钱` and can be switched into for free once owned.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Sentinel value stored in `weapon_override`, `cloth_class_override`, and
/// `weapon_class_override` to explicitly hide the layer.
pub const COSMETIC_HIDE: u8 = 255;

/// Wire encoding on `S2cInventory.{cloth,weapon}_class_override` for forced hide.
/// (`0` = follow equip, `1..=4` = forced class, `5` = forced hidden.)
pub const WIRE_CLASS_HIDE: u8 = 5;

/// Maximum outfit / weapon visual id in player sprite manifest.
pub const MAX_CLOTH_ID: u8 = 11;
pub const MAX_WEAPON_ID: u8 = 11;
/// Maximum per-profession mount visual id in mount catalogue.
pub const MAX_MOUNT_ID: u8 = 10;
/// Maximum equipment effect class (`1` 法 .. `4` 神).
pub const MAX_EFFECT_CLASS: u8 = 4;
/// Standard aura dye palette ids (`1..=10`).
pub const MAX_STANDARD_AURA_TINT: u8 = 10;
/// Extended exclusive aura dye palette ids (`11..=13`).
pub const MAX_AURA_TINT: u8 = 13;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WardrobePrices {
    pub cloth_apply: u64,
    pub weapon_apply: u64,
    pub mount_apply: u64,
    pub cloth_aura_apply: u64,
    pub weapon_glow_apply: u64,
    pub aura_tint_apply: u64,
    pub pet_standard_apply: u64,
    pub pet_mythic_apply: u64,
}

impl Default for WardrobePrices {
    fn default() -> Self {
        Self {
            cloth_apply: 50_000,
            weapon_apply: 50_000,
            mount_apply: 100_000,
            cloth_aura_apply: 100_000,
            weapon_glow_apply: 100_000,
            aura_tint_apply: 100_000,
            pet_standard_apply: 100_000,
            pet_mythic_apply: 300_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WardrobeExclusiveDef {
    pub id: String,
    pub name: String,
    pub description: String,
    pub price_money: u64,
    pub aura_tint_id: u8,
    pub cloth_aura_class: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WardrobeConfig {
    pub schema_version: u32,
    pub prices: WardrobePrices,
    pub exclusives: Vec<WardrobeExclusiveDef>,
}

impl Default for WardrobeConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            prices: WardrobePrices::default(),
            exclusives: vec![
                WardrobeExclusiveDef {
                    id: "exclusive_hongmeng_gold".into(),
                    name: crate::tr!("鸿蒙紫金").into(),
                    description: crate::tr!(
                        "鸿蒙紫气缠绕鎏金流辉，典藏限定光环染色（纯金币永久收藏，切换免费）"
                    )
                    .into(),
                    price_money: 5_000_000,
                    aura_tint_id: 11,
                    cloth_aura_class: 4,
                },
                WardrobeExclusiveDef {
                    id: "exclusive_taichu_frost".into(),
                    name: crate::tr!("太初玄冰").into(),
                    description: crate::tr!(
                        "太初玄冰晶辉映照四方，典藏限定光环染色（纯金币永久收藏，切换免费）"
                    )
                    .into(),
                    price_money: 5_000_000,
                    aura_tint_id: 12,
                    cloth_aura_class: 4,
                },
                WardrobeExclusiveDef {
                    id: "exclusive_jiutian_solar".into(),
                    name: crate::tr!("九天曜金").into(),
                    description: crate::tr!(
                        "九天大日煌煌曜金神辉，典藏限定光环染色（纯金币永久收藏，切换免费）"
                    )
                    .into(),
                    price_money: 8_000_000,
                    aura_tint_id: 13,
                    cloth_aura_class: 4,
                },
            ],
        }
    }
}

impl WardrobeConfig {
    pub fn exclusive_by_id(&self, id: &str) -> Option<&WardrobeExclusiveDef> {
        self.exclusives.iter().find(|e| e.id == id)
    }

    pub fn exclusive_by_aura_tint(&self, tint: u8) -> Option<&WardrobeExclusiveDef> {
        self.exclusives.iter().find(|e| e.aura_tint_id == tint)
    }
}

/// Durable character wardrobe state persisted inside `characters.v3` (`V3PlayerRecord`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerWardrobeState {
    #[serde(default)]
    pub cloth_override: u8,
    #[serde(default)]
    pub weapon_override: u8,
    #[serde(default)]
    pub mount_override: u8,
    #[serde(default)]
    pub cloth_class_override: u8,
    #[serde(default)]
    pub weapon_class_override: u8,
    #[serde(default)]
    pub aura_tint: u8,
    #[serde(default)]
    pub pet_skin_override: String,
    #[serde(default)]
    pub owned_exclusives: BTreeSet<String>,
}

impl PlayerWardrobeState {
    pub fn to_active_cosmetics(&self) -> ActiveCosmetics {
        ActiveCosmetics {
            cloth_override: self.cloth_override,
            weapon_override: self.weapon_override,
            mount_override: self.mount_override,
            cloth_class_override: self.cloth_class_override,
            weapon_class_override: self.weapon_class_override,
            aura_tint: self.aura_tint,
            pet_skin_override: self.pet_skin_override.clone(),
        }
    }
}

/// Runtime mirror attached to `PlayerState` (`#[serde(skip)]`, hydrated on login
/// and on every wardrobe action).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveCosmetics {
    /// `0` = follow equipped clothes, `1..=11` = forced cloth variant.
    pub cloth_override: u8,
    /// `0` = follow equipped weapon, `1..=11` = forced weapon variant, `255` = hide weapon.
    pub weapon_override: u8,
    /// `0` = follow equipped mount, `1..=10` = forced per-profession mount visual.
    pub mount_override: u8,
    /// `0` = follow equipped clothes class, `1..=4` = forced aura class, `255` = hide aura.
    pub cloth_class_override: u8,
    /// `0` = follow equipped weapon class, `1..=4` = forced glow class, `255` = hide glow.
    pub weapon_class_override: u8,
    /// `0` = original aura color, `1..=10` = standard palette, `11..=13` = exclusive palette.
    pub aura_tint: u8,
    /// Empty = follow equipped pet visual; non-empty = pet species name from catalogue.
    pub pet_skin_override: String,
}

impl ActiveCosmetics {
    /// Encode `cloth_class_override` for `S2cInventory.cloth_class_override`:
    /// `0` = derive from equip, `1..=4` = forced class, `5` = forced hidden.
    pub fn wire_cloth_class_override(&self) -> u8 {
        encode_wire_class_override(self.cloth_class_override)
    }

    /// Encode `weapon_class_override` for `S2cInventory.weapon_class_override`.
    pub fn wire_weapon_class_override(&self) -> u8 {
        encode_wire_class_override(self.weapon_class_override)
    }
}

pub const fn encode_wire_class_override(raw: u8) -> u8 {
    match raw {
        1..=4 => raw,
        COSMETIC_HIDE => WIRE_CLASS_HIDE,
        _ => 0,
    }
}

/// Parsed `V3ActionKind::ApplyCosmetic` request from `param_str`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CosmeticApplyRequest {
    Cloth(u8),
    Weapon(u8),
    Mount(u8),
    ClothAura(u8),
    WeaponGlow(u8),
    AuraTint(u8),
    PetSkin(String),
    Exclusive(String),
    ResetAll,
}

/// Parse a wardrobe `ApplyCosmetic` key string.
pub fn parse_cosmetic_apply(param: &str) -> Result<CosmeticApplyRequest, String> {
    let trimmed = param.trim();
    if trimmed == "reset_all" {
        return Ok(CosmeticApplyRequest::ResetAll);
    }
    let Some((kind, val)) = trimmed.split_once(':') else {
        return Err(crate::tr!("无效的外观参数").into());
    };
    let val = val.trim();
    match kind {
        "cloth" => {
            let n: u8 = val
                .parse()
                .map_err(|_| crate::tr!("衣服外观编号无效").to_string())?;
            if n > MAX_CLOTH_ID {
                return Err(crate::tr!("衣服外观编号超出范围（0-11）").into());
            }
            Ok(CosmeticApplyRequest::Cloth(n))
        }
        "weapon" => {
            if val.eq_ignore_ascii_case("hide") {
                return Ok(CosmeticApplyRequest::Weapon(COSMETIC_HIDE));
            }
            let n: u8 = val
                .parse()
                .map_err(|_| crate::tr!("武器外观编号无效").to_string())?;
            if n > MAX_WEAPON_ID {
                return Err(crate::tr!("武器外观编号超出范围（0-11）").into());
            }
            Ok(CosmeticApplyRequest::Weapon(n))
        }
        "mount" => {
            let n: u8 = val
                .parse()
                .map_err(|_| crate::tr!("坐骑幻化编号无效").to_string())?;
            if n > MAX_MOUNT_ID {
                return Err(crate::tr!("坐骑幻化编号超出范围（0-10）").into());
            }
            Ok(CosmeticApplyRequest::Mount(n))
        }
        "cloth_aura" => {
            if val.eq_ignore_ascii_case("hide") {
                return Ok(CosmeticApplyRequest::ClothAura(COSMETIC_HIDE));
            }
            let n: u8 = val
                .parse()
                .map_err(|_| crate::tr!("衣服光环编号无效").to_string())?;
            if n > MAX_EFFECT_CLASS {
                return Err(crate::tr!("衣服光环编号超出范围（0-4）").into());
            }
            Ok(CosmeticApplyRequest::ClothAura(n))
        }
        "weapon_glow" => {
            if val.eq_ignore_ascii_case("hide") {
                return Ok(CosmeticApplyRequest::WeaponGlow(COSMETIC_HIDE));
            }
            let n: u8 = val
                .parse()
                .map_err(|_| crate::tr!("武器流光编号无效").to_string())?;
            if n > MAX_EFFECT_CLASS {
                return Err(crate::tr!("武器流光编号超出范围（0-4）").into());
            }
            Ok(CosmeticApplyRequest::WeaponGlow(n))
        }
        "aura_tint" => {
            let n: u8 = val
                .parse()
                .map_err(|_| crate::tr!("光环染色编号无效").to_string())?;
            if n > MAX_AURA_TINT {
                return Err(crate::tr!("光环染色编号超出范围（0-13）").into());
            }
            Ok(CosmeticApplyRequest::AuraTint(n))
        }
        "pet" => Ok(CosmeticApplyRequest::PetSkin(val.to_owned())),
        "exclusive" => {
            if val.is_empty() {
                return Err(crate::tr!("典藏外观编号不能为空").into());
            }
            Ok(CosmeticApplyRequest::Exclusive(val.to_owned()))
        }
        _ => Err(crate::tr!("不支持的外观类型").into()),
    }
}

/// RGBA color multiplier for the independent cloth-aura overlay sprite.
/// `0` = original neutral white `[1.0, 1.0, 1.0, 1.0]`.
/// `1..=10` = standard palettes; `11..=13` = gold-only exclusive palettes.
pub const fn aura_tint_rgba(tint: u8) -> [f32; 4] {
    match tint {
        1 => [0.42, 0.80, 1.00, 1.0], // 霜蓝
        2 => [1.00, 0.38, 0.28, 1.0], // 赤焰
        3 => [0.76, 0.48, 1.00, 1.0], // 紫霄
        4 => [0.35, 0.96, 0.72, 1.0], // 碧玉
        5 => [1.00, 0.84, 0.34, 1.0], // 鎏金
        6 => [1.00, 0.62, 0.84, 1.0], // 樱粉
        7 => [0.88, 0.93, 1.00, 1.0], // 星银
        8 => [0.48, 0.52, 0.68, 1.0], // 墨玄
        9 => [0.24, 1.00, 0.88, 1.0], // 翠霓
        10 => [1.00, 0.68, 0.44, 1.0], // 晨曦
        11 => [0.92, 0.62, 1.00, 1.0], // 鸿蒙紫金 (典藏)
        12 => [0.52, 0.95, 1.00, 1.0], // 太初玄冰 (典藏)
        13 => [1.00, 0.90, 0.46, 1.0], // 九天曜金 (典藏)
        _ => [1.0, 1.0, 1.0, 1.0],
    }
}

/// Human-readable Chinese palette name (for server feedback messages).
pub fn aura_tint_name(tint: u8) -> &'static str {
    match tint {
        0 => crate::tr!("原色"),
        1 => crate::tr!("霜蓝"),
        2 => crate::tr!("赤焰"),
        3 => crate::tr!("紫霄"),
        4 => crate::tr!("碧玉"),
        5 => crate::tr!("鎏金"),
        6 => crate::tr!("樱粉"),
        7 => crate::tr!("星银"),
        8 => crate::tr!("墨玄"),
        9 => crate::tr!("翠霓"),
        10 => crate::tr!("晨曦"),
        11 => crate::tr!("鸿蒙紫金"),
        12 => crate::tr!("太初玄冰"),
        13 => crate::tr!("九天曜金"),
        _ => crate::tr!("原色"),
    }
}

/// Wire representation of one exclusive gold-only wardrobe item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct V3WardrobeExclusiveWire {
    pub id: String,
    pub name: String,
    pub description: String,
    pub price_money: u64,
    pub aura_tint_id: u8,
    pub cloth_aura_class: u8,
    pub owned: bool,
}

/// Wire representation of `V3WardrobeState` inside `S2cV3State`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct V3WardrobeStateWire {
    pub cloth_override: u8,
    pub weapon_override: u8,
    pub mount_override: u8,
    pub cloth_class_override: u8,
    pub weapon_class_override: u8,
    pub aura_tint: u8,
    pub pet_skin_override: String,
    pub owned_exclusives: Vec<String>,
    pub cloth_price: u64,
    pub weapon_price: u64,
    pub mount_price: u64,
    pub cloth_aura_price: u64,
    pub weapon_glow_price: u64,
    pub aura_tint_price: u64,
    pub pet_standard_price: u64,
    pub pet_mythic_price: u64,
    pub exclusives: Vec<V3WardrobeExclusiveWire>,
}

pub(crate) fn encode_wardrobe_fb<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    w: &V3WardrobeStateWire,
) -> flatbuffers::WIPOffset<crate::proto::wrapper::xlqy3::proto::V3WardrobeState<'a>> {
    use crate::proto::wrapper::xlqy3::proto as p;
    let pet_skin_override = b.create_string(&w.pet_skin_override);
    let owned_offs: Vec<_> = w
        .owned_exclusives
        .iter()
        .map(|s| b.create_string(s))
        .collect();
    let owned_exclusives = b.create_vector(&owned_offs);
    let excl_offs: Vec<_> = w
        .exclusives
        .iter()
        .map(|e| {
            let id = b.create_string(&e.id);
            let name = b.create_string(&e.name);
            let description = b.create_string(&e.description);
            p::V3WardrobeExclusive::create(
                b,
                &p::V3WardrobeExclusiveArgs {
                    id: Some(id),
                    name: Some(name),
                    description: Some(description),
                    price_money: e.price_money,
                    aura_tint_id: e.aura_tint_id,
                    cloth_aura_class: e.cloth_aura_class,
                    owned: e.owned,
                },
            )
        })
        .collect();
    let exclusives = b.create_vector(&excl_offs);
    p::V3WardrobeState::create(
        b,
        &p::V3WardrobeStateArgs {
            cloth_override: w.cloth_override,
            weapon_override: w.weapon_override,
            mount_override: w.mount_override,
            cloth_class_override: w.cloth_class_override,
            weapon_class_override: w.weapon_class_override,
            aura_tint: w.aura_tint,
            pet_skin_override: Some(pet_skin_override),
            owned_exclusives: Some(owned_exclusives),
            cloth_price: w.cloth_price,
            weapon_price: w.weapon_price,
            mount_price: w.mount_price,
            cloth_aura_price: w.cloth_aura_price,
            weapon_glow_price: w.weapon_glow_price,
            aura_tint_price: w.aura_tint_price,
            pet_standard_price: w.pet_standard_price,
            pet_mythic_price: w.pet_mythic_price,
            exclusives: Some(exclusives),
        },
    )
}

pub(crate) fn decode_wardrobe_fb(
    w: crate::proto::wrapper::xlqy3::proto::V3WardrobeState<'_>,
) -> V3WardrobeStateWire {
    V3WardrobeStateWire {
        cloth_override: w.cloth_override(),
        weapon_override: w.weapon_override(),
        mount_override: w.mount_override(),
        cloth_class_override: w.cloth_class_override(),
        weapon_class_override: w.weapon_class_override(),
        aura_tint: w.aura_tint(),
        pet_skin_override: w.pet_skin_override().unwrap_or_default().to_string(),
        owned_exclusives: w
            .owned_exclusives()
            .map(|v| v.iter().map(str::to_owned).collect())
            .unwrap_or_default(),
        cloth_price: w.cloth_price(),
        weapon_price: w.weapon_price(),
        mount_price: w.mount_price(),
        cloth_aura_price: w.cloth_aura_price(),
        weapon_glow_price: w.weapon_glow_price(),
        aura_tint_price: w.aura_tint_price(),
        pet_standard_price: w.pet_standard_price(),
        pet_mythic_price: w.pet_mythic_price(),
        exclusives: w
            .exclusives()
            .map(|v| {
                v.iter()
                    .map(|e| V3WardrobeExclusiveWire {
                        id: e.id().unwrap_or_default().to_string(),
                        name: e.name().unwrap_or_default().to_string(),
                        description: e.description().unwrap_or_default().to_string(),
                        price_money: e.price_money(),
                        aura_tint_id: e.aura_tint_id(),
                        cloth_aura_class: e.cloth_aura_class(),
                        owned: e.owned(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_all_cosmetic_keys_and_reject_invalid() {
        assert_eq!(parse_cosmetic_apply("cloth:0"), Ok(CosmeticApplyRequest::Cloth(0)));
        assert_eq!(parse_cosmetic_apply("cloth:11"), Ok(CosmeticApplyRequest::Cloth(11)));
        assert!(parse_cosmetic_apply("cloth:12").is_err());
        assert_eq!(
            parse_cosmetic_apply("weapon:hide"),
            Ok(CosmeticApplyRequest::Weapon(COSMETIC_HIDE))
        );
        assert_eq!(parse_cosmetic_apply("mount:10"), Ok(CosmeticApplyRequest::Mount(10)));
        assert!(parse_cosmetic_apply("mount:11").is_err());
        assert_eq!(
            parse_cosmetic_apply("cloth_aura:hide"),
            Ok(CosmeticApplyRequest::ClothAura(COSMETIC_HIDE))
        );
        assert_eq!(
            parse_cosmetic_apply("weapon_glow:4"),
            Ok(CosmeticApplyRequest::WeaponGlow(4))
        );
        assert_eq!(parse_cosmetic_apply("aura_tint:13"), Ok(CosmeticApplyRequest::AuraTint(13)));
        assert!(parse_cosmetic_apply("aura_tint:14").is_err());
        assert_eq!(
            parse_cosmetic_apply("pet:冬之仙子"),
            Ok(CosmeticApplyRequest::PetSkin("冬之仙子".into()))
        );
        assert_eq!(
            parse_cosmetic_apply("pet:"),
            Ok(CosmeticApplyRequest::PetSkin(String::new()))
        );
        assert_eq!(
            parse_cosmetic_apply("exclusive:exclusive_hongmeng_gold"),
            Ok(CosmeticApplyRequest::Exclusive("exclusive_hongmeng_gold".into()))
        );
        assert_eq!(parse_cosmetic_apply("reset_all"), Ok(CosmeticApplyRequest::ResetAll));
        assert!(parse_cosmetic_apply("unknown:1").is_err());
    }

    #[test]
    fn aura_tint_palette_covers_standard_and_exclusive() {
        assert_eq!(aura_tint_rgba(0), [1.0, 1.0, 1.0, 1.0]);
        for id in 1..=MAX_AURA_TINT {
            let rgba = aura_tint_rgba(id);
            assert_eq!(rgba[3], 1.0);
            assert_ne!(rgba, [1.0, 1.0, 1.0, 1.0], "tint {id} must be visibly distinct");
        }
        assert_eq!(aura_tint_rgba(99), [1.0, 1.0, 1.0, 1.0]);
    }
}
