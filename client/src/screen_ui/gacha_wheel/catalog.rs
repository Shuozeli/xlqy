//! Where the 16 prizes of the ring stand, and their pictures (`world.item_defs`
//! -> `asset_url`). What the prizes are is in `xlqy_core::v3_ui`.
//!
//! Zero original game assets are embedded or committed here; every sprite is
//! loaded dynamically at runtime via the standard `world.item_defs` catalogue
//! with a crisp calligraphic tier emblem fallback while loading or offline.

use bevy_egui::egui::{self, Rect, Vec2};

use crate::runtime_config::art_set;
use crate::runtime_config::asset_urls::{asset_url, static_asset_url};
use xlqy_core::system_settings::ArtSet;
pub use xlqy_core::v3_ui::{
    gacha_hint, gacha_rates, mythic_passive_rows, passive_for_item, resolve_slot_for_outcome, wheel_slots, GachaTier,
    PrizeSlot,
};
use xlqy_core::world::WorldSnapshot;

/// The picture of a prize: a whole file, or a part of a sheet.
pub struct ResolvedSprite {
    pub uri: String,
    pub part: Option<SheetPart>,
}

impl ResolvedSprite {
    /// Draw it in `rect`; a part of a sheet as large as fits, not stretched.
    pub fn paint(self, ui: &egui::Ui, rect: Rect) {
        let mut img = egui::Image::from_uri(self.uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options());
        let mut place = rect;
        if let Some(part) = self.part {
            img = img.uv(Rect::from_min_max(part.from.into(), part.to.into()));
            let height = rect.height().min(rect.width() / part.aspect);
            let size = Vec2::new(height * part.aspect, height);
            place = Rect::from_center_size(rect.center(), size);
        }
        img.fit_to_exact_size(place.size()).paint_at(ui, place);
    }
}

/// A part of a sheet, in shares of its width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetPart {
    pub from: [f32; 2],
    pub to: [f32; 2],
    /// Width over height as it is drawn.
    pub aspect: f32,
}

/// The cells of a pet sheet: ten frames in eight directions.
const PET_CELL: [f32; 2] = [320.0, 240.0];
const PET_GRID: [f32; 2] = [10.0, 8.0];

/// What a standing pet covers of the first cell of its sheet, taken from the
/// enlarged sheet while 界面图片 高清 is shown.
fn standing_pet(id: &str, [left, top, right, bottom]: [f32; 4], set: ArtSet) -> ResolvedSprite {
    let sheet = format!("pets/sheets/{id}.png");
    // A sheet in one file for each direction would have another grid.
    let cut = art_set::enlarged_cell(&sheet, set).filter(|cut| !cut.split);
    let (uri, [x, y, width, height]) = match cut {
        Some(cut) => (format!("assets/hd/pets/sheets/{id}.webp"), cut.kept.map(|v| v as f32)),
        None => (format!("assets/{sheet}"), [0.0, 0.0, PET_CELL[0], PET_CELL[1]]),
    };
    // Outside of what the enlarged sheet keeps there is nothing to see.
    let across = [left, right].map(|at| (at - x).clamp(0.0, width));
    let down = [top, bottom].map(|at| (at - y).clamp(0.0, height));
    let share = |at: [f32; 2]| [at[0] / (width * PET_GRID[0]), at[1] / (height * PET_GRID[1])];
    ResolvedSprite {
        uri: static_asset_url(&uri),
        part: Some(SheetPart {
            from: share([across[0], down[0]]),
            to: share([across[1], down[1]]),
            aspect: (across[1] - across[0]) / (down[1] - down[0]),
        }),
    }
}

/// The runtime picture of a wheel prize (no original art is in the repository).
pub fn resolve_icon_sprite(world: &WorldSnapshot, item_name: &str) -> Option<ResolvedSprite> {
    if item_name == "齐天大圣" {
        return Some(standing_pet("8abbeaddd52b631a49d3", [86.0, 17.0, 248.0, 178.0], art_set::shown()));
    }
    if item_name == "从从" {
        return Some(standing_pet("ab0fa20825a26e149b59", [134.0, 66.0, 185.0, 193.0], art_set::shown()));
    }
    let lookup = |needle: &str| {
        world
            .item_defs
            .iter()
            .find(|d| d.name == needle && !d.visual_asset_id.is_empty())
            .map(|d| ResolvedSprite {
                uri: asset_url(&d.visual_asset_id),
                part: None,
            })
    };
    if let Some(sp) = lookup(item_name) {
        return Some(sp);
    }
    if item_name == "钱袋(5万)" {
        return Some(ResolvedSprite {
            uri: static_asset_url("items/v3/money_pouch_50k.png"),
            part: None,
        });
    }
    if item_name == "单宠灵泉露" {
        return Some(ResolvedSprite {
            uri: static_asset_url("items/v3/pet_spring_dew.png"),
            part: None,
        });
    }
    // The 极品 pets wear the plain pet's picture.
    lookup(item_name.strip_prefix("极品")?)
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
