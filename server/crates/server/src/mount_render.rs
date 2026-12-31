use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

const SOURCE_SCHEMA_VERSION: u32 = 2;
const SOURCE_MOUNTED_Z_OFFSET: u32 = 60;
const SOURCE_STAND_FRAME_MS: u32 = 160;
const SOURCE_RUN_FRAME_MS: u32 = 90;

#[derive(Debug, Deserialize)]
pub(crate) struct MountRenderCatalogue {
    pub(crate) schema_version: u32,
    pub(crate) source_contract: SourceContract,
    pub(crate) visuals: BTreeMap<String, MountVisual>,
    pub(crate) rider_visuals: BTreeMap<String, RiderVisual>,
    pub(crate) layer_orders: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SourceContract {
    pub(crate) mounted_z_offset: u32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct MountVisual {
    pub(crate) actions: BTreeMap<String, SheetLayer>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RiderVisual {
    pub(crate) actions: BTreeMap<String, RiderAction>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RiderAction {
    pub(crate) clothes: SheetLayer,
    pub(crate) weapon: SheetLayer,
    #[serde(default)]
    pub(crate) equipment_layers: EquipmentLayers,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct EquipmentLayers {
    #[serde(default)]
    pub(crate) clothes: BTreeMap<String, SheetLayer>,
    #[serde(default)]
    pub(crate) weapon: BTreeMap<String, SheetLayer>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SheetLayer {
    pub(crate) sheet: String,
    pub(crate) frame_width: u32,
    pub(crate) frame_height: u32,
    pub(crate) directions: u32,
    pub(crate) frames_per_direction: u32,
    pub(crate) center_x: i64,
    pub(crate) center_y: i64,
    /// Source `Frame(direction * frames_per_direction)->OffsetY`, recorded for
    /// rider clothes only: `KmObj::DrawName` anchors against `m_Image[0]`.
    #[serde(default)]
    pub(crate) first_frame_offset_y_by_direction: Vec<i32>,
}

/// The validated mount sprite declaration (`GameData::mount_render`).
pub struct MountRenderer {
    catalogue: MountRenderCatalogue,
}

pub use xlqy3_shared::mount_appearance::MountSpriteDescriptor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompositeGeometry {
    width: u32,
    height: u32,
    center_x: i64,
    center_y: i64,
}

fn equipment_layers<'a>(
    mount: &'a SheetLayer,
    rider: &'a RiderAction,
    cloth_appearance: u32,
    weapon_appearance: u32,
) -> [&'a SheetLayer; 3] {
    let cloth_id = (cloth_appearance & 0xff).max(1).to_string();
    let weapon_id = (weapon_appearance & 0xff).to_string();
    let clothes = rider
        .equipment_layers
        .clothes
        .get(&cloth_id)
        .unwrap_or(&rider.clothes);
    let weapon = rider
        .equipment_layers
        .weapon
        .get(&weapon_id)
        .unwrap_or(&rider.weapon);
    [clothes, weapon, mount]
}

fn composite_geometry<'a>(
    layers: impl IntoIterator<Item = &'a SheetLayer>,
) -> Option<CompositeGeometry> {
    let mut min_x = i64::MAX;
    let mut min_y = i64::MAX;
    let mut max_x = i64::MIN;
    let mut max_y = i64::MIN;
    for layer in layers {
        let left = -layer.center_x;
        let top = -layer.center_y - i64::from(SOURCE_MOUNTED_Z_OFFSET);
        min_x = min_x.min(left);
        min_y = min_y.min(top);
        max_x = max_x.max(left + i64::from(layer.frame_width));
        max_y = max_y.max(top + i64::from(layer.frame_height));
    }
    Some(CompositeGeometry {
        width: u32::try_from(max_x.checked_sub(min_x)?).ok()?,
        height: u32::try_from(max_y.checked_sub(min_y)?).ok()?,
        center_x: -min_x,
        center_y: -min_y,
    })
}

/// Translate the rider clothes' source `OffsetY` into composite coordinates.
///
/// Source `KmObj::DrawName` (blade2/src/KmObj.cpp:217-221) places the name at
/// `m_Y - 20 - m_Z - Image->GetCenterY() + Frame->OffsetY` with `Image` =
/// `m_Image[0]`, the rider 衣服 layer, and `m_Z` = 60 while mounted
/// (KmNpc.cpp:2100). The client computes `y - composite.center_y + offset`, so
/// `offset = composite.center_y - m_Z - clothes.center_y + OffsetY`.
fn composite_label_offsets(
    geometry: &CompositeGeometry,
    clothes: &SheetLayer,
) -> Option<Vec<i32>> {
    let shift = geometry.center_y - i64::from(SOURCE_MOUNTED_Z_OFFSET) - clothes.center_y;
    clothes
        .first_frame_offset_y_by_direction
        .iter()
        .map(|offset| i32::try_from(shift + i64::from(*offset)).ok())
        .collect()
}

fn descriptor_geometry(
    visual: &MountVisual,
    rider: &RiderVisual,
    cloth_appearance: u32,
    weapon_appearance: u32,
) -> Option<CompositeGeometry> {
    let mut layers = Vec::with_capacity(6);
    for action in ["骑站", xlqy3_shared::tr!("骑行")] {
        let mount = visual.actions.get(action)?;
        let rider = rider.actions.get(action)?;
        let selected = equipment_layers(mount, rider, cloth_appearance, weapon_appearance);
        layers.push(selected[0]);
        if weapon_appearance & 0xff != 0 {
            layers.push(selected[1]);
        }
        layers.push(selected[2]);
    }
    composite_geometry(layers)
}

fn render_profession(profession: xlqy3_shared::models::Profession) -> Option<&'static str> {
    match profession {
        xlqy3_shared::models::Profession::Buddhist => Some(xlqy3_shared::tr!("武士")),
        xlqy3_shared::models::Profession::Taoist => Some(xlqy3_shared::tr!("道士")),
        xlqy3_shared::models::Profession::Scholar => Some(xlqy3_shared::tr!("法师")),
        xlqy3_shared::models::Profession::None => None,
    }
}

fn render_gender(gender: xlqy3_shared::models::Gender) -> &'static str {
    match gender {
        xlqy3_shared::models::Gender::Female => xlqy3_shared::tr!("女"),
        xlqy3_shared::models::Gender::Male => xlqy3_shared::tr!("男"),
    }
}

fn validate_sheet(layer: &SheetLayer, context: &str) -> Result<()> {
    if !layer.sheet.starts_with("/static/mounts/sheets/")
        || layer.sheet.contains("..")
        || layer.frame_width == 0
        || layer.frame_height == 0
        || layer.directions != 8
        || layer.frames_per_direction != 10
    {
        bail!("invalid source mount sheet declaration for {context}");
    }
    Ok(())
}

impl MountRenderer {
    /// Load the data-only mount sprite declaration from `data/world_tables.fbs`.
    /// Clients composite the frames from their own package sheets.
    pub fn load(data_dir: &Path) -> Result<Self> {
        load(data_dir)
    }

    /// The mounted composite of a rider, when the mount and rider are
    /// declared.
    pub fn descriptor(
        &self,
        profession: xlqy3_shared::models::Profession,
        gender: xlqy3_shared::models::Gender,
        mount_id: u8,
        cloth_appearance: u16,
        weapon_appearance: u16,
    ) -> Option<MountSpriteDescriptor> {
        descriptor(
            self,
            profession,
            gender,
            mount_id,
            cloth_appearance,
            weapon_appearance,
        )
    }
}

/// The renderer a new world starts with: none until start-up loads it;
/// unit tests read the production declaration.
pub(crate) fn initial() -> Option<std::sync::Arc<MountRenderer>> {
    #[cfg(test)]
    {
        Some(std::sync::Arc::clone(test_renderer()))
    }
    #[cfg(not(test))]
    {
        None
    }
}

/// The production declaration, loaded once for unit tests.
#[cfg(test)]
pub(crate) fn test_renderer() -> &'static std::sync::Arc<MountRenderer> {
    static RENDERER: std::sync::OnceLock<std::sync::Arc<MountRenderer>> =
        std::sync::OnceLock::new();
    RENDERER.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        std::sync::Arc::new(MountRenderer::load(&data).expect("production mount declaration"))
    })
}

