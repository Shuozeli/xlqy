//! Compiles `data/i18n/images/<locale>.json` (UI images with baked Chinese
//! text and their English variants, docs/design/i18n-english.md §11) into a
//! static Rust table for the client. The declaration is build input only:
//! no JSON ships in a client and nothing serves it.
//!
//! Validation fails closed (the build aborts): unknown `schema_version`,
//! format, locale, field, render mode or label kind; a source outside
//! `ui/`; a variant that is not `ui/i18n/<locale>/<source path>` or is
//! missing on disk; a box outside the image; English that is empty or not
//! printable ASCII; a duplicate source.

#![allow(dead_code)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::{Map, Value};

pub const SCHEMA_VERSION: u64 = 1;
pub const FORMAT: &str = "xlqy-ui-image-i18n";
const RENDERS: [&str; 2] = ["baked", "runtime"];
const KINDS: [&str; 6] = [
    "title",
    "label",
    "paragraph",
    "map_label",
    "map_region",
    "notice",
];
const ALIGNS: [&str; 3] = ["left", "center", "right"];
const FILLS: [&str; 2] = ["vertical", "telea"];
const STATUSES: [&str; 3] = ["machine", "reviewed", "locked"];
const TOP_FIELDS: [&str; 6] = [
    "schema_version",
    "format",
    "locale",
    "note",
    "images",
    "left",
];
const IMAGE_FIELDS: [&str; 9] = [
    "source",
    "source_sha256",
    "variant",
    "variant_sha256",
    "width",
    "height",
    "render",
    "group",
    "labels",
];
const LABEL_FIELDS: [&str; 15] = [
    "zh",
    "en",
    "kind",
    "box",
    "slot",
    "clean_rect",
    "fill",
    "align",
    "color",
    "max_chars",
    "origin",
    "status",
    "line_height",
    "text_origin",
    "note",
];

/// One validated label.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub zh: String,
    pub en: String,
    pub kind: String,
    pub slot: [i64; 4],
    pub clean: [i64; 4],
    pub text_origin: Option<[i64; 2]>,
    pub align: String,
    pub color: [u8; 3],
    pub line_height: i64,
}

/// One validated image entry. Paths are relative to `assets/`.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub source: String,
    pub variant: String,
    pub source_sha256: String,
    pub variant_sha256: String,
    pub width: i64,
    pub height: i64,
    pub render: String,
    pub labels: Vec<Label>,
}

fn fields(value: &Value, allowed: &[&str], required: &[&str], what: &str) -> Result<Map<String, Value>, String> {
    let object = value
        .as_object()
        .ok_or_else(|| format!("{what}: not an object"))?;
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{what}: unknown field `{key}`"));
        }
    }
    for key in required {
        if !object.contains_key(*key) {
            return Err(format!("{what}: missing field `{key}`"));
        }
    }
    Ok(object.clone())
}

fn string(object: &Map<String, Value>, key: &str, what: &str) -> Result<String, String> {
    object[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{what}: `{key}` is not a string"))
}

fn int(object: &Map<String, Value>, key: &str, what: &str) -> Result<i64, String> {
    object[key]
        .as_i64()
        .ok_or_else(|| format!("{what}: `{key}` is not an integer"))
}

fn rect(value: &Value, width: i64, height: i64, what: &str) -> Result<[i64; 4], String> {
    let values = value
        .as_array()
        .filter(|values| values.len() == 4)
        .ok_or_else(|| format!("{what}: not a [x, y, w, h] rectangle"))?;
    let mut out = [0; 4];
    for (slot, value) in out.iter_mut().zip(values) {
        *slot = value
            .as_i64()
            .ok_or_else(|| format!("{what}: rectangle values must be integers"))?;
    }
    let [x, y, w, h] = out;
    if x < 0 || y < 0 || w <= 0 || h <= 0 || x + w > width || y + h > height {
        return Err(format!("{what}: rectangle {out:?} outside the {width}x{height} image"));
    }
    Ok(out)
}

fn colour(text: &str, what: &str) -> Result<[u8; 3], String> {
    let hex = text
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| format!("{what}: colour `{text}` is not #rrggbb"))?;
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    Ok([byte(0), byte(2), byte(4)])
}

