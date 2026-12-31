//! English variants of UI images with baked Chinese text (i18n Phase 3,
//! `docs/design/i18n-english.md` §11).
//!
//! `tools/i18n/images/build_ui_image_i18n.py` writes, for every source image
//! with baked Chinese, a variant under `assets/ui/i18n/en/` with the text
//! filled from the surrounding pixels and (for `baked` images) the English
//! drawn in with the song12 glyphs. The declaration under
//! `data/i18n/images/` is compiled into a static table at build time
//! (`build_support/ui_image_i18n.rs`).
//!
//! [`LocalizedUiTextureLoader`] sits in front of egui's default texture
//! loader: in an English UI it answers a listed source URI with the texture
//! of its variant; otherwise it declines and egui loads the source exactly
//! as before, so Chinese rendering is untouched. The variant is requested
//! through the same URI scheme (package stream on the web, package or HTTP
//! on native), i.e. on demand and only by English sessions.
//!
//! `runtime` images (the help sheets) only get the clean variant; their
//! English is painted by [`paint_runtime_labels`] with the client's song12
//! painter.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use bevy_egui::egui;
use egui::load::{
    DefaultTextureLoader, LoadError, SizeHint, TextureLoadResult, TextureLoader,
};
use xlqy_core::i18n::Locale;

use crate::runtime_config::art_set;
use crate::screen_ui::root::SourcePlane;
use xlqy_core::system_settings::ArtSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiLabelAlign {
    Left,
    Center,
    Right,
}

/// One translated label of an image, in source-image pixels.
#[derive(Debug)]
pub struct UiImageLabel {
    pub en: &'static str,
    /// The area the English may use: `[x, y, w, h]`.
    pub slot: [i32; 4],
    /// The rectangle filled from the surroundings in the variant (read by
    /// the render tests).
    #[cfg_attr(not(test), allow(dead_code))]
    pub clean: [i32; 4],
    pub align: UiLabelAlign,
    pub color: [u8; 3],
    /// Paragraph line advance; 0 for single-line labels.
    pub line_height: i32,
    /// Top-left of the baked English (`baked` images only).
    #[cfg_attr(not(test), allow(dead_code))]
    pub text_origin: Option<[i32; 2]>,
}

/// A source image and its English variant, both relative to `assets/`.
#[derive(Debug)]
pub struct UiImageVariant {
    pub source: &'static str,
    pub variant: &'static str,
    pub width: u32,
    pub height: u32,
    /// `true`: the English is drawn into the variant. `false`: the client
    /// paints [`UiImageVariant::labels`] at run time.
    pub baked: bool,
    pub labels: &'static [UiImageLabel],
}

include!(concat!(env!("OUT_DIR"), "/ui_image_i18n_en.rs"));

/// Every declared image, sorted by source path.
#[cfg(test)]
pub fn variants() -> &'static [UiImageVariant] {
    UI_IMAGE_VARIANTS
}

/// The declared image for an `assets/`-relative source path.
pub fn lookup(source: &str) -> Option<&'static UiImageVariant> {
    UI_IMAGE_VARIANTS
        .binary_search_by(|variant| variant.source.cmp(source))
        .ok()
        .map(|index| &UI_IMAGE_VARIANTS[index])
}

/// The variant to show for `source` in `locale`; `None` keeps the source.
pub fn variant_for(source: &str, locale: Locale) -> Option<&'static UiImageVariant> {
    match locale {
        Locale::En => lookup(source),
        Locale::ZhCn => None,
    }
}

/// Split an image URI into its prefix up to `assets/` and the
/// `assets/`-relative path (`xlqy://static/assets/ui/x.png` ->
/// (`xlqy://static/assets/`, `ui/x.png`)).
fn split_asset_uri(uri: &str) -> Option<(&str, &str)> {
    let index = uri.find("assets/ui/")? + "assets/".len();
    Some(uri.split_at(index))
}

/// The variant URI for an image URI in `locale`, `None` when the image has
/// no variant (or the locale is Chinese).
pub fn localized_uri(uri: &str, locale: Locale) -> Option<String> {
    let (prefix, relative) = split_asset_uri(uri)?;
    let variant = variant_for(relative, locale)?;
    Some(format!("{prefix}{}", variant.variant))
}

/// The pictures to load for `uri`: the enlarged copy when those are shown,
/// and the English variant it is a copy of. Without both it is the source.
fn replacements(uri: &str, locale: Locale, art: ArtSet) -> (Option<String>, Option<String>) {
    let localized = localized_uri(uri, locale);
    (art_set::enlarged(localized.as_deref().unwrap_or(uri), art), localized)
}

/// egui texture loader that substitutes English variants (see module docs)
/// and enlarged pictures (`runtime_config::art_set`). An enlarged picture that
/// cannot be loaded is replaced by the original, so nothing is ever empty for
/// want of the larger file.
#[derive(Default)]
pub struct LocalizedUiTextureLoader {
    inner: DefaultTextureLoader,
    /// Enlarged pictures that could not be loaded. Not asked for again until
    /// the pictures are forgotten: the original would vanish meanwhile.
    failed: Mutex<HashSet<String>>,
}

impl LocalizedUiTextureLoader {
    pub const ID: &'static str = egui::generate_loader_id!(LocalizedUiTextureLoader);

