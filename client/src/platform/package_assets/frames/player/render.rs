use std::fmt;

use super::super::super::{AssetError, PackageRead};
use super::super::layers;
use super::{crop, Action, Layer, LayerKind, PlayerFrameKey, Variant, PLAYER_VARIANTS};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerFrameError {
    InvalidKey,
    NoFrame,
    Asset(AssetError),
    Decode(String),
    OutOfRange,
    EmptyComposite,
    #[cfg_attr(not(test), allow(dead_code))]
    Encode(String),
}

impl fmt::Display for PlayerFrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey => formatter.write_str("invalid packaged player frame key"),
            Self::NoFrame => formatter.write_str("no declared player frame"),
            Self::Asset(error) => write!(formatter, "{error}"),
            Self::Decode(error) => write!(formatter, "player layer decode failed: {error}"),
            Self::OutOfRange => formatter.write_str("player frame outside sheet"),
            Self::EmptyComposite => formatter.write_str("player frame has no visible pixels"),
            Self::Encode(error) => write!(formatter, "player frame PNG encode failed: {error}"),
        }
    }
}

impl std::error::Error for PlayerFrameError {}

impl From<AssetError> for PlayerFrameError {
    fn from(error: AssetError) -> Self {
        Self::Asset(error)
    }
}

impl PlayerFrameKey {
    #[cfg(test)]
    pub fn render_png(&self, package: &dyn PackageRead) -> Result<Vec<u8>, PlayerFrameError> {
        render_with_manifest(package, self, PLAYER_VARIANTS)
    }

    pub fn render_rgba(
        &self,
        package: &dyn PackageRead,
    ) -> Result<image::RgbaImage, PlayerFrameError> {
        compose_with_manifest(package, self, PLAYER_VARIANTS)
    }
}

impl PlayerFrameKey {
    /// Package sheets this frame reads, in paint order (may repeat a sheet).
    #[allow(dead_code)]
    pub fn required_sheets(&self) -> Result<Vec<&'static str>, PlayerFrameError> {
        Ok(plan_with_manifest(self, PLAYER_VARIANTS)?
            .into_iter()
            .map(|layer| layer.sheet)
            .collect())
    }
}

/// One source layer crop and its canvas placement, in declared paint order.
pub(super) struct PlannedLayer {
    pub(super) sheet: &'static str,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    left: i64,
    top: i64,
}

/// Resolve the manifest rows for a key without touching any file. Both the
/// renderer and remote prefetchers use this, so they cannot disagree about
/// which sheets a frame needs.
pub(super) fn plan_with_manifest(
    key: &PlayerFrameKey,
    variants: &[Variant],
) -> Result<Vec<PlannedLayer>, PlayerFrameError> {
    let variant = variants
        .iter()
        .find(|variant| variant.name == key.variant)
        .ok_or(PlayerFrameError::NoFrame)?;
    let action = key
        .action
        .as_deref()
        .and_then(|name| variant.actions.iter().find(|action| action.name == name))
        .or_else(|| variant.actions.iter().find(|action| action.name == "站立"))
        .ok_or(PlayerFrameError::NoFrame)?;
    let index = key
        .direction
        .checked_mul(action.frames_per_direction)
        .and_then(|base| base.checked_add(key.frame))
        .and_then(|index| usize::try_from(index).ok())
        .ok_or(PlayerFrameError::NoFrame)?;
    let order = action
        .layer_orders
        .get(index)
        .ok_or(PlayerFrameError::NoFrame)?;
    let mut planned = Vec::with_capacity(order.len());
    for kind in *order {
        let layer = match kind {
            LayerKind::Clothes => action
                .clothes
                .iter()
                .find(|layer| layer.id == key.cloth.max(1))
                .map(|entry| &entry.layer)
                .or_else(|| base_layer(action, *kind)),
            LayerKind::Weapon if key.weapon == 0 => None,
            LayerKind::Weapon => action
                .weapons
                .iter()
                .find(|layer| layer.id == key.weapon)
                .map(|entry| &entry.layer)
                .or_else(|| base_layer(action, *kind)),
            // Jumping draws the shadow on the ground (`Y`, not `Y - m_Z`,
            // `KmObj.cpp:111-118`); baking it into the lifted frame makes the
            // shadow float mid-air with the jumper.
            LayerKind::Shadow if key.action.as_deref() == Some(xlqy_core::jump::JUMP_ACTION) => {
                None
            }
            LayerKind::Shadow => base_layer(action, *kind),
        };
        let Some(layer) = layer else { continue };
        // KmObj::DrawImage draws m_Image[4] (武器特效) right after the weapon
        // with the same frame index and placement (KmObj.cpp:133-140).
        let glow = (*kind == LayerKind::Weapon)
            .then(|| weapon_effect(action, key.weapon_class))
            .flatten();
        for layer in std::iter::once(layer).chain(glow) {
            plan_layer(&mut planned, layer, key, index)?;
        }
    }
    if key.enlarged {
        for layer in &mut planned {
            layer.enlarge(key.direction)?;
        }
    }
    Ok(planned)
}