fn load(data_dir: &Path) -> Result<MountRenderer> {
    let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
    let raw = std::fs::read(&path)
        .with_context(|| format!("read source mount render catalogue {}", path.display()))?;
    let catalogue = crate::world_tables_fbs::pets_mounts::decode_mount_render(&raw).with_context(
        || {
            format!(
                "decode typed source mount render catalogue {}",
                path.display()
            )
        },
    )?;
    if catalogue.schema_version != SOURCE_SCHEMA_VERSION {
        bail!(
            "unsupported source mount render schema {}, expected {}",
            catalogue.schema_version,
            SOURCE_SCHEMA_VERSION,
        );
    }
    if catalogue.source_contract.mounted_z_offset != SOURCE_MOUNTED_Z_OFFSET {
        bail!("source mounted z-offset drifted");
    }
    for (key, visual) in &catalogue.visuals {
        for action in ["骑站", xlqy3_shared::tr!("骑行")] {
            let layer = visual
                .actions
                .get(action)
                .ok_or_else(|| anyhow!("mount {key} has no {action} action"))?;
            validate_sheet(layer, &format!("{key}/{action}"))?;
        }
    }
    for (key, visual) in &catalogue.rider_visuals {
        for action in ["骑站", xlqy3_shared::tr!("骑行")] {
            let rider = visual
                .actions
                .get(action)
                .ok_or_else(|| anyhow!("rider {key} has no {action} action"))?;
            validate_sheet(&rider.clothes, &format!("{key}/{action}/clothes"))?;
            validate_sheet(&rider.weapon, &format!("{key}/{action}/weapon"))?;
            for (id, clothes) in std::iter::once(("base", &rider.clothes))
                .chain(rider.equipment_layers.clothes.iter().map(|(id, layer)| (id.as_str(), layer)))
            {
                if clothes.first_frame_offset_y_by_direction.len() != clothes.directions as usize {
                    bail!("rider {key}/{action}/clothes/{id} lacks source first-frame OffsetY");
                }
            }
        }
        for action in ["骑站", xlqy3_shared::tr!("骑行")] {
            let order_key = format!("{key}/{action}");
            let orders = catalogue
                .layer_orders
                .get(&order_key)
                .ok_or_else(|| anyhow!("rider {order_key} has no source layer order"))?;
            if orders.len() != 80
                || orders.iter().any(|order| {
                    order.len() != 3 || order.chars().any(|layer| !matches!(layer, '0' | '1' | '2'))
                })
            {
                bail!("rider {order_key} has invalid source layer order");
            }
        }
    }
    Ok(MountRenderer { catalogue })
}

