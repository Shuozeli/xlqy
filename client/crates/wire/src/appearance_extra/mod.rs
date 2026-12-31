//! The player/mount sprite `extra` equipment projection and the source
//! equipment-effect classes (`m_ClothClass`/`m_WeaponClass`).

use xlqy_core::ItemInstance;

/// Source equipment slots (`GetItemByIndex(5)` clothes, `(7)` weapon).
const CLOTHES_SLOT: i64 = 5;
const WEAPON_SLOT: i64 = 7;

/// `cloth=&weapon=` plus the class keys, written only when nonzero so the
/// plain projection stays byte-identical.
pub(crate) fn sprite_extra(cloth: u16, weapon: u16, cloth_class: u8, weapon_class: u8) -> String {
    let mut extra = format!("cloth={}&weapon={}", (cloth & 0xff).max(1), weapon & 0xff);
    if cloth_class != 0 {
        extra.push_str(&format!("&cloth_class={cloth_class}"));
    }
    if weapon_class != 0 {
        extra.push_str(&format!("&weapon_class={weapon_class}"));
    }
    extra
}

/// Whether `cloth` holds a transformed body (`ChangeBody`/`SetBody`, high byte 1..=6).
pub(crate) fn is_body_transformed(cloth: u16) -> bool {
    (1..=6).contains(&(cloth >> 8))
}

/// The visible classes for a source appearance: `KmNpc::UpdateEquip`
/// (KmNpc.cpp:2013-2064) shows no effect for a transformed body (high byte
/// 1-6) or the wedding outfit (8), no aura without a clothes id and no glow
/// without a weapon. Classes outside 1..=4 have no source image.
pub(crate) fn visible_classes(
    cloth: u16,
    weapon: u16,
    cloth_class: u8,
    weapon_class: u8,
) -> (u8, u8) {
    let body = cloth >> 8;
    if is_body_transformed(cloth) || body == 8 {
        return (0, 0);
    }
    let class = |present: bool, class: u8| {
        if present && (1..=4).contains(&class) {
            class
        } else {
            0
        }
    };
    (
        class(cloth & 0xff != 0, cloth_class),
        class(weapon & 0xff != 0, weapon_class),
    )
}

/// The local character's own classes, read from its equipment like the
/// source client does for `TYPE_SPC` (KmNpc.cpp:2028-2038).
pub(crate) fn own_classes(equip: &[ItemInstance], cloth: u16, weapon: u16) -> (u8, u8) {
    let class = |slot| {
        equip
            .iter()
            .find(|item| item.i == slot)
            .and_then(|item| u8::try_from(item.item_class).ok())
            .unwrap_or(0)
    };
    visible_classes(cloth, weapon, class(CLOTHES_SLOT), class(WEAPON_SLOT))
}

/// Replace the class keys of an existing sprite `extra`, keeping its
/// `cloth=`/`weapon=` projection.
pub(crate) fn with_classes(extra: &str, cloth_class: u8, weapon_class: u8) -> String {
    let base = extra
        .split('&')
        .filter(|field| !field.starts_with("cloth_class=") && !field.starts_with("weapon_class="))
        .collect::<Vec<_>>()
        .join("&");
    let mut extra = base;
    if cloth_class != 0 {
        extra.push_str(&format!("&cloth_class={cloth_class}"));
    }
    if weapon_class != 0 {
        extra.push_str(&format!("&weapon_class={weapon_class}"));
    }
    extra
}

/// Re-derive the local character's classes for an existing sprite `extra`
/// (the mount descriptor carries only the low bytes; a rider is never
/// transformed).
pub(crate) fn refresh_own(extra: &str, equip: &[ItemInstance]) -> String {
    let field = |name: &str| {
        extra
            .split('&')
            .find_map(|field| field.strip_prefix(name))
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(0)
    };
    let (cloth_class, weapon_class) = own_classes(equip, field("cloth="), field("weapon="));
    with_classes(extra, cloth_class, weapon_class)
}

#[cfg(test)]
mod tests;
