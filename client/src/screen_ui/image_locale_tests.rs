use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use bevy_egui::egui;
use egui::load::{BytesLoadResult, BytesLoader, BytesPoll, LoadError, SizeHint, TexturePoll};
use xlqy_core::i18n::{with_ui_locale, Locale};

use super::*;

const INVENTORY: &str = "ui/items/panel-inventory_f000.png";
const INVENTORY_URI: &str = "xlqy://static/assets/ui/items/panel-inventory_f000.png";
const INVENTORY_VARIANT_URI: &str = "xlqy://static/assets/ui/i18n/en/items/panel-inventory_f000.png";

fn assets_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets")
}

fn rgba(relative: &str) -> image::RgbaImage {
    image::open(assets_dir().join(relative))
        .unwrap_or_else(|error| panic!("decode assets/{relative}: {error}"))
        .to_rgba8()
}

/// Bytes loader that records every URI it is asked for and never finishes;
/// `no_enlarged`: it has no enlarged picture.
#[derive(Default)]
struct RecordingBytes {
    uris: Mutex<Vec<String>>,
    no_enlarged: bool,
}

impl BytesLoader for RecordingBytes {
    fn id(&self) -> &str {
        "image_locale_tests::RecordingBytes"
    }

    fn load(&self, _context: &egui::Context, uri: &str) -> BytesLoadResult {
        if !uri.starts_with("xlqy://") {
            return Err(LoadError::NotSupported);
        }
        self.uris.lock().unwrap().push(uri.to_owned());
        if self.no_enlarged && uri.contains("/assets/hd/") {
            return Err(LoadError::Loading("no such file".into()));
        }
        Ok(BytesPoll::Pending { size: None })
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

fn context_with_recorder() -> (egui::Context, Arc<RecordingBytes>) {
    context_with(RecordingBytes::default())
}

fn context_with(recorder: RecordingBytes) -> (egui::Context, Arc<RecordingBytes>) {
    let context = egui::Context::default();
    egui_extras::install_image_loaders(&context);
    let recorder = Arc::new(recorder);
    context.add_bytes_loader(recorder.clone());
    install(&context);
    (context, recorder)
}

#[test]
fn english_uri_points_at_the_variant() {
    // Arrange
    let uri = INVENTORY_URI;

    // Act
    let localized = localized_uri(uri, Locale::En);

    // Assert
    assert_eq!(localized.as_deref(), Some(INVENTORY_VARIANT_URI));
}

#[test]
fn chinese_uri_keeps_the_source() {
    // Arrange
    let uri = INVENTORY_URI;

    // Act
    let localized = localized_uri(uri, Locale::ZhCn);

    // Assert
    assert_eq!(localized, None);
}

#[test]
fn image_without_baked_text_keeps_the_source_in_english() {
    // Arrange
    let uri = "xlqy://static/assets/ui/items/button-close_f000.png";

    // Act
    let localized = localized_uri(uri, Locale::En);

    // Assert
    assert_eq!(localized, None);
}

#[test]
fn http_asset_base_keeps_its_origin() {
    // Arrange
    let uri = "http://host.example:8088/assets/ui/trade/panel_f000.png";

    // Act
    let localized = localized_uri(uri, Locale::En);

    // Assert
    assert_eq!(
        localized.as_deref(),
        Some("http://host.example:8088/assets/ui/i18n/en/trade/panel_f000.png")
    );
}

#[test]
fn variant_uri_is_not_localized_twice() {
    // Arrange
    let uri = INVENTORY_VARIANT_URI;

    // Act
    let localized = localized_uri(uri, Locale::En);

    // Assert
    assert_eq!(localized, None);
}

#[test]
fn installed_loader_requests_the_variant_for_an_english_ui() {
    // Arrange
    let (context, recorder) = context_with_recorder();

    // Act
    let poll = with_ui_locale(Locale::En, || {
        context.try_load_texture(INVENTORY_URI, egui::TextureOptions::NEAREST, SizeHint::default())
    });

    // Assert
    assert!(matches!(poll, Ok(TexturePoll::Pending { .. })));
    assert_eq!(*recorder.uris.lock().unwrap(), vec![INVENTORY_VARIANT_URI.to_owned()]);
}

#[test]
fn installed_loader_leaves_a_chinese_ui_on_the_source() {
    // Arrange
    let (context, recorder) = context_with_recorder();

    // Act
    let poll = with_ui_locale(Locale::ZhCn, || {
        context.try_load_texture(INVENTORY_URI, egui::TextureOptions::NEAREST, SizeHint::default())
    });

    // Assert
    assert!(matches!(poll, Ok(TexturePoll::Pending { .. })));
    assert_eq!(*recorder.uris.lock().unwrap(), vec![INVENTORY_URI.to_owned()]);
}

#[test]
fn loader_declines_chinese_so_egui_paints_the_source_unchanged() {
    // Arrange
    let (context, _recorder) = context_with_recorder();
    let loader = LocalizedUiTextureLoader::default();

    // Act
    let result = loader.load_in(
        &context,
        INVENTORY_URI,
        egui::TextureOptions::NEAREST,
        SizeHint::default(),
        Locale::ZhCn,
        ArtSet::Original,
    );

    // Assert
    assert!(matches!(result, Err(LoadError::NotSupported)));
}

#[test]
fn both_languages_load_the_enlarged_picture_when_it_is_shown() {
    // Arrange
    let expected = |uri: &str| art_set::enlarged(uri, ArtSet::Enlarged).expect("an enlarged copy");

    // Act
    let found = [Locale::ZhCn, Locale::En].map(|locale| {
        let (context, recorder) = context_with_recorder();
        let loader = LocalizedUiTextureLoader::default();
        let options = egui::TextureOptions::NEAREST;
        let _ = loader.load_in(&context, INVENTORY_URI, options, SizeHint::default(), locale, ArtSet::Enlarged);
        let uris = recorder.uris.lock().unwrap().clone();
        uris
    });

    // Assert
    if art_set::offered() {
        assert_eq!(found, [vec![expected(INVENTORY_URI)], vec![expected(INVENTORY_VARIANT_URI)]]);
    } else {
        assert_eq!(found, [vec![], vec![INVENTORY_VARIANT_URI.to_owned()]]);
    }
}

/// The icon of every skill, as the quick bar and the skill window ask for it.
fn skill_icons() -> Vec<String> {
    crate::package_assets::PACKAGE_ASSET_ENTRIES
        .iter()
        .filter(|(_, path)| path.starts_with("skills/") && path.ends_with("_icon.png"))
        .map(|(id, _)| format!("xlqy://asset/{id}"))
        .collect()
}

#[test]
fn a_skill_icon_without_its_enlarged_file_is_the_original_one() {
    // Arrange
    let icons = skill_icons();
    let (context, recorder) = context_with(RecordingBytes { no_enlarged: true, ..Default::default() });
    let loader = LocalizedUiTextureLoader::default();
    let load = |uri: &str| {
        let options = egui::TextureOptions::NEAREST;
        loader.load_in(&context, uri, options, SizeHint::default(), Locale::ZhCn, ArtSet::Enlarged)
    };

    // Act: two frames.
    let answers: Vec<_> = icons.iter().chain(&icons).map(|uri| load(uri)).collect();

    // Assert: egui's own loader takes every one, and each missing file was
    // asked for once (some skills share an icon).
    assert!(icons.len() > 100, "only {} skill icons", icons.len());
    assert!(answers.iter().all(|answer| matches!(answer, Err(LoadError::NotSupported))));
    let mut asked = recorder.uris.lock().unwrap().clone();
    asked.sort();
    let files: BTreeSet<_> =
        icons.iter().filter_map(|uri| art_set::enlarged(uri, ArtSet::Enlarged)).collect();
    assert_eq!(asked, Vec::from_iter(files));
}

#[test]
fn an_english_picture_without_its_enlarged_file_is_the_english_one() {
    // Arrange
    let (context, recorder) = context_with(RecordingBytes { no_enlarged: true, ..Default::default() });
    let loader = LocalizedUiTextureLoader::default();
    let options = egui::TextureOptions::NEAREST;

    // Act
    let poll =
        loader.load_in(&context, INVENTORY_URI, options, SizeHint::default(), Locale::En, ArtSet::Enlarged);

    // Assert
    assert!(matches!(poll, Ok(TexturePoll::Pending { .. })));
    assert_eq!(recorder.uris.lock().unwrap().last().map(String::as_str), Some(INVENTORY_VARIANT_URI));
}

#[test]
fn every_declared_variant_matches_its_source_size() {
    // Arrange
    let images = variants();

    // Act
    let mismatched: Vec<_> = images
        .iter()
        .filter(|image| {
            let source = rgba(image.source);
            let variant = rgba(image.variant);
            source.dimensions() != (image.width, image.height)
                || variant.dimensions() != source.dimensions()
        })
        .map(|image| image.source)
        .collect();

    // Assert
    assert!(images.len() >= 30, "only {} images declared", images.len());
    assert!(mismatched.is_empty(), "size mismatch: {mismatched:?}");
}

/// Expected song12 glyph pixels of `text` drawn at `origin` (6 px cells).
fn glyph_pixels(text: &str, origin: [i32; 2]) -> Vec<(u32, u32)> {
    let atlas = rgba("ui/dialogue/font/song12.png");
    let mut pixels = Vec::new();
    for (index, character) in text.chars().enumerate() {
        let (font_index, _) = crate::source_font::glyph(character).expect("song12 glyph");
        let (column, row) = (u32::from(font_index % 94), u32::from(font_index / 94));
        for gy in 0..12 {
            for gx in 0..12 {
                if atlas.get_pixel(column * 12 + gx, row * 12 + gy)[3] > 127 {
                    let x = origin[0] + index as i32 * 6 + gx as i32;
                    let y = origin[1] + gy as i32;
                    pixels.push((x as u32, y as u32));
                }
            }
        }
    }
    pixels
}

fn contains(rect: [i32; 4], x: u32, y: u32, pad: i32) -> bool {
    let (x, y) = (x as i32, y as i32);
    x >= rect[0] - pad && x < rect[0] + rect[2] + pad && y >= rect[1] - pad && y < rect[1] + rect[3] + pad
}

#[test]
fn english_window_title_shows_the_translation_on_the_clean_band() {
    // Arrange
    let image = lookup(INVENTORY).expect("inventory panel declared");
    let title = &image.labels[0];
    let source = rgba(image.source);

    // Act
    let variant = rgba(variant_for(INVENTORY, Locale::En).expect("English variant").variant);

    // Assert: the English glyphs are drawn in the title colour.
    let origin = title.text_origin.expect("baked title");
    let glyphs = glyph_pixels(title.en, origin);
    assert!(!glyphs.is_empty());
    for &(x, y) in &glyphs {
        let pixel = variant.get_pixel(x, y);
        assert_eq!([pixel[0], pixel[1], pixel[2]], title.color, "glyph pixel ({x}, {y})");
    }
    // The Chinese title is gone: the clean rectangle (minus the English and
    // its outline) no longer matches the source.
    let clean = title.clean;
    let mut differing = 0;
    let mut total = 0;
    for y in clean[1]..clean[1] + clean[3] {
        for x in clean[0]..clean[0] + clean[2] {
            let (x, y) = (x as u32, y as u32);
            if glyphs.iter().any(|&(gx, gy)| gx.abs_diff(x) <= 1 && gy.abs_diff(y) <= 1) {
                continue;
            }
            total += 1;
            differing += usize::from(source.get_pixel(x, y) != variant.get_pixel(x, y));
        }
    }
    assert!(differing * 4 >= total, "only {differing} of {total} band pixels were cleaned");
}

#[test]
fn variants_change_no_pixel_outside_their_labels() {
    // Arrange
    let images = variants();

    // Act
    let mut changed = Vec::new();
    for image in images {
        let source = rgba(image.source);
        let variant = rgba(image.variant);
        for (x, y, pixel) in source.enumerate_pixels() {
            let allowed = image
                .labels
                .iter()
                .any(|label| contains(label.clean, x, y, 1) || contains(label.slot, x, y, 2));
            if !allowed && variant.get_pixel(x, y) != pixel {
                changed.push((image.source, x, y));
                break;
            }
        }
    }

    // Assert
    assert!(changed.is_empty(), "pixels changed outside labels: {changed:?}");
}

#[test]
fn help_sheets_lay_out_their_english_inside_the_slots() {
    // Arrange
    let sheets = ["ui/items/help-interface_f000.png", "ui/items/help-keyboard_f000.png", "ui/items/help-wuxing_f000.png"];

    // Act
    let laid_out: Vec<_> = sheets
        .iter()
        .map(|source| (lookup(source).expect("help sheet declared"), runtime_lines(lookup(source).unwrap())))
        .collect();

    // Assert
    for (image, lines) in laid_out {
        assert!(!image.baked);
        assert!(lines.len() >= image.labels.len(), "{}", image.source);
        for line in lines {
            let width = crate::screen_ui::source_text::width(&line.text);
            assert!(line.x >= 0.0 && line.x + width <= image.width as f32, "{line:?}");
            assert!(line.y >= 0.0 && line.y + 12.0 <= image.height as f32, "{line:?}");
            assert!(line.text.is_ascii(), "{line:?}");
        }
    }
}

#[test]
fn baked_images_have_no_runtime_lines() {
    // Arrange
    let image = lookup(INVENTORY).unwrap();

    // Act
    let lines = runtime_lines(image);

    // Assert
    assert!(lines.is_empty());
}

#[test]
fn wrap_breaks_at_spaces_within_the_cell_budget() {
    // Arrange
    let text = "Wood feeds Fire, Fire makes Earth";

    // Act
    let lines = wrap(text, 12);

    // Assert
    assert_eq!(lines, ["Wood feeds", "Fire, Fire", "makes Earth"]);
}

#[test]
fn wrap_splits_a_word_longer_than_the_line() {
    // Arrange
    let text = "abcdefghij kl";

    // Act
    let lines = wrap(text, 4);

    // Assert
    assert_eq!(lines, ["abcd", "efgh", "ij", "kl"]);
}