fn descriptor(
    state: &MountRenderer,
    profession: xlqy3_shared::models::Profession,
    gender: xlqy3_shared::models::Gender,
    mount_id: u8,
    cloth_appearance: u16,
    weapon_appearance: u16,
) -> Option<MountSpriteDescriptor> {
    if !(1..=10).contains(&mount_id) {
        return None;
    }
    let profession = render_profession(profession)?;
    let gender = render_gender(gender);
    let mount_key = format!("{profession}/{mount_id:03}");
    let visual = state.catalogue.visuals.get(&mount_key)?;
    let rider = state
        .catalogue
        .rider_visuals
        .get(&format!("{profession}/{gender}"))?;
    let stand = visual.actions.get("骑站")?;
    let geometry = descriptor_geometry(
        visual,
        rider,
        u32::from(cloth_appearance),
        u32::from(weapon_appearance),
    )?;
    let label_offsets = |action: &str| -> Option<Vec<i32>> {
        let [clothes, _, _] = equipment_layers(
            visual.actions.get(action)?,
            rider.actions.get(action)?,
            u32::from(cloth_appearance),
            u32::from(weapon_appearance),
        );
        composite_label_offsets(&geometry, clothes)
    };
    let stand_first_frame_offset_y_by_direction = label_offsets("骑站")?;
    let run_first_frame_offset_y_by_direction = label_offsets(xlqy3_shared::tr!("骑行"))?;
    Some(MountSpriteDescriptor {
        stand_first_frame_offset_y_by_direction,
        run_first_frame_offset_y_by_direction,
        stand_frame_ms: SOURCE_STAND_FRAME_MS,
        run_frame_ms: SOURCE_RUN_FRAME_MS,
        frame_base: format!("mount/{profession}-{mount_id}-{gender}"),
        frame_width: geometry.width,
        frame_height: geometry.height,
        directions: stand.directions,
        frames_per_direction: stand.frames_per_direction,
        center_x: geometry.center_x,
        center_y: geometry.center_y,
        cloth_appearance,
        weapon_appearance,
    })
}

