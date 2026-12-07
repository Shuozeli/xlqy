use super::super::super::PackageRead;
use super::{
    crop, GlowLayer, Layer, MountFrameError, MountFrameKey, MountVisual, RiderAction,
    RiderVisual, MOUNTED_Z_OFFSET,
};

const MAX_CANVAS_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy)]
struct Geometry {
    width: u32,
    height: u32,
    center_x: i64,
    center_y: i64,
}

/// The canvas and the declared mount/rider layers for one key, in paint
/// order, resolved without reading any file.
pub(super) struct Plan<'a> {
    geometry: Geometry,
    pub(super) layers: Vec<Planned<'a>>,
}

/// A full-canvas mount/rider layer, or the packed weapon glow that
/// `KmObj::DrawImage` paints right after the weapon (KmObj.cpp:133-140).
#[derive(Clone, Copy)]
pub(super) enum Planned<'a> {
    Canvas(&'a Layer),
    Glow(&'a GlowLayer),
}

impl Planned<'_> {
    #[cfg(any(target_arch = "wasm32", test, feature = "godot_host"))]
    pub(super) fn sheet(&self) -> &'static str {
        match self {
            Self::Canvas(layer) => layer.sheet,
            Self::Glow(glow) => glow.sheet,
        }
    }
}

pub(super) fn plan<'a>(
    key: &MountFrameKey,
    mounts: &'a [MountVisual],
    riders: &'a [RiderVisual],
) -> Result<Plan<'a>, MountFrameError> {
    let mount_key = format!("{}/{:03}", key.profession, key.mount_id);
    let rider_key = format!("{}/{}", key.profession, key.gender);
    let mount = mounts
        .iter()
        .find(|visual| visual.key == mount_key)
        .ok_or(MountFrameError::MissingDeclaration)?;
    let rider = riders
        .iter()
        .find(|visual| visual.key == rider_key)
        .ok_or(MountFrameError::MissingDeclaration)?;
    let geometry = geometry(mount, rider, key)?;
    let (mount_layer, rider_action) = if key.action == "骑行" {
        (&mount.run, &rider.run)
    } else {
        (&mount.stand, &rider.stand)
    };
    let index =
        usize::try_from(key.direction * 10 + key.frame).map_err(|_| MountFrameError::OutOfRange)?;
    let order = rider_action
        .orders
        .get(index)
        .ok_or(MountFrameError::MissingDeclaration)?;
    let selected = selected_layers(mount_layer, rider_action, key);
    let glow = rider_action
        .weapon_effects
        .iter()
        .find(|glow| key.weapon_class != 0 && glow.class == key.weapon_class);
    let mut layers = Vec::with_capacity(4);
    for layer_id in order.chars() {
        match layer_id {
            '0' => layers.push(Planned::Canvas(selected[0])),
            '1' if key.weapon != 0 => {
                layers.push(Planned::Canvas(selected[1]));
                layers.extend(glow.map(Planned::Glow));
            }
            '1' => {}
            '2' => layers.push(Planned::Canvas(selected[2])),
            _ => return Err(MountFrameError::MissingDeclaration),
        }
    }
    Ok(Plan { geometry, layers })
}

#[cfg(test)]
pub(super) fn render_png(
    package: &dyn PackageRead,
    key: &MountFrameKey,
    mounts: &[MountVisual],
    riders: &[RiderVisual],
) -> Result<Vec<u8>, MountFrameError> {
    super::super::encode_png(render_rgba(package, key, mounts, riders)?)
        .map_err(MountFrameError::Encode)
}

pub(super) fn render_rgba(
    package: &dyn PackageRead,
    key: &MountFrameKey,
    mounts: &[MountVisual],
    riders: &[RiderVisual],
) -> Result<image::RgbaImage, MountFrameError> {
    let Plan { geometry, layers } = plan(key, mounts, riders)?;
    let mut canvas = image::RgbaImage::new(geometry.width, geometry.height);
    for layer in layers {
        let (crop, left, top) = match layer {
            Planned::Canvas(layer) => (
                crop::layer_rect(package, layer, key.direction, key.frame)?,
                -layer.center_x,
                -layer.center_y,
            ),
            Planned::Glow(glow) => glow_rect(package, glow, key)?,
        };
        image::imageops::overlay(
            &mut canvas,
            &crop,
            geometry.center_x + left,
            geometry.center_y + top - MOUNTED_Z_OFFSET,
        );
    }
    Ok(canvas)
}