impl PlannedLayer {
    /// The same layer of the enlarged copy of its sheet.
    fn enlarge(&mut self, direction: u32) -> Result<(), PlayerFrameError> {
        let files = layers::copy_of(self.sheet).ok_or(PlayerFrameError::NoFrame)?;
        let (sheet, row) =
            layers::of_direction(files, direction).ok_or(PlayerFrameError::OutOfRange)?;
        let cell_height = self.y.checked_div(direction).unwrap_or(0);
        self.sheet = sheet;
        self.y = row * cell_height;
        for side in [&mut self.x, &mut self.y, &mut self.width, &mut self.height] {
            *side *= layers::PLAYER;
        }
        self.left *= i64::from(layers::PLAYER);
        self.top *= i64::from(layers::PLAYER);
        Ok(())
    }
}

fn weapon_effect(action: &Action, class: u32) -> Option<&Layer> {
    action
        .weapon_effects
        .iter()
        .find(|entry| class != 0 && entry.id == class)
        .map(|entry| &entry.layer)
}

fn plan_layer(
    planned: &mut Vec<PlannedLayer>,
    layer: &Layer,
    key: &PlayerFrameKey,
    index: usize,
) -> Result<(), PlayerFrameError> {
    let Some(frame) = layer.frames.get(index) else {
        return Ok(());
    };
    planned.push(PlannedLayer {
        sheet: layer.sheet,
        width: u32::try_from(frame[0]).map_err(|_| PlayerFrameError::OutOfRange)?,
        height: u32::try_from(frame[1]).map_err(|_| PlayerFrameError::OutOfRange)?,
        x: key
            .frame
            .checked_mul(layer.cell_width)
            .ok_or(PlayerFrameError::OutOfRange)?,
        y: key
            .direction
            .checked_mul(layer.cell_height)
            .ok_or(PlayerFrameError::OutOfRange)?,
        left: frame[2],
        top: frame[3],
    });
    Ok(())
}

#[cfg(test)]
pub(super) fn render_with_manifest(
    package: &dyn PackageRead,
    key: &PlayerFrameKey,
    variants: &[Variant],
) -> Result<Vec<u8>, PlayerFrameError> {
    super::super::encode_png(compose_with_manifest(package, key, variants)?)
        .map_err(PlayerFrameError::Encode)
}

pub(super) fn compose_with_manifest(
    package: &dyn PackageRead,
    key: &PlayerFrameKey,
    variants: &[Variant],
) -> Result<image::RgbaImage, PlayerFrameError> {
    let times = if key.enlarged { layers::PLAYER } else { 1 };
    let mut canvas = image::RgbaImage::new(320 * times, 240 * times);
    for layer in plan_with_manifest(key, variants)? {
        let image = crop::layer_rect(
            package,
            layer.sheet,
            layer.x,
            layer.y,
            layer.width,
            layer.height,
        )?;
        image::imageops::overlay(&mut canvas, &image, layer.left, layer.top);
    }
    if !canvas.pixels().any(|pixel| pixel.0[3] != 0) {
        return Err(PlayerFrameError::EmptyComposite);
    }
    Ok(canvas)
}

fn base_layer(action: &Action, kind: LayerKind) -> Option<&Layer> {
    action
        .base_layers
        .iter()
        .find(|layer| layer.kind == kind)
        .map(|entry| &entry.layer)
}