pub fn stand_frame_ms() -> u32 {
    SOURCE_STAND_FRAME_MS
}
pub fn run_frame_ms() -> u32 {
    SOURCE_RUN_FRAME_MS
}

#[cfg(test)]
mod player_view_tests;
#[cfg(test)]
mod tests {
    use super::*;

    fn layer(width: u32, height: u32, center_x: i64, center_y: i64) -> SheetLayer {
        SheetLayer {
            sheet: "/static/mounts/sheets/test.png".to_owned(),
            frame_width: width,
            frame_height: height,
            directions: 8,
            frames_per_direction: 10,
            center_x,
            center_y,
            first_frame_offset_y_by_direction: Vec::new(),
        }
    }

    #[test]
    fn mounted_label_offsets_follow_the_rider_clothes_frame() {
        // Arrange: 640x480 mount (CenterY 232) under a 160-CenterY rider.
        let mount = layer(640, 480, 314, 232);
        let mut clothes = layer(320, 240, 159, 160);
        clothes.first_frame_offset_y_by_direction = vec![79, 78, 76, 76, 76, 78, 79, 80];
        let geometry = composite_geometry([&mount, &clothes]).expect("composite geometry");

        // Act
        let offsets = composite_label_offsets(&geometry, &clothes).expect("offsets");

        // Assert: KmObj::DrawName top = y - m_Z - CenterY + OffsetY, so the
        // client's `y - composite.center_y + offset` lands on the rider.
        let tops = offsets
            .iter()
            .map(|offset| i64::from(*offset) - geometry.center_y)
            .collect::<Vec<_>>();
        assert_eq!(geometry.center_y, 292);
        assert_eq!(tops, [79, 78, 76, 76, 76, 78, 79, 80].map(|source| source - 60 - 160));
    }

    #[test]
    fn composite_geometry_preserves_each_source_hotspot_without_clipping() {
        let mount = layer(320, 240, 320, 135);
        let rider = layer(320, 240, 159, 160);
        let geometry = composite_geometry([&mount, &rider]).expect("composite geometry");

        assert_eq!(
            geometry,
            CompositeGeometry {
                width: 481,
                height: 265,
                center_x: 320,
                center_y: 220,
            }
        );
        for source in [&mount, &rider] {
            let x = geometry.center_x - source.center_x;
            let y = geometry.center_y - source.center_y - i64::from(SOURCE_MOUNTED_Z_OFFSET);
            assert!(x >= 0 && y >= 0);
            assert!(x + i64::from(source.frame_width) <= i64::from(geometry.width));
            assert!(y + i64::from(source.frame_height) <= i64::from(geometry.height));
            assert_eq!(x + source.center_x, geometry.center_x);
            assert_eq!(
                y + source.center_y + i64::from(SOURCE_MOUNTED_Z_OFFSET),
                geometry.center_y
            );
        }
    }

