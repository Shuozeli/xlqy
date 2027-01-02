//! Pure live preview look & URI resolution for 「外观衣橱」 (Desktop/Web).

use xlqy_core::i18n::display_name;
use xlqy_core::v3_ui::{
    mount_folder_for_profession, wardrobe_pets, WardrobePreviewDraft, COSMETIC_HIDE,
};
use xlqy_core::world::{entity_visual_key, Sprite, WorldSnapshot};
use xlqy_core::Gender;

use crate::runtime_config::wardrobe_preview as frame_uris;

/// Source `m_Z` lift for mounted riders (`KmNpc.cpp:2100`).
pub(super) const MOUNTED_AURA_LIFT: f32 = 60.0;
pub(super) const STAND_FRAME_MS: u64 = 160;
pub(super) const STAND_FRAMES: u32 = 10;

/// Effective appearance rendered on the live preview stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreviewLook {
    pub cloth: u32,
    pub weapon: u32,
    pub cloth_class: u8,
    pub weapon_class: u8,
    pub aura_tint: u8,
    pub mount_id: u8,
}

/// Resolve the player's paper-doll variant (`warrior-male`, `taoist-female`, ...).
pub(crate) fn player_variant(world: &WorldSnapshot) -> String {
    if let Some(base) = world.char.sprite.as_ref().map(|s| s.frame_base.as_str()) {
        if let Some(v) = base
            .strip_prefix("player/")
            .or_else(|| base.strip_prefix("/player/"))
        {
            if !v.is_empty() {
                return v.to_owned();
            }
        }
    }
    let prof = mount_folder_for_profession(&world.char.prof);
    let gender = match world.char.gender {
        Gender::Female => "female",
        _ => "male",
    };
    format!("{prof}-{gender}")
}

/// Resolve `(profession_slug, gender_slug)` required by [`MountFrameKey::from_slug`].
pub(crate) fn mount_prof_gender(world: &WorldSnapshot) -> (&'static str, &'static str) {
    let prof = mount_folder_for_profession(&world.char.prof);
    let gender = match world.char.gender {
        Gender::Female => "female",
        _ => "male",
    };
    (prof, gender)
}

/// Parse the player's currently equipped base appearance (`cloth, weapon, cloth_class, weapon_class`).
pub(crate) fn base_player_appearance(world: &WorldSnapshot) -> (u32, u32, u8, u8) {
    world
        .char
        .sprite
        .as_ref()
        .and_then(|s| frame_uris::parse_appearance(&s.extra))
        .unwrap_or((1, 0, 0, 0))
}

/// Parse the currently equipped mount id from `world.char.mount_sprite`, defaulting to `1`.
pub(crate) fn current_mount_id(world: &WorldSnapshot) -> u8 {
    world
        .char
        .mount_sprite
        .as_ref()
        .and_then(|s| {
            let base = s.frame_base.trim_start_matches('/').strip_prefix("mount/")?;
            let id_str = base.split('-').nth(1)?;
            id_str.parse::<u8>().ok().filter(|id| (1..=10).contains(id))
        })
        .unwrap_or(1)
}

/// Compute the effective visual look combining equipped gear and unsaved try-on overrides.
pub(crate) fn effective_preview_look(
    world: &WorldSnapshot,
    draft: &WardrobePreviewDraft,
    tab: u8,
) -> PreviewLook {
    let (base_cloth, base_weapon, base_cloth_class, base_weapon_class) =
        base_player_appearance(world);
    let cloth = if draft.cloth_override > 0 {
        u32::from(draft.cloth_override)
    } else {
        base_cloth
    };
    let weapon = if draft.weapon_override == COSMETIC_HIDE {
        0
    } else if draft.weapon_override > 0 {
        u32::from(draft.weapon_override)
    } else {
        base_weapon
    };
    let mut cloth_class = if draft.cloth_class_override == COSMETIC_HIDE {
        0
    } else if draft.cloth_class_override > 0 {
        draft.cloth_class_override
    } else {
        base_cloth_class
    };
    if (tab == 1 || tab == 4)
        && cloth_class == 0
        && draft.cloth_class_override != COSMETIC_HIDE
        && draft.aura_tint > 0
    {
        cloth_class = 4;
    }
    let weapon_class = if weapon == 0 || draft.weapon_class_override == COSMETIC_HIDE {
        0
    } else if draft.weapon_class_override > 0 {
        draft.weapon_class_override
    } else {
        base_weapon_class
    };
    let mount_id = if draft.mount_override > 0 {
        draft.mount_override
    } else {
        current_mount_id(world)
    };
    PreviewLook {
        cloth,
        weapon,
        cloth_class,
        weapon_class,
        aura_tint: draft.aura_tint,
        mount_id,
    }
}