/// The packed glow frame and its offset from the shared centre. The glow is
/// clipped to the rider canvas, whose bounds stay those of the declared
/// clothes/weapon/mount layers so the server's sprite geometry is unchanged.
fn glow_rect(
    package: &dyn PackageRead,
    glow: &GlowLayer,
    key: &MountFrameKey,
) -> Result<(image::RgbaImage, i64, i64), MountFrameError> {
    let index = usize::try_from(key.direction * 10 + key.frame)
        .map_err(|_| MountFrameError::OutOfRange)?;
    let [width, height, left, top] = *glow
        .frames
        .get(index)
        .ok_or(MountFrameError::OutOfRange)?;
    let size = |value: i64| u32::try_from(value).map_err(|_| MountFrameError::OutOfRange);
    let crop = crop::rect(
        package,
        glow.sheet,
        key.frame * glow.cell_width,
        key.direction * glow.cell_height,
        size(width)?,
        size(height)?,
    )?;
    Ok((crop, left - glow.center_x, top - glow.center_y))
}

fn selected_layers<'a>(
    mount: &'a Layer,
    rider: &'a RiderAction,
    key: &MountFrameKey,
) -> [&'a Layer; 3] {
    let clothes = rider
        .equipment_clothes
        .iter()
        .find(|entry| entry.id == key.cloth)
        .map_or(&rider.clothes, |entry| &entry.layer);
    let weapon = rider
        .equipment_weapons
        .iter()
        .find(|entry| entry.id == key.weapon)
        .map_or(&rider.weapon, |entry| &entry.layer);
    [clothes, weapon, mount]
}

fn geometry(
    mount: &MountVisual,
    rider: &RiderVisual,
    key: &MountFrameKey,
) -> Result<Geometry, MountFrameError> {
    let mut min_x = i64::MAX;
    let mut min_y = i64::MAX;
    let mut max_x = i64::MIN;
    let mut max_y = i64::MIN;
    for (mount_layer, rider_action) in [(&mount.stand, &rider.stand), (&mount.run, &rider.run)] {
        let selected = selected_layers(mount_layer, rider_action, key);
        for (index, layer) in selected.into_iter().enumerate() {
            if index == 1 && key.weapon == 0 {
                continue;
            }
            let left = layer
                .center_x
                .checked_neg()
                .ok_or(MountFrameError::InvalidGeometry)?;
            let top = layer
                .center_y
                .checked_neg()
                .and_then(|value| value.checked_sub(MOUNTED_Z_OFFSET))
                .ok_or(MountFrameError::InvalidGeometry)?;
            min_x = min_x.min(left);
            min_y = min_y.min(top);
            max_x = max_x.max(
                left.checked_add(i64::from(layer.frame_width))
                    .ok_or(MountFrameError::InvalidGeometry)?,
            );
            max_y = max_y.max(
                top.checked_add(i64::from(layer.frame_height))
                    .ok_or(MountFrameError::InvalidGeometry)?,
            );
        }
    }
    let width = u32::try_from(
        max_x
            .checked_sub(min_x)
            .ok_or(MountFrameError::InvalidGeometry)?,
    )
    .map_err(|_| MountFrameError::InvalidGeometry)?;
    let height = u32::try_from(
        max_y
            .checked_sub(min_y)
            .ok_or(MountFrameError::InvalidGeometry)?,
    )
    .map_err(|_| MountFrameError::InvalidGeometry)?;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) * 4 > MAX_CANVAS_BYTES {
        return Err(MountFrameError::InvalidGeometry);
    }
    Ok(Geometry {
        width,
        height,
        center_x: -min_x,
        center_y: -min_y,
    })
}
