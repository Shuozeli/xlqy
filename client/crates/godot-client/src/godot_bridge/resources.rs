//! Pictures and the font.

use crate::package_assets::PackageRead;
use godot::{
    builtin::{GString, PackedByteArray},
    classes::{FontFile, Image, ImageTexture},
    obj::Gd,
    prelude::*,
};

use super::XlqyBridge;
use crate::package_assets;

#[godot_api(secondary)]
impl XlqyBridge {
    /// A picture read back from a transparent viewport has its colours already
    /// multiplied by alpha; drawing needs them plain.
    #[func]
    pub fn straight_alpha(mut image: Gd<Image>) -> Gd<Image> {
        image.convert(godot::classes::image::Format::RGBA8);
        let mut data = image.get_data();
        unmultiply(data.as_mut_slice());
        let (w, h) = (image.get_width(), image.get_height());
        image.set_data(w, h, false, godot::classes::image::Format::RGBA8, &data);
        image
    }

    #[func]
    pub fn get_texture(&mut self, uri: GString) -> Option<Gd<ImageTexture>> {
        let s = uri.to_string();
        if s.is_empty() {
            return None;
        }
        self.tex_cache
            .as_mut()?
            .get_or_request(&s)
            .map(|(tex, _, _)| tex)
    }

    /// The image was requested and cannot be read or decoded.
    #[func]
    pub fn texture_failed(&self, uri: GString) -> bool {
        self.tex_cache
            .as_ref()
            .is_some_and(|cache| cache.is_failed(&uri.to_string()))
    }

    /// Preview URI for character select/create hero stage (`archetype` key + `dir`).
    #[func]
    pub fn archetype_preview_uri(
        &self,
        archetype_key: GString,
        direction: i32,
        frame: i32,
    ) -> GString {
        let key = archetype_key.to_string();
        let base = format!("player/{key}");
        package_assets::frames::player::PlayerFrameKey::from_source_base(
            &base,
            Some("站立"),
            direction.rem_euclid(8) as u32,
            frame.max(0) as u32,
            0,
            0,
        )
        .map(|k| GString::from(&k.uri()))
        .unwrap_or_default()
    }

    /// Preview URI for Wardrobe player or mounted rider (`mount_id == 0` -> player stand, `1..=10` -> mount stand).
    #[func]
    pub fn wardrobe_player_preview_uri(
        &self,
        variant: GString,
        direction: i32,
        frame: i32,
        cloth: i32,
        weapon: i32,
        mount_id: i32,
    ) -> GString {
        self.wardrobe_player_preview_uri_ex(variant, direction, frame, cloth, weapon, 0, mount_id)
    }

    /// Extended preview URI including `weapon_class` glow (`0..=4`).
    #[func]
    #[allow(clippy::too_many_arguments)]
    pub fn wardrobe_player_preview_uri_ex(
        &self,
        variant: GString,
        direction: i32,
        frame: i32,
        cloth: i32,
        weapon: i32,
        weapon_class: i32,
        mount_id: i32,
    ) -> GString {
        compose_wardrobe_player_uri(
            &variant.to_string(),
            direction,
            frame,
            cloth,
            weapon,
            weapon_class,
            mount_id,
        )
        .map(|u| GString::from(&u))
        .unwrap_or_default()
    }

    /// Cloth aura strip asset URI (`assets/player/effects/clothes-00X.png`) for `cloth_class` (`1..=4`).
    #[func]
    pub fn wardrobe_aura_preview_uri(&self, cloth_class: i32, frame: i32) -> GString {
        compose_wardrobe_aura_uri(cloth_class, frame)
            .map(|u| GString::from(&u))
            .unwrap_or_default()
    }

    /// Crop rectangle `(x, y, width, height)` inside the cloth aura strip for `(cloth_class, frame)`.
    #[func]
    pub fn wardrobe_aura_frame_rect(&self, cloth_class: i32, frame: i32) -> godot::builtin::Rect2 {
        let Some(f) = package_assets::frames::player::cloth_effect_frame(
            u8::try_from(cloth_class).unwrap_or(0),
            frame.max(0) as u64,
        ) else {
            return godot::builtin::Rect2::from_components(0.0, 0.0, 0.0, 0.0);
        };
        godot::builtin::Rect2::from_components(
            f.x as f32,
            f.y as f32,
            f.width as f32,
            f.height as f32,
        )
    }

    /// Preview URI for any pet `chr_file` resolved against the login `entity_visuals` catalogue.
    #[func]
    pub fn pet_preview_uri(&self, chr_file: GString, direction: i32, frame: i32) -> GString {
        compose_pet_preview_uri(
            self.core.entity_visuals(),
            &chr_file.to_string(),
            direction,
            frame,
        )
        .map(|u| GString::from(&u))
        .unwrap_or_default()
    }

    #[func]
    pub fn load_cjk_font(&self) -> Option<Gd<FontFile>> {
        let store = self.store.as_ref()?;
        for candidate in ["fonts/cjk.ttf", "fonts/cjk-symbols.otf"] {
            if let Ok(bytes) = store.read(package_assets::AssetReference::Static(candidate)) {
                if !bytes.is_empty() {
                    let mut font = FontFile::new_gd();
                    font.set_data(&PackedByteArray::from(bytes.as_slice()));
                    return Some(font);
                }
            }
        }
        let fallback = include_bytes!(concat!(env!("OUT_DIR"), "/song12.ttf"));
        if !fallback.is_empty() {
            let mut font = FontFile::new_gd();
            font.set_data(&PackedByteArray::from(fallback.as_slice()));
            return Some(font);
        }
        None
    }
}