/// Compose the virtual package URI for Tabs 0/1/4 (`PlayerFrameKey`).
pub(crate) fn compose_player_preview_uri(
    variant: &str,
    direction: u8,
    frame: u32,
    cloth: u32,
    weapon: u32,
    weapon_class: u8,
) -> Option<String> {
    frame_uris::player_frame_uri(variant, direction, frame, cloth, weapon, weapon_class)
}

/// Compose the virtual package URI for Tab 2 (`MountFrameKey`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn compose_mount_preview_uri(
    prof_slug: &str,
    gender_slug: &str,
    mount_id: u8,
    direction: u8,
    frame: u32,
    cloth: u32,
    weapon: u32,
    weapon_class: u8,
) -> Option<String> {
    frame_uris::mount_frame_uri(
        prof_slug,
        gender_slug,
        mount_id,
        direction,
        frame,
        cloth,
        weapon,
        weapon_class,
    )
}

/// Resolve a pet's `Sprite` descriptor from `world.entity_visuals`.
pub(crate) fn resolve_pet_sprite<'a>(world: &'a WorldSnapshot, chr_file: &str) -> Option<&'a Sprite> {
    let effective = if chr_file.ends_with("/105.chr") || chr_file.ends_with("\\105.chr") {
        std::borrow::Cow::Owned(chr_file.replace("105.chr", "110.chr"))
    } else {
        std::borrow::Cow::Borrowed(chr_file)
    };
    for kind in ["pet", "summon", "enemy", "npc"] {
        if let Some(sp) = world.entity_visuals.get(&entity_visual_key(kind, &effective)) {
            return Some(sp);
        }
    }
    None
}

/// Compose the virtual package URI for Tab 3 (`SpriteFrameKey`) from `chr_file`.
pub(crate) fn compose_pet_preview_uri(
    world: &WorldSnapshot,
    chr_file: &str,
    direction: u8,
    now_ms: u64,
    playing: bool,
) -> Option<String> {
    let sprite = resolve_pet_sprite(world, chr_file)?;
    let frame_base = sprite.frame_base.as_str();
    let fw = sprite.fw;
    let fh = sprite.fh;
    let dirs = sprite.dirs.max(1);
    let frames = sprite.frames.max(1);
    let frame_ms = sprite.frame_ms.max(40) as u64;
    if frame_base.is_empty() || fw <= 0.0 || fh <= 0.0 {
        return None;
    }
    let frame_idx = if playing {
        ((now_ms / frame_ms) % (frames as u64)) as u32
    } else {
        0
    };
    let dir_idx = u32::from(direction) % (dirs as u32);
    frame_uris::sprite_frame_uri(
        frame_base,
        dir_idx,
        frame_idx,
        fw as u32,
        fh as u32,
        frames as u32,
        dirs as u32,
    )
}

/// Choose which pet `(chr_file, display_label)` to render on Tab 3.
pub(crate) fn preview_pet_target(
    world: &WorldSnapshot,
    draft: &WardrobePreviewDraft,
    hovered_pet: Option<&str>,
) -> Option<(&'static str, String)> {
    let pets = wardrobe_pets();
    if let Some(name) = hovered_pet.filter(|n| !n.is_empty()) {
        if let Some(def) = pets.iter().find(|p| p.name == name) {
            return Some((def.chr_file, display_name(def.name).to_owned()));
        }
    }
    if !draft.pet_skin_override.is_empty() {
        if let Some(def) = pets.iter().find(|p| p.name == draft.pet_skin_override) {
            return Some((def.chr_file, display_name(def.name).to_owned()));
        }
    }
    if let Some(equipped) = world.equip.iter().find(|it| it.i == 9) {
        if let Some(def) = pets.iter().find(|p| p.name == equipped.name) {
            return Some((def.chr_file, display_name(def.name).to_owned()));
        }
    }
    pets.first()
        .map(|def| (def.chr_file, display_name(def.name).to_owned()))
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
