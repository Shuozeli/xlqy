use super::{HudLocation, MinimapProjection};
use crate::{ui::WorldSnapshot, Walker};

const SMALL_IMAGE_WIDTH: f32 = 160.0;
/// song12 cells of the HUD map label slot (116 px).
const MAP_LABEL_CELLS: usize = 19;

pub(crate) fn project(world: &WorldSnapshot, walker: &Walker, revision: u64) -> HudLocation {
    let current = walker.have_pos
        && walker.last_map == world.char.map
        && walker.applied_placement_revision == revision
        && walker.pos.is_finite();
    let (x, y) = if current {
        (walker.pos.x, walker.pos.y)
    } else {
        (world.char.x as f32, world.char.y as f32)
    };
    HudLocation {
        map: world.char.map.clone(),
        position: (x.clamp(0.0, 65535.0), y.clamp(0.0, 65535.0)),
        search: None,
    }
}

impl HudLocation {
    pub(crate) fn label(&self) -> String {
        // Menu.cpp: GpSpc->m_X / 128 and GpSpc->m_Y / 64.
        let coordinates = format!(
            "[{},{}]",
            (self.position.0 / 128.0) as u16,
            (self.position.1 / 64.0) as u16
        );
        // i18n: the map's display name. An English name is cut to keep the
        // label within the 116 px slot (19 song12 cells); Chinese names fit.
        let mut name = xlqy_core::i18n::display_name(&self.map);
        if name.is_ascii() {
            name.truncate(MAP_LABEL_CELLS.saturating_sub(coordinates.len()).max(1));
            name.truncate(name.trim_end().len());
        }
        format!("{name}{coordinates}")
    }

    #[cfg(test)]
    pub(crate) fn minimap(
        &self,
        image_size: (f32, f32),
        world_size: (f32, f32),
        state: u8,
    ) -> Option<MinimapProjection> {
        self.minimap_centered(image_size, world_size, state, None)
    }

    /// As `minimap` (the uncentred test form), centred on `pan` (image pixels) when the player
    /// has right-dragged the minimap (source `m_SmallMapMove`).
    pub(crate) fn minimap_centered(
        &self,
        image_size: (f32, f32),
        world_size: (f32, f32),
        state: u8,
        pan: Option<(f32, f32)>,
    ) -> Option<MinimapProjection> {
        if [image_size.0, image_size.1, world_size.0, world_size.1]
            .iter()
            .any(|n| !n.is_finite() || *n <= 0.0)
        {
            return None;
        }
        // SmallMap.cpp ChangeSize/LoadMap: a map whose minimap image is at
        // most 160 px wide never enlarges, whatever size was selected.
        let state = if image_size.0 <= SMALL_IMAGE_WIDTH {
            0
        } else {
            state
        };
        let size: (f32, f32) = if state == 0 {
            (160.0, 120.0)
        } else {
            (320.0, 240.0)
        };
        let source_size = if state == 2 {
            image_size
        } else {
            (size.0.min(image_size.0), size.1.min(image_size.1))
        };
        let center = pan.unwrap_or((
            self.position.0 * image_size.0 / world_size.0,
            self.position.1 * image_size.1 / world_size.1,
        ));
        Some(MinimapProjection {
            size,
            source_size,
            image_size,
            world_size,
            source_origin: (
                (center.0 - source_size.0 * 0.5).clamp(0.0, image_size.0 - source_size.0),
                (center.1 - source_size.1 * 0.5).clamp(0.0, image_size.1 - source_size.1),
            ),
        })
    }
}

impl MinimapProjection {
    pub(crate) fn point(&self, position: (f32, f32)) -> (f32, f32) {
        (
            (position.0 * self.image_size.0 / self.world_size.0 - self.source_origin.0)
                * self.size.0
                / self.source_size.0,
            (position.1 * self.image_size.1 / self.world_size.1 - self.source_origin.1)
                * self.size.1
                / self.source_size.1,
        )
    }

    /// Inverse of [`Self::point`]: the world point under a minimap pixel
    /// (SmallMap.cpp GetAutoMovePiont).
    pub(crate) fn world_point(&self, minimap: (f32, f32)) -> (f32, f32) {
        (
            (minimap.0 * self.source_size.0 / self.size.0 + self.source_origin.0)
                * self.world_size.0
                / self.image_size.0,
            (minimap.1 * self.source_size.1 / self.size.1 + self.source_origin.1)
                * self.world_size.1
                / self.image_size.1,
        )
    }
}
