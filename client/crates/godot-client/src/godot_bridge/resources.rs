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