/// Pure Rust Wardrobe player / mount preview URI composer (also unit-tested).
pub(crate) fn compose_wardrobe_player_uri(
    variant: &str,
    direction: i32,
    frame: i32,
    cloth: i32,
    weapon: i32,
    weapon_class: i32,
    mount_id: i32,
) -> Option<String> {
    let dir = direction.rem_euclid(8) as u32;
    let f = frame.rem_euclid(10) as u32;
    let cloth_u = cloth.max(0) as u32;
    let weapon_u = weapon.max(0) as u32;
    let wclass_u = weapon_class.clamp(0, 4) as u32;
    if let Some(mid) = u8::try_from(mount_id).ok().filter(|m| (1..=10).contains(m)) {
        let (prof_slug, gender_slug) = variant.split_once('-').unwrap_or(("warrior", "male"));
        let prof_zh = match prof_slug {
            "taoist" => "道士",
            "mage" => "法师",
            _ => "武士",
        };
        let gender_zh = if gender_slug == "female" { "女" } else { "男" };
        let base = format!("mount/{prof_zh}-{mid}-{gender_zh}");
        return package_assets::frames::mount::MountFrameKey::from_source_base(
            &base,
            Some("骑站"),
            dir,
            f,
            cloth_u.max(1),
            weapon_u,
        )
        .ok()
        .map(|k| k.with_weapon_class(wclass_u).uri());
    }
    let base = format!("player/{variant}");
    package_assets::frames::player::PlayerFrameKey::from_source_base(
        &base,
        Some("站立"),
        dir,
        f,
        cloth_u,
        weapon_u,
    )
    .ok()
    .map(|k| k.with_weapon_class(wclass_u).uri())
}

/// Pure Rust cloth aura strip URI composer.
pub(crate) fn compose_wardrobe_aura_uri(cloth_class: i32, frame: i32) -> Option<String> {
    let class = u8::try_from(cloth_class).ok()?;
    let f = package_assets::frames::player::cloth_effect_frame(class, frame.max(0) as u64)?;
    Some(format!("assets/{}", f.sheet))
}

/// Pure Rust pet preview URI composer resolved via `entity_visuals`.
pub(crate) fn compose_pet_preview_uri(
    entity_visuals: &std::collections::HashMap<String, crate::ui::Sprite>,
    chr_file: &str,
    direction: i32,
    frame: i32,
) -> Option<String> {
    let effective = if chr_file.eq_ignore_ascii_case("/char/动物/105.chr") {
        "/char/动物/110.chr"
    } else {
        chr_file
    };
    let sprite = ["pet", "summon", "enemy", "npc"].into_iter().find_map(|kind| {
        entity_visuals.get(&xlqy_core::world::entity_visual_key(kind, effective))
    })?;
    let stand = sprite.actions.iter().find(|a| a.name == "站立");
    let frame_base = stand
        .filter(|a| !a.frame_base.is_empty())
        .map_or(sprite.frame_base.as_str(), |a| a.frame_base.as_str());
    let fw = stand.filter(|a| a.fw > 0.0).map_or(sprite.fw, |a| a.fw);
    let fh = stand.filter(|a| a.fh > 0.0).map_or(sprite.fh, |a| a.fh);
    let dirs = stand
        .filter(|a| a.dirs > 0)
        .map_or(sprite.dirs, |a| a.dirs)
        .max(1);
    let frames = stand.map_or(sprite.frames, |a| a.frames).max(1);
    if frame_base.is_empty() || fw <= 0.0 || fh <= 0.0 {
        return None;
    }
    let dir_idx = direction.rem_euclid(dirs as i32) as u32;
    let frame_idx = frame.rem_euclid(frames as i32) as u32;
    package_assets::frames::SpriteFrameKey::from_source_base(
        frame_base,
        dir_idx,
        frame_idx,
        fw as u32,
        fh as u32,
        frames as u32,
        dirs as u32,
    )
    .ok()
    .map(|k| k.uri())
}

/// RGBA8 with premultiplied colours to straight ones.
pub(crate) fn unmultiply(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod preview_uri_tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn mobile_wardrobe_preview_uri_helpers_compose_player_mount_aura_and_pet() {
        let p = compose_wardrobe_player_uri("warrior-male", 4, 2, 7, 5, 3, 0).unwrap();
        assert!(p.starts_with("xlqy://generated/player/warrior-male/0/4/2/7/5"));

        let m = compose_wardrobe_player_uri("taoist-female", 5, 1, 8, 4, 2, 3).unwrap();
        assert!(m.starts_with("xlqy://generated/mount/taoist/3/female/stand/5/1/8/4"));

        let a = compose_wardrobe_aura_uri(4, 3).unwrap();
        assert_eq!(a, "assets/player/effects/clothes-004.png");
        assert_eq!(compose_wardrobe_aura_uri(0, 0), None);

        let mut visuals = HashMap::new();
        visuals.insert(
            xlqy_core::world::entity_visual_key("pet", "/char/动物/110.chr"),
            crate::ui::Sprite {
                frame_base: "sprite/pets/pet110".into(),
                fw: 160.0,
                fh: 160.0,
                dirs: 8,
                frames: 8,
                ..Default::default()
            },
        );
        let pet = compose_pet_preview_uri(&visuals, "/char/动物/105.chr", 4, 3).unwrap();
        assert_eq!(pet, "xlqy://generated/sprite/pets/pet110/4/3/160/160/8/8.png");
    }
}