    #[test]
    fn every_fresh_starter_mount_layer_is_a_materialized_png_atlas() {
        let Some(assets_dir) = crate::map_transport::test_assets::optional_assets() else {
            return;
        };
        // Arrange: every starter mount is source id 005, and each complete
        // profession/gender equipment set resolves both rider layers to 007.
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let catalogue: MountRenderCatalogue = serde_json::from_slice(
            &std::fs::read(project_root.join("data/items/mounts.json"))
                .expect("source mount catalogue"),
        )
        .expect("valid source mount catalogue");
        let mut selected = BTreeMap::new();
        for (profession, gender) in [
            ("武士", "男"),
            ("武士", "女"),
            ("法师", "男"),
            ("法师", "女"),
            ("道士", "男"),
            ("道士", "女"),
        ] {
            let mount = &catalogue.visuals[&format!("{profession}/005")];
            let rider = &catalogue.rider_visuals[&format!("{profession}/{gender}")];
            for action in ["骑站", "骑行"] {
                let mount_layer = &mount.actions[action];
                let rider_action = &rider.actions[action];
                for layer in equipment_layers(mount_layer, rider_action, 7, 7) {
                    selected.insert(layer.sheet.clone(), layer.clone());
                }
            }
        }

        // Act
        let dimensions = selected
            .values()
            .map(|layer| {
                let relative = layer
                    .sheet
                    .strip_prefix("/static/")
                    .expect("validated source mount sheet");
                let path = assets_dir.join(relative);
                (
                    path.clone(),
                    image::image_dimensions(&path)
                        .unwrap_or_else(|error| panic!("decode {}: {error}", path.display())),
                    (
                        layer.frame_width * layer.frames_per_direction,
                        layer.frame_height * layer.directions,
                    ),
                )
            })
            .collect::<Vec<_>>();

        // Assert
        assert_eq!(dimensions.len(), 30);
        for (path, actual, expected) in dimensions {
            assert_eq!(actual, expected, "{} atlas geometry", path.display());
        }
    }

    #[test]
    fn main_story_power_mount_layers_are_materialized_png_atlases() {
        let Some(assets_dir) = crate::map_transport::test_assets::optional_assets() else {
            return;
        };
        // Arrange: the powered main-story fixtures use source mount 008 with
        // clothes and weapon appearance 009 for both real characters.
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let catalogue: MountRenderCatalogue = serde_json::from_slice(
            &std::fs::read(project_root.join("data/items/mounts.json"))
                .expect("source mount catalogue"),
        )
        .expect("valid source mount catalogue");
        let mut selected = BTreeMap::new();
        for (profession, gender) in [("道士", "女"), ("法师", "男")] {
            let mount = &catalogue.visuals[&format!("{profession}/008")];
            let rider = &catalogue.rider_visuals[&format!("{profession}/{gender}")];
            for action in ["骑站", "骑行"] {
                let mount_layer = &mount.actions[action];
                let rider_action = &rider.actions[action];
                for layer in equipment_layers(mount_layer, rider_action, 9, 9) {
                    selected.insert(layer.sheet.clone(), layer.clone());
                }
            }
        }

        // Act
        let dimensions = selected
            .values()
            .map(|layer| {
                let relative = layer
                    .sheet
                    .strip_prefix("/static/")
                    .expect("validated source mount sheet");
                let path = assets_dir.join(relative);
                (
                    path.clone(),
                    image::image_dimensions(&path)
                        .unwrap_or_else(|error| panic!("decode {}: {error}", path.display())),
                    (
                        layer.frame_width * layer.frames_per_direction,
                        layer.frame_height * layer.directions,
                    ),
                )
            })
            .collect::<Vec<_>>();

        // Assert
        assert_eq!(dimensions.len(), 12);
        for (path, actual, expected) in dimensions {
            assert_eq!(actual, expected, "{} atlas geometry", path.display());
        }
    }
}