fn one_of(value: &str, allowed: &[&str], what: &str) -> Result<(), String> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(format!("{what}: unknown value `{value}`"))
    }
}

fn hex64(value: &str, what: &str) -> Result<(), String> {
    if value.len() == 64 && value.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        Ok(())
    } else {
        Err(format!("{what}: not a lowercase SHA-256"))
    }
}

/// Parse and validate a declaration. `assets` is the `assets/` directory:
/// every source and variant must exist there.
pub fn validate(text: &str, locale: &str, assets: &Path) -> Result<Vec<Image>, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| format!("invalid JSON: {error}"))?;
    let top = fields(&root, &TOP_FIELDS, &TOP_FIELDS[..5], "declaration")?;
    if top["schema_version"].as_u64() != Some(SCHEMA_VERSION) {
        return Err(format!("unsupported schema_version {}", top["schema_version"]));
    }
    if top["format"].as_str() != Some(FORMAT) {
        return Err(format!("unknown format {}", top["format"]));
    }
    if top["locale"].as_str() != Some(locale) {
        return Err(format!("locale {} does not match the file ({locale})", top["locale"]));
    }
    let prefix = format!("ui/i18n/{locale}/");
    let mut seen = BTreeSet::new();
    let mut images = Vec::new();
    for (index, value) in top["images"]
        .as_array()
        .ok_or("`images` is not an array")?
        .iter()
        .enumerate()
    {
        let what = format!("images[{index}]");
        let object = fields(value, &IMAGE_FIELDS, &IMAGE_FIELDS, &what)?;
        let source = string(&object, "source", &what)?;
        let variant = string(&object, "variant", &what)?;
        let what = format!("{what} ({source})");
        if !source.starts_with("ui/") || source.starts_with("ui/i18n/") || !source.ends_with(".png") || source.contains("..") {
            return Err(format!("{what}: source must be a ui/ PNG outside ui/i18n/"));
        }
        if variant != format!("{prefix}{}", &source["ui/".len()..]) {
            return Err(format!("{what}: variant must be {prefix}<source path>"));
        }
        if !seen.insert(source.clone()) {
            return Err(format!("{what}: duplicate source"));
        }
        for path in [&source, &variant] {
            if !assets.join(path).is_file() {
                return Err(format!("{what}: assets/{path} does not exist"));
            }
        }
        let source_sha256 = string(&object, "source_sha256", &what)?;
        let variant_sha256 = string(&object, "variant_sha256", &what)?;
        hex64(&source_sha256, &what)?;
        hex64(&variant_sha256, &what)?;
        let width = int(&object, "width", &what)?;
        let height = int(&object, "height", &what)?;
        if width <= 0 || height <= 0 {
            return Err(format!("{what}: bad size"));
        }
        let render = string(&object, "render", &what)?;
        one_of(&render, &RENDERS, &what)?;
        string(&object, "group", &what)?;
        let mut labels = Vec::new();
        for (n, value) in object["labels"]
            .as_array()
            .ok_or_else(|| format!("{what}: `labels` is not an array"))?
            .iter()
            .enumerate()
        {
            let what = format!("{what} label {n}");
            let label = fields(
                value,
                &LABEL_FIELDS,
                &LABEL_FIELDS[..12],
                &what,
            )?;
            let zh = string(&label, "zh", &what)?;
            let en = string(&label, "en", &what)?;
            if zh.trim().is_empty() {
                return Err(format!("{what}: empty source"));
            }
            if en.trim().is_empty() || !en.chars().all(|c| (' '..='~').contains(&c)) {
                return Err(format!("{what}: English must be non-empty printable ASCII"));
            }
            let kind = string(&label, "kind", &what)?;
            one_of(&kind, &KINDS, &what)?;
            let align = string(&label, "align", &what)?;
            one_of(&align, &ALIGNS, &what)?;
            one_of(&string(&label, "fill", &what)?, &FILLS, &what)?;
            one_of(&string(&label, "status", &what)?, &STATUSES, &what)?;
            rect(&label["box"], width, height, &format!("{what} box"))?;
            let clean = rect(&label["clean_rect"], width, height, &format!("{what} clean_rect"))?;
            let slot = rect(&label["slot"], width, height, &format!("{what} slot"))?;
            let max_chars = int(&label, "max_chars", &what)?;
            let line_height = if kind == "paragraph" {
                let line_height = label
                    .get("line_height")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| format!("{what}: a paragraph needs line_height"))?;
                if line_height <= 0 {
                    return Err(format!("{what}: bad line_height"));
                }
                line_height
            } else {
                // One line: English wider than the slot is a declaration error.
                if en.chars().count() as i64 > max_chars || en.chars().count() as i64 * 6 > slot[2] {
                    return Err(format!("{what}: `{en}` is wider than its slot"));
                }
                0
            };
            string(&label, "origin", &what)?;
            let text_origin = match label.get("text_origin") {
                None => None,
                Some(value) => {
                    let pair = value
                        .as_array()
                        .filter(|pair| pair.len() == 2)
                        .and_then(|pair| Some([pair[0].as_i64()?, pair[1].as_i64()?]))
                        .ok_or_else(|| format!("{what}: text_origin is not [x, y]"))?;
                    Some(pair)
                }
            };
            if (render == "baked") != text_origin.is_some() {
                return Err(format!("{what}: baked labels (only) need text_origin"));
            }
            labels.push(Label {
                zh,
                en,
                kind,
                slot,
                clean,
                text_origin,
                align,
                color: colour(&string(&label, "color", &what)?, &what)?,
                line_height,
            });
        }
        if labels.is_empty() {
            return Err(format!("{what}: no labels"));
        }
        images.push(Image {
            source,
            variant,
            source_sha256,
            variant_sha256,
            width,
            height,
            render,
            labels,
        });
    }
    images.sort_by(|a, b| a.source.cmp(&b.source));
    Ok(images)
}

