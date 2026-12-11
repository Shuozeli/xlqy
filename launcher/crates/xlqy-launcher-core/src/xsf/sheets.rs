//! Which sheets are converted: every grid sheet the content declares.
//!
//! - `data/sprites/actor_sprites.json`: any object with an actor `category`,
//!   an `id`, `frames` (columns) and `dirs` (rows), entries and their
//!   `actions` alike. The cell is the sheet size divided by that grid, the
//!   rule of the client's `frames/crop.rs::frame_rect`.
//! - `data/items/mounts.json` (mount `visuals` and `rider_visuals`) and
//!   `assets/player/manifest.json` (player effects such as the clothes
//!   auras): any object with a `sheet` path, `frame_width` and
//!   `frame_height`. The cell is that size.
//!
//! Player base layers (`cell_width` + per-frame trimmed rectangles) are small
//! sheets the client caches decoded; they are not converted.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};

pub const SPRITES_JSON: &str = "data/sprites/actor_sprites.json";
pub const MOUNTS_JSON: &str = "data/items/mounts.json";
pub const PLAYER_MANIFEST: &str = "assets/player/manifest.json";
const CATEGORIES: [&str; 4] = ["enemies", "npcs", "pets", "summons"];

/// How a declared sheet is divided into cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grid {
    /// `columns` frames by `rows` directions; cell = sheet size / grid.
    Counts { columns: u32, rows: u32 },
    /// Fixed cell size; columns and rows = sheet size / cell.
    Cell { width: u32, height: u32 },
}

impl Grid {
    /// `(cell_w, cell_h, columns, rows)` of a `width` x `height` sheet, or
    /// `None` unless the grid divides it evenly.
    pub fn cells(self, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
        let (cell_w, cell_h, columns, rows) = match self {
            Self::Counts { columns, rows } => {
                if columns == 0 || rows == 0 || width % columns != 0 || height % rows != 0 {
                    return None;
                }
                (width / columns, height / rows, columns, rows)
            }
            Self::Cell { width: w, height: h } => {
                if w == 0 || h == 0 || width % w != 0 || height % h != 0 {
                    return None;
                }
                (w, h, width / w, height / h)
            }
        };
        (cell_w > 0 && cell_h > 0 && columns > 0 && rows > 0).then_some((cell_w, cell_h, columns, rows))
    }
}

/// One declared sheet: its `assets/`-relative PNG path and grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetSpec {
    pub path: String,
    pub grid: Grid,
}

/// Every uniquely declared sheet of the content tree, sorted by path, and a
/// note for each sheet left out because it is declared with two grids.
/// `actor_sprites.json` must parse; the other two files are optional.
pub fn declared_sheets(content: &Path) -> Result<(Vec<SheetSpec>, Vec<String>)> {
    let mut found = Found::default();
    let actors = std::fs::read(content.join(SPRITES_JSON)).context("read actor_sprites.json")?;
    let actors: serde_json::Value = serde_json::from_slice(&actors).context("parse actor_sprites.json")?;
    collect_actors(&actors, &mut found);
    for file in [MOUNTS_JSON, PLAYER_MANIFEST] {
        let Ok(bytes) = std::fs::read(content.join(file)) else {
            continue;
        };
        let value: serde_json::Value = serde_json::from_slice(&bytes).with_context(|| format!("parse {file}"))?;
        collect_cells(&value, &mut found);
    }
    Ok(found.finish())
}

#[derive(Default)]
struct Found {
    sheets: BTreeMap<String, Grid>,
    conflicts: Vec<String>,
}

impl Found {
    fn add(&mut self, path: String, grid: Grid) {
        match self.sheets.get(&path) {
            Some(&known) if known != grid => {
                if !self.conflicts.contains(&path) {
                    self.conflicts.push(path);
                }
            }
            Some(_) => {}
            None => {
                self.sheets.insert(path, grid);
            }
        }
    }

    fn finish(mut self) -> (Vec<SheetSpec>, Vec<String>) {
        for path in &self.conflicts {
            self.sheets.remove(path);
        }
        let specs = self.sheets.into_iter().map(|(path, grid)| SheetSpec { path, grid }).collect();
        let notes = self.conflicts.into_iter().map(|p| format!("{p} is declared with two grids")).collect();
        (specs, notes)
    }
}

fn u32_field(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<u32> {
    map.get(key).and_then(|v| v.as_u64()).and_then(|v| u32::try_from(v).ok())
}

fn children(value: &serde_json::Value) -> Box<dyn Iterator<Item = &serde_json::Value> + '_> {
    match value {
        serde_json::Value::Object(map) => Box::new(map.values()),
        serde_json::Value::Array(items) => Box::new(items.iter()),
        _ => Box::new(std::iter::empty()),
    }
}

fn collect_actors(value: &serde_json::Value, found: &mut Found) {
    if let serde_json::Value::Object(map) = value {
        let text = |k: &str| map.get(k).and_then(|v| v.as_str());
        if let (Some(category), Some(id), Some(columns), Some(rows)) =
            (text("category"), text("id"), u32_field(map, "frames"), u32_field(map, "dirs"))
        {
            let valid_id = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric());
            if CATEGORIES.contains(&category) && valid_id {
                found.add(format!("{category}/sheets/{id}.png"), Grid::Counts { columns, rows });
            }
        }
    }
    for child in children(value) {
        collect_actors(child, found);
    }
}

fn collect_cells(value: &serde_json::Value, found: &mut Found) {
    if let serde_json::Value::Object(map) = value {
        let sheet = map.get("sheet").and_then(|v| v.as_str()).and_then(static_path);
        if let (Some(path), Some(width), Some(height)) =
            (sheet, u32_field(map, "frame_width"), u32_field(map, "frame_height"))
        {
            found.add(path, Grid::Cell { width, height });
        }
    }
    for child in children(value) {
        collect_cells(child, found);
    }
}

/// The client's `reference::static_path`: a declared `/static/...` (or
/// `/assets/...`, `/png/source/...`) sheet as an `assets/`-relative path.
/// `None` for anything that is not a safe relative `.png` path.
pub fn static_path(reference: &str) -> Option<String> {
    if reference.starts_with("//") || reference.contains("://") {
        return None;
    }
    let source = reference.strip_prefix('/').unwrap_or(reference);
    let relative = if let Some(path) = source.strip_prefix("png/source/image/") {
        format!("img/{path}")
    } else if let Some(path) = source.strip_prefix("png/source/tile/") {
        format!("tiles/{path}")
    } else if let Some(path) = source.strip_prefix("assets/") {
        path.to_owned()
    } else if let Some(path) = source.strip_prefix("static/") {
        path.to_owned()
    } else if reference.starts_with('/') {
        return None;
    } else {
        reference.to_owned()
    };
    safe_png_path(&relative).then_some(relative)
}

/// A relative path the client can address and the converter can mirror:
/// `/`-separated, no empty/`.`/`..` segment, no characters a URL or a
/// Windows path would treat specially, ending in `.png`.
pub fn safe_png_path(raw: &str) -> bool {
    !raw.is_empty()
        && raw.ends_with(".png")
        && !raw.starts_with('/')
        && !raw.chars().any(|c| matches!(c, '\\' | '%' | '?' | '#' | ':' | '*' | '"' | '<' | '>' | '|') || c.is_control())
        && raw.split('/').all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}