    /// The loader decision for an explicit locale (the installed loader uses
    /// the process UI locale and the pictures now shown).
    pub fn load_in(
        &self,
        context: &egui::Context,
        uri: &str,
        options: egui::TextureOptions,
        size_hint: SizeHint,
        locale: Locale,
        art: ArtSet,
    ) -> TextureLoadResult {
        // The inner loader caches under the variant URI, so switching the
        // language or the pictures never shows a stale texture.
        let (enlarged, localized) = replacements(uri, locale, art);
        if let Some(enlarged) = enlarged.filter(|copy| !self.failed().contains(copy)) {
            match self.inner.load(context, &enlarged, options, size_hint) {
                Ok(poll) => return Ok(poll),
                Err(error) => {
                    bevy::log::warn!("{enlarged} is replaced by the original: {error}");
                    self.failed().insert(enlarged);
                }
            }
        }
        match localized {
            Some(variant) => self.inner.load(context, &variant, options, size_hint),
            None => Err(LoadError::NotSupported),
        }
    }

    fn failed(&self) -> MutexGuard<'_, HashSet<String>> {
        self.failed.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl TextureLoader for LocalizedUiTextureLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(
        &self,
        context: &egui::Context,
        uri: &str,
        options: egui::TextureOptions,
        size_hint: SizeHint,
    ) -> TextureLoadResult {
        self.load_in(context, uri, options, size_hint, xlqy_core::i18n::ui_locale(), art_set::shown())
    }

    fn forget(&self, uri: &str) {
        for (locale, art) in [
            (Locale::En, ArtSet::Original),
            (Locale::En, ArtSet::Enlarged),
            (Locale::ZhCn, ArtSet::Enlarged),
        ] {
            let (enlarged, localized) = replacements(uri, locale, art);
            for variant in enlarged.into_iter().chain(localized) {
                self.inner.forget(&variant);
                self.failed().remove(&variant);
            }
        }
    }

    fn forget_all(&self) {
        self.inner.forget_all();
        self.failed().clear();
    }

    fn end_pass(&self, pass_index: u64) {
        self.inner.end_pass(pass_index);
    }

    fn byte_size(&self) -> usize {
        self.inner.byte_size()
    }
}

/// Install once per egui context. Texture loaders are tried newest first,
/// so this runs before egui's default loader.
pub fn install(context: &egui::Context) {
    if !context.is_loader_installed(LocalizedUiTextureLoader::ID) {
        context.add_texture_loader(Arc::new(LocalizedUiTextureLoader::default()));
    }
}

/// Word-wrap `text` into lines of at most `cells` 6 px song12 cells.
pub fn wrap(text: &str, cells: usize) -> Vec<String> {
    let cells = cells.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let mut word = word.to_owned();
        while word.chars().count() > cells {
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            let head: String = word.chars().take(cells).collect();
            word = word.chars().skip(cells).collect();
            lines.push(head);
        }
        if line.is_empty() {
            line = word;
        } else if line.chars().count() + 1 + word.chars().count() <= cells {
            line.push(' ');
            line.push_str(&word);
        } else {
            lines.push(std::mem::replace(&mut line, word));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// One line of runtime English: its text and top-left in source-image
/// pixels (12 px song12 cell).
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub color: egui::Color32,
}

/// Lay out the runtime labels of an image (`baked == false`).
pub fn runtime_lines(image: &UiImageVariant) -> Vec<PlacedLine> {
    if image.baked {
        return Vec::new();
    }
    let mut out = Vec::new();
    for label in image.labels {
        let [x, y, w, h] = label.slot.map(|value| value as f32);
        let color = egui::Color32::from_rgb(label.color[0], label.color[1], label.color[2]);
        let lines = if label.line_height > 0 {
            wrap(label.en, (w / 6.0) as usize)
        } else {
            vec![label.en.to_owned()]
        };
        for (index, text) in lines.into_iter().enumerate() {
            let width = crate::screen_ui::source_text::width(&text);
            let left = match label.align {
                UiLabelAlign::Left => x,
                UiLabelAlign::Center => x + ((w - width) / 2.0).floor(),
                UiLabelAlign::Right => x + w - width,
            };
            let top = if label.line_height > 0 {
                y + (index as f32) * label.line_height as f32
            } else {
                y + ((h - 12.0) / 2.0).floor()
            };
            out.push(PlacedLine {
                text,
                x: left,
                y: top,
                color,
            });
        }
    }
    out
}

/// Paint the English of a `runtime` image drawn at `rect` (in an English
/// UI). Returns the lines painted (empty in Chinese or for other images).
pub fn paint_runtime_labels(
    ui: &egui::Ui,
    plane: SourcePlane,
    source: &str,
    rect: egui::Rect,
) -> Vec<PlacedLine> {
    let Some(image) = variant_for(source, xlqy_core::i18n::ui_locale()) else {
        return Vec::new();
    };
    let scale_x = rect.width() / image.width as f32;
    let scale_y = rect.height() / image.height as f32;
    let lines = runtime_lines(image);
    for line in &lines {
        let origin = rect.min + egui::vec2(line.x * scale_x, line.y * scale_y);
        crate::screen_ui::source_text::paint(ui, plane, origin, &[(&line.text, line.color)]);
    }
    lines
}

#[cfg(test)]
#[path = "image_locale_tests.rs"]
mod tests;