/// The generated table `UI_IMAGE_VARIANTS` (sorted by source, for binary
/// search); the types live in `client/src/screen_ui/image_locale.rs`.
pub fn render_table(images: &[Image]) -> String {
    let mut out = String::from(
        "// @generated by build_support/ui_image_i18n.rs from data/i18n/images\n",
    );
    out.push_str("pub static UI_IMAGE_VARIANTS: &[UiImageVariant] = &[\n");
    for image in images {
        let _ = writeln!(
            out,
            "    UiImageVariant {{ source: {:?}, variant: {:?}, width: {}, height: {}, baked: {}, labels: &[",
            image.source,
            image.variant,
            image.width,
            image.height,
            image.render == "baked"
        );
        for label in &image.labels {
            let [x, y, w, h] = label.slot;
            let [cx, cy, cw, ch] = label.clean;
            let origin = label
                .text_origin
                .map_or("None".to_owned(), |[ox, oy]| format!("Some([{ox}, {oy}])"));
            let _ = writeln!(
                out,
                "        UiImageLabel {{ en: {:?}, slot: [{x}, {y}, {w}, {h}], clean: [{cx}, {cy}, {cw}, {ch}], align: UiLabelAlign::{}, color: [{}, {}, {}], line_height: {}, text_origin: {origin} }},",
                label.en,
                match label.align.as_str() {
                    "center" => "Center",
                    "right" => "Right",
                    _ => "Left",
                },
                label.color[0],
                label.color[1],
                label.color[2],
                label.line_height,
            );
        }
        out.push_str("    ] },\n");
    }
    out.push_str("];\n");
    out
}

/// Build-script entry point: validate `declaration` and write the table.
pub fn compile_for_build(declaration: &Path, locale: &str, assets: &Path, out: &Path) {
    println!("cargo:rerun-if-changed={}", declaration.display());
    let text = std::fs::read_to_string(declaration)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", declaration.display()));
    let images = validate(&text, locale, assets)
        .unwrap_or_else(|error| panic!("invalid {}: {error}", declaration.display()));
    for image in &images {
        println!("cargo:rerun-if-changed={}", assets.join(&image.variant).display());
    }
    std::fs::write(out, render_table(&images))
        .unwrap_or_else(|error| panic!("failed to write {}: {error}", out.display()));
}
