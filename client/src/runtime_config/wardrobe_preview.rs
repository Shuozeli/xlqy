//! Wardrobe sprite & aura frame URI composers routed through `runtime_config`
//! so `screen_ui` stays decoupled from `platform::package_assets`.

use crate::package_assets::frames::{
    mount::MountFrameKey,
    parse_equipment_appearance,
    player::{self, ClothEffectFrame, PlayerFrameKey},
    SpriteFrameKey,
};

pub(crate) fn parse_appearance(extra: &str) -> Option<(u32, u32, u8, u8)> {
    let app = parse_equipment_appearance(extra)?;
    Some((
        (app.cloth & 0xff).max(1),
        app.weapon & 0xff,
        app.cloth_class,
        app.weapon_class,
    ))
}

pub(crate) fn cloth_aura_frame(class: u8, body_ticks: u64) -> Option<ClothEffectFrame> {
    player::cloth_effect_frame(class, body_ticks)
}

pub(crate) fn player_frame_uri(
    variant: &str,
    direction: u8,
    frame: u32,
    cloth: u32,
    weapon: u32,
    weapon_class: u8,
) -> Option<String> {
    let base = format!("player/{variant}");
    PlayerFrameKey::from_source_base(
        &base,
        None,
        u32::from(direction % 8),
        frame % 10,
        cloth,
        weapon,
    )
    .ok()
    .map(|key| key.with_weapon_class(u32::from(weapon_class)).uri())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn mount_frame_uri(
    prof_slug: &str,
    gender_slug: &str,
    mount_id: u8,
    direction: u8,
    frame: u32,
    cloth: u32,
    weapon: u32,
    weapon_class: u8,
) -> Option<String> {
    MountFrameKey::from_slug(
        prof_slug,
        mount_id,
        gender_slug,
        false,
        u32::from(direction % 8),
        frame % 10,
        cloth.max(1),
        weapon,
    )
    .ok()
    .map(|key| key.with_weapon_class(u32::from(weapon_class)).uri())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sprite_frame_uri(
    frame_base: &str,
    direction: u32,
    frame: u32,
    fw: u32,
    fh: u32,
    frames: u32,
    dirs: u32,
) -> Option<String> {
    SpriteFrameKey::from_source_base(frame_base, direction, frame, fw, fh, frames, dirs)
        .ok()
        .map(|key| key.uri())
}
