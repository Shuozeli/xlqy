//! XLQY 3.0 Player Wardrobe (外观衣橱) & Pet Appearance Transmog (宠物外观幻化)
//! shared pure UI models, aura dye palettes, and build-compiled catalogs.

use crate::tr;

/// Sentinel stored in `weapon_override`, `cloth_class_override`, and
/// `weapon_class_override` when a layer is explicitly hidden.
pub const COSMETIC_HIDE: u8 = 255;

/// Wire encoding on `S2cInventory.{cloth,weapon}_class_override` for forced hide.
pub const WIRE_CLASS_HIDE: u8 = 5;

/// One valid pet appearance entry compiled at build time from pet & gacha tables
/// (`tier`: `2` = 传世神兽, `1` = 珍稀灵兽, `0` = 经典野生).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WardrobePetDef {
    pub name: &'static str,
    pub chr_file: &'static str,
    pub tier: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WardrobeExclusiveUiView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub price_money: u64,
    pub aura_tint_id: u8,
    pub cloth_aura_class: u8,
    pub owned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WardrobeUiState {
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
    pub exclusives: Vec<WardrobeExclusiveUiView>,
}

impl Default for WardrobeUiState {
    fn default() -> Self {
        let p = super::tables::WARDROBE_DEFAULT_PRICES;
        Self {
            cloth_override: 0,
            weapon_override: 0,
            mount_override: 0,
            cloth_class_override: 0,
            weapon_class_override: 0,
            aura_tint: 0,
            pet_skin_override: String::new(),
            owned_exclusives: Vec::new(),
            cloth_price: p[0],
            weapon_price: p[1],
            mount_price: p[2],
            cloth_aura_price: p[3],
            weapon_glow_price: p[4],
            aura_tint_price: p[5],
            pet_standard_price: p[6],
            pet_mythic_price: p[7],
            exclusives: Vec::new(),
        }
    }
}

/// RGBA color multiplier for the independent cloth-aura overlay sprite.
/// Mirrors `xlqy3_shared::v3::wardrobe::aura_tint_rgba`.
pub const fn aura_tint_rgba(tint: u8) -> [f32; 4] {
    match tint {
        1 => [0.42, 0.80, 1.00, 1.0],
        2 => [1.00, 0.38, 0.28, 1.0],
        3 => [0.76, 0.48, 1.00, 1.0],
        4 => [0.35, 0.96, 0.72, 1.0],
        5 => [1.00, 0.84, 0.34, 1.0],
        6 => [1.00, 0.62, 0.84, 1.0],
        7 => [0.88, 0.93, 1.00, 1.0],
        8 => [0.48, 0.52, 0.68, 1.0],
        9 => [0.24, 1.00, 0.88, 1.0],
        10 => [1.00, 0.68, 0.44, 1.0],
        11 => [0.92, 0.62, 1.00, 1.0],
        12 => [0.52, 0.95, 1.00, 1.0],
        13 => [1.00, 0.90, 0.46, 1.0],
        _ => [1.0, 1.0, 1.0, 1.0],
    }
}

/// RGB u8 swatch color for UI buttons and badges.
pub const fn aura_tint_rgb_u8(tint: u8) -> [u8; 3] {
    let rgba = aura_tint_rgba(tint);
    [
        (rgba[0] * 255.0) as u8,
        (rgba[1] * 255.0) as u8,
        (rgba[2] * 255.0) as u8,
    ]
}

/// Localized display label for an aura dye palette id (`0..=13`).
pub fn aura_tint_label(tint: u8) -> &'static str {
    match tint {
        0 => tr!("原色"),
        1 => tr!("霜蓝"),
        2 => tr!("赤焰"),
        3 => tr!("紫霄"),
        4 => tr!("碧玉"),
        5 => tr!("鎏金"),
        6 => tr!("樱粉"),
        7 => tr!("星银"),
        8 => tr!("墨玄"),
        9 => tr!("翠霓"),
        10 => tr!("晨曦"),
        11 => tr!("鸿蒙紫金"),
        12 => tr!("太初玄冰"),
        13 => tr!("九天曜金"),
        _ => tr!("原色"),
    }
}

/// All 10 standard pay-per-change aura dye palette ids.
pub const STANDARD_AURA_TINT_IDS: [u8; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

/// Localized label for cloth/weapon effect class (`0` = follow equip, `1..=4`, `255` = hide).
pub fn effect_class_label(value: u8) -> &'static str {
    match value {
        1 => tr!("法器光效"),
        2 => tr!("宝器光效"),
        3 => tr!("仙器光效"),
        4 => tr!("神器光效"),
        COSMETIC_HIDE => tr!("隐藏"),
        _ => tr!("跟随装备"),
    }
}

/// All 138 valid pet transmog appearances compiled at build time.
pub fn wardrobe_pets() -> &'static [WardrobePetDef] {
    super::tables::WARDROBE_PETS
}

fn profession_code(prof: &str) -> u8 {
    if super::tables::PROF_TAOIST_NAMES.contains(&prof) {
        2
    } else if super::tables::PROF_SCHOLAR_NAMES.contains(&prof) {
        1
    } else {
        0
    }
}

/// The 10 per-profession mounts compiled at build time for `prof`.
pub fn mounts_for_profession(prof: &str) -> Vec<(u8, &'static str)> {
    let key = profession_code(prof);
    super::tables::WARDROBE_MOUNTS
        .iter()
        .filter(|(p, _, _)| *p == key)
        .map(|(_, id, name)| (*id, *name))
        .collect()
}

/// Resolve a profession string to the sprite folder key (`warrior`/`taoist`/`mage`).
pub fn mount_folder_for_profession(prof: &str) -> &'static str {
    match profession_code(prof) {
        2 => "taoist",
        1 => "mage",
        _ => "warrior",
    }
}

/// Localized label for a cloth outfit id (`1..=11`).
pub fn cloth_tier_label(id: u8) -> String {
    if id == 0 {
        tr!("跟随装备").to_owned()
    } else {
        tr!("{}阶时装", id)
    }
}

/// Localized label for a weapon skin id (`0`, `1..=11`, `255` = hide).
pub fn weapon_tier_label(id: u8) -> String {
    match id {
        0 => tr!("跟随装备").to_owned(),
        COSMETIC_HIDE => tr!("隐藏武器").to_owned(),
        n => tr!("{}阶神兵", n),
    }
}
