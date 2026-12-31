//! Actor sprite presentation metadata published in world snapshots.
//!
//! The server never reads `assets/` at runtime. The extracted visual
//! manifests (`assets/{enemies,npcs,pets,summons,player}/manifest.json`) and
//! atlas sheet sizes are compiled offline into the versioned declaration
//! `data/sprites/actor_sprites.json`:
//!
//! ```text
//! cargo run --release -p xlqy3-server --example export_actor_sprites
//! ```
//!
//! Startup loads that declaration fail-closed; `generated_catalogue_matches_assets`
//! keeps it in sync with the assets it was built from.

use std::collections::BTreeMap;
use std::path::Path;
#[cfg(test)]
use std::sync::OnceLock;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

#[cfg(test)]
pub(crate) const CATALOGUE_RELATIVE_PATH: &str = "sprites/actor_sprites.json";
const SCHEMA_VERSION: u32 = 1;

// ── typed descriptors ────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SpriteDesc {
    pub(crate) category: String,
    pub(crate) id: String,
    pub(crate) fw: f32,
    pub(crate) fh: f32,
    pub(crate) dirs: i32,
    pub(crate) frames: i32,
    pub(crate) cx: f32,
    pub(crate) cy: f32,
    pub(crate) frame_ms: i32,
    pub(crate) first_frame_offset_y_by_direction: Vec<i32>,
    pub(crate) sheet_width: u32,
    pub(crate) sheet_height: u32,
    pub(crate) cell_width: u32,
    pub(crate) cell_height: u32,
    pub(crate) actions: Vec<SpriteActionDesc>,
    /// Source CHR `尸体=0` (manifest `corpse_persists: false`).
    pub(crate) corpse_fades: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SpriteActionDesc {
    pub(crate) name: String,
    pub(crate) category: String,
    pub(crate) id: String,
    pub(crate) fw: f32,
    pub(crate) fh: f32,
    pub(crate) dirs: i32,
    pub(crate) frames: i32,
    pub(crate) cx: f32,
    pub(crate) cy: f32,
    pub(crate) frame_ms: i32,
    pub(crate) first_frame_offset_y_by_direction: Vec<i32>,
    pub(crate) sheet_width: u32,
    pub(crate) sheet_height: u32,
    pub(crate) cell_width: u32,
    pub(crate) cell_height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlayerSpriteMetadata {
    pub(crate) center_y: f32,
    pub(crate) first_frame_offset_y_by_direction: Vec<i32>,
    /// `(action name, frames per direction, frame ms)`.
    pub(crate) actions: Vec<(String, i32, i32)>,
}

/// The versioned on-disk declaration. Keys of `enemies` are CHR keys
/// (`chr:...`) and legacy source names; `npcs` and `supplemental` (pets and
/// summons) are keyed by CHR only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ActorSpriteCatalogue {
    schema_version: u32,
    enemies: BTreeMap<String, SpriteDesc>,
    npcs: BTreeMap<String, SpriteDesc>,
    supplemental: BTreeMap<String, SpriteDesc>,
    players: BTreeMap<String, PlayerSpriteMetadata>,
}

// ── runtime access ───────────────────────────────────────────────────────────

/// The catalogue a new world starts with (`GameData::sprites`): empty until
/// start-up loads it; unit tests read the repository catalogue.
pub(crate) fn initial() -> std::sync::Arc<ActorSpriteCatalogue> {
    #[cfg(test)]
    {
        std::sync::Arc::clone(test_catalogue_shared())
    }
    #[cfg(not(test))]
    {
        std::sync::Arc::default()
    }
}

/// The repository catalogue, loaded once for unit tests.
#[cfg(test)]
pub(crate) fn test_catalogue() -> &'static ActorSpriteCatalogue {
    test_catalogue_shared()
}

#[cfg(test)]
fn test_catalogue_shared() -> &'static std::sync::Arc<ActorSpriteCatalogue> {
    static CATALOGUE: OnceLock<std::sync::Arc<ActorSpriteCatalogue>> = OnceLock::new();
    CATALOGUE.get_or_init(|| {
        std::sync::Arc::new(
            load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
                .expect("repository actor sprite catalogue"),
        )
    })
}

/// Load actor sprites from `data/world_tables.fbs` at startup. Missing,
/// malformed, unknown-version or empty catalogues fail closed.
pub(crate) fn load(data_dir: &Path) -> Result<ActorSpriteCatalogue> {
    let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
    let raw = std::fs::read(&path)
        .with_context(|| format!("read actor sprite catalogue {}", path.display()))?;
    let catalogue = crate::world_tables_fbs::world_passability::decode_actor_sprites(&raw)
        .with_context(|| format!("decode actor sprite catalogue {}", path.display()))?;
    if catalogue.schema_version != SCHEMA_VERSION {
        bail!(
            "unsupported actor sprite catalogue schema {} in {}, expected {SCHEMA_VERSION}",
            catalogue.schema_version,
            path.display()
        );
    }
    if catalogue.enemies.is_empty() || catalogue.npcs.is_empty() || catalogue.players.is_empty() {
        bail!("actor sprite catalogue {} is incomplete", path.display());
    }
    Ok(catalogue)
}

impl ActorSpriteCatalogue {
    pub(crate) fn from_decoded(
        schema_version: u32,
        enemies: BTreeMap<String, SpriteDesc>,
        npcs: BTreeMap<String, SpriteDesc>,
        supplemental: BTreeMap<String, SpriteDesc>,
        players: BTreeMap<String, PlayerSpriteMetadata>,
    ) -> Self {
        Self {
            schema_version,
            enemies,
            npcs,
            supplemental,
            players,
        }
    }
    /// Entries of every kind (logged at startup).
    pub(crate) fn entry_count(&self) -> usize {
        self.enemies.len() + self.npcs.len() + self.supplemental.len() + self.players.len()
    }

    pub(crate) fn player_metadata(&self, variant: &str) -> PlayerSpriteMetadata {
        self.players
            .get(variant)
            .cloned()
            .unwrap_or_else(|| PlayerSpriteMetadata {
                center_y: 160.0,
                first_frame_offset_y_by_direction: Vec::new(),
                actions: Vec::new(),
            })
    }

    /// Enemy sprites keyed by stable CHR identity as well as source
    /// names/aliases.
    ///
    /// Names are presentation data and task scripts routinely instantiate
    /// one CHR under a different name. CHR therefore has priority at lookup
    /// time; aliases remain only for old snapshots that did not carry
    /// `chr_file`.
    pub(crate) fn enemies(&self) -> &BTreeMap<String, SpriteDesc> {
        &self.enemies
    }

    /// NPC sprites keyed by CHR_FILE.
    pub(crate) fn npcs(&self) -> &BTreeMap<String, SpriteDesc> {
        &self.npcs
    }

    /// Actor CHRs are shared across source categories: task enemies
    /// regularly use an animal/pet visual, and a dialogue NPC can become a
    /// combat actor. Keep those identities reusable instead of duplicating
    /// name aliases.
    pub(crate) fn supplemental(&self) -> &BTreeMap<String, SpriteDesc> {
        &self.supplemental
    }

    /// Resolve by stable CHR across actor catalogues; source name is
    /// legacy-only.
    pub(crate) fn resolve(&self, kind: &str, name: &str, chr_file: &str) -> Option<SpriteDesc> {
        let chr_key = sprite_chr_key(chr_file);
        match kind {
            "enemy" | "corpse" => self
                .enemies()
                .get(&chr_key)
                .or_else(|| self.supplemental().get(&chr_key))
                .or_else(|| self.enemies().get(name))
                .cloned(),
            // Source resource nodes are TaskObject actors, but their CHRs live in
            // the same extracted manifest as ordinary map NPCs. Keep the typed
            // interaction kind (`task`) while resolving presentation by CHR.
            "npc" | "task" => self
                .npcs()
                .get(&chr_key)
                .or_else(|| self.enemies().get(&chr_key))
                .or_else(|| self.supplemental().get(&chr_key))
                .cloned(),
            "pet" | "summon" => self
                .supplemental()
                .get(&chr_key)
                .or_else(|| self.enemies().get(&chr_key))
                .cloned(),
            _ => None,
        }
    }
}

pub(crate) fn sprite_frame_base(category: &str, id: &str) -> String {
    format!("sprite/{category}/{id}")
}

pub(crate) fn sprite_chr_key(chr_file: &str) -> String {
    format!(
        "chr:{}",
        chr_file
            .replace('\\', "/")
            .trim_start_matches('/')
            .to_lowercase()
    )
}

// ── offline build from the extracted asset manifests (test-only audit) ───────

#[cfg(test)]
pub(super) use offline_builder::{
    atlas_geometry_from_dimensions, build_from_assets, desc_from_visual,
    parse_player_sprite_metadata, sheet_identity, AtlasGeometry,
};

#[cfg(test)]
mod offline_builder {
    use super::*;
    use serde_json::{Map, Value};

pub(crate) fn build_from_assets(assets: &Path) -> Result<ActorSpriteCatalogue> {
    let supplemental = build_supplemental_sprites(assets)?;
    Ok(ActorSpriteCatalogue {
        schema_version: SCHEMA_VERSION,
        enemies: build_enemy_sprites(assets, &supplemental)?,
        npcs: build_npc_sprites(assets)?,
        supplemental,
        players: parse_player_sprite_metadata(&read_manifest(assets, "player/manifest.json")?)
            .into_iter()
            .collect(),
    })
}

fn read_manifest(assets: &Path, relative: &str) -> Result<Value> {
    let path = assets.join(relative);
    let raw = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_slice(&raw).with_context(|| format!("decode {}", path.display()))
}

fn visuals<'a>(
    root: &'a Value,
    relative: &str,
) -> Result<&'a Map<String, Value>> {
    root["visuals"]
        .as_object()
        .with_context(|| format!("{relative} has no visuals object"))
}

pub(crate) fn sheet_identity(sheet: &str) -> Option<(&str, &str)> {
    let relative = sheet.strip_prefix("/static/")?;
    let (category, file) = relative.split_once("/sheets/")?;
    if !matches!(category, "enemies" | "npcs" | "pets" | "summons") {
        return None;
    }
    let id = file.strip_suffix(".png")?;
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return None;
    }
    Some((category, id))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AtlasGeometry {
    pub(crate) sheet_width: u32,
    pub(crate) sheet_height: u32,
    pub(crate) cell_width: u32,
    pub(crate) cell_height: u32,
}

fn atlas_geometry(
    assets: &Path,
    sheet: Option<&str>,
    directions: u32,
    frames: u32,
) -> AtlasGeometry {
    let Some(relative) = sheet.and_then(|sheet| sheet.strip_prefix("/static/")) else {
        return AtlasGeometry::default();
    };
    let Ok((sheet_width, sheet_height)) = image::image_dimensions(assets.join(relative)) else {
        return AtlasGeometry::default();
    };
    atlas_geometry_from_dimensions(directions, frames, sheet_width, sheet_height)
}

pub(crate) fn atlas_geometry_from_dimensions(
    directions: u32,
    frames: u32,
    sheet_width: u32,
    sheet_height: u32,
) -> AtlasGeometry {
    if directions == 0 || frames == 0 || sheet_width % frames != 0 || sheet_height % directions != 0
    {
        return AtlasGeometry {
            sheet_width,
            sheet_height,
            ..AtlasGeometry::default()
        };
    }
    AtlasGeometry {
        sheet_width,
        sheet_height,
        cell_width: sheet_width / frames,
        cell_height: sheet_height / directions,
    }
}

fn offsets(value: &Value) -> Vec<i32> {
    value
        .as_array()
        .map(|values| {
            values
                .iter()
                .map(|value| value.as_i64().unwrap_or(0) as i32)
                .collect()
        })
        .unwrap_or_default()
}

fn desc_from(
    assets: &Path,
    o: &Value,
    category: String,
    id: String,
    default_ms: i64,
) -> SpriteDesc {
    let directions = o["directions"].as_u64().unwrap_or(1) as u32;
    let frames = o["frames_per_direction"].as_u64().unwrap_or(1) as u32;
    let atlas = atlas_geometry(assets, o["sheet"].as_str(), directions, frames);
    SpriteDesc {
        category,
        id,
        fw: o["frame_width"].as_i64().unwrap_or(0) as f32,
        fh: o["frame_height"].as_i64().unwrap_or(0) as f32,
        dirs: o["directions"].as_i64().unwrap_or(1) as i32,
        frames: o["frames_per_direction"].as_i64().unwrap_or(1) as i32,
        cx: o["center_x"].as_i64().unwrap_or(0) as f32,
        cy: o["center_y"].as_i64().unwrap_or(0) as f32,
        frame_ms: o["frame_ms"].as_i64().unwrap_or(default_ms) as i32,
        first_frame_offset_y_by_direction: offsets(&o["first_frame_offset_y_by_direction"]),
        sheet_width: atlas.sheet_width,
        sheet_height: atlas.sheet_height,
        cell_width: atlas.cell_width,
        cell_height: atlas.cell_height,
        actions: Vec::new(),
        corpse_fades: false,
    }
}

pub(crate) fn desc_from_visual(
    assets: &Path,
    visual: &Value,
    default_ms: i64,
) -> Option<SpriteDesc> {
    let idle = visual
        .get("actions")
        .and_then(|actions| actions.get("站立"))
        .unwrap_or(visual);
    let sheet = idle["sheet"].as_str()?;
    if sheet.is_empty() {
        return None;
    }
    let (category, id) = sheet_identity(sheet)?;
    let mut desc = desc_from(assets, idle, category.to_owned(), id.to_owned(), default_ms);
    desc.corpse_fades = visual["corpse_persists"].as_bool() == Some(false);
    desc.actions = visual["actions"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, action)| {
            let sheet = action["sheet"].as_str()?;
            let (category, id) = sheet_identity(sheet)?;
            let directions = action["directions"].as_u64().unwrap_or(desc.dirs as u64) as u32;
            let frames = action["frames_per_direction"]
                .as_u64()
                .unwrap_or(desc.frames as u64) as u32;
            let atlas = atlas_geometry(assets, Some(sheet), directions, frames);
            (!sheet.is_empty()).then(|| SpriteActionDesc {
                name: name.clone(),
                category: category.to_owned(),
                id: id.to_owned(),
                fw: action["frame_width"].as_i64().unwrap_or(desc.fw as i64) as f32,
                fh: action["frame_height"].as_i64().unwrap_or(desc.fh as i64) as f32,
                dirs: action["directions"]
                    .as_i64()
                    .unwrap_or(i64::from(desc.dirs)) as i32,
                frames: action["frames_per_direction"]
                    .as_i64()
                    .unwrap_or(i64::from(desc.frames)) as i32,
                cx: action["center_x"].as_i64().unwrap_or(desc.cx as i64) as f32,
                cy: action["center_y"].as_i64().unwrap_or(desc.cy as i64) as f32,
                frame_ms: action["frame_ms"]
                    .as_i64()
                    .unwrap_or(i64::from(desc.frame_ms)) as i32,
                first_frame_offset_y_by_direction: offsets(
                    &action["first_frame_offset_y_by_direction"],
                ),
                sheet_width: atlas.sheet_width,
                sheet_height: atlas.sheet_height,
                cell_width: atlas.cell_width,
                cell_height: atlas.cell_height,
            })
        })
        .collect();
    Some(desc)
}

pub(crate) fn parse_player_sprite_metadata(
    root: &Value,
) -> BTreeMap<String, PlayerSpriteMetadata> {
    let mut result = BTreeMap::new();
    let Some(variants) = root["variants"].as_object() else {
        return result;
    };
    for (name, value) in variants {
        let idle_layer = &value["actions"]["站立"]["layers"]["clothes"];
        let frames_per_direction =
            idle_layer["frames_per_direction"].as_u64().unwrap_or(0) as usize;
        let Some(frames) = idle_layer["frames"].as_array() else {
            continue;
        };
        if frames_per_direction == 0 {
            continue;
        }
        let offsets = (0..8)
            .filter_map(|direction| frames.get(direction * frames_per_direction))
            .map(|frame| {
                frame
                    .get(3)
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32
            })
            .collect::<Vec<_>>();
        let actions = value["actions"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(action_name, action)| {
                let layer = &action["layers"]["clothes"];
                let frames = action["frames_per_direction"]
                    .as_i64()
                    .or_else(|| layer["frames_per_direction"].as_i64())?;
                let frame_ms = action["frame_ms"]
                    .as_i64()
                    .or_else(|| layer["frame_ms"].as_i64())
                    .unwrap_or(80);
                Some((action_name.clone(), frames as i32, frame_ms as i32))
            })
            .collect();
        result.insert(
            name.clone(),
            PlayerSpriteMetadata {
                center_y: idle_layer["center_y"].as_i64().unwrap_or(160) as f32,
                first_frame_offset_y_by_direction: offsets,
                actions,
            },
        );
    }
    result
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChrAliasCatalogue {
    version: u32,
    aliases: BTreeMap<String, ChrAlias>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChrAlias {
    target_chr_file: String,
    evidence: String,
}

/// Optional evidence-backed CHR aliases; a present but invalid file fails.
///
/// A target is looked up in `sprites` first, then in `shared` — the original
/// client resolves a CHR's images by name, so an enemy CHR may legitimately
/// declare exactly the images of a pet CHR (剧毒蜂 → /char/动物/054.chr).
fn apply_chr_aliases(
    sprites: &mut BTreeMap<String, SpriteDesc>,
    shared: &BTreeMap<String, SpriteDesc>,
    path: &Path,
    catalogue_name: &str,
) -> Result<()> {
    let Ok(txt) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    let catalogue: ChrAliasCatalogue = serde_json::from_str(&txt)
        .with_context(|| format!("invalid {catalogue_name} CHR alias catalogue"))?;
    if catalogue.version != 1 {
        bail!(
            "unsupported {catalogue_name} CHR alias catalogue version {}",
            catalogue.version
        );
    }
    for (source_chr_file, alias) in catalogue.aliases {
        if alias.evidence.trim().is_empty() {
            tracing::warn!(source_chr_file, catalogue_name, "CHR alias lacks source evidence");
            continue;
        }
        let target_key = sprite_chr_key(&alias.target_chr_file);
        let Some(desc) = sprites.get(&target_key).or_else(|| shared.get(&target_key)).cloned() else {
            tracing::warn!(
                source_chr_file,
                target_chr_file = alias.target_chr_file,
                catalogue_name,
                "CHR alias target is not present in the visual manifest"
            );
            continue;
        };
        sprites.insert(sprite_chr_key(&source_chr_file), desc);
    }
    Ok(())
}

fn build_enemy_sprites(
    assets: &Path,
    supplemental: &BTreeMap<String, SpriteDesc>,
) -> Result<BTreeMap<String, SpriteDesc>> {
    let relative = "enemies/manifest.json";
    let root = read_manifest(assets, relative)?;
    let mut m = BTreeMap::new();
    for vv in visuals(&root, relative)?.values() {
        let Some(desc) = desc_from_visual(assets, vv, 120) else {
            continue;
        };
        if let Some(chr_file) = vv["chr_file"].as_str() {
            if !chr_file.is_empty() {
                m.entry(sprite_chr_key(chr_file))
                    .or_insert_with(|| desc.clone());
            }
        }
        let mut names = vec![vv["character_name"].as_str().unwrap_or("").to_string()];
        if let Some(arr) = vv["names"].as_array() {
            names.extend(arr.iter().filter_map(|n| n.as_str().map(str::to_string)));
        }
        for n in names {
            if !n.is_empty() {
                m.entry(n).or_insert_with(|| desc.clone());
            }
        }
    }
    apply_chr_aliases(&mut m, supplemental, &assets.join("enemies/chr_aliases.json"), "enemy")?;
    Ok(m)
}

fn build_npc_sprites(assets: &Path) -> Result<BTreeMap<String, SpriteDesc>> {
    let relative = "npcs/manifest.json";
    let root = read_manifest(assets, relative)?;
    let mut m = BTreeMap::new();
    for vv in visuals(&root, relative)?.values() {
        let chr = vv["chr_file"].as_str().unwrap_or("");
        let Some(desc) = desc_from_visual(assets, vv, 160) else {
            continue;
        };
        if chr.is_empty() {
            continue;
        }
        m.insert(sprite_chr_key(chr), desc);
    }
    apply_chr_aliases(&mut m, &BTreeMap::new(), &assets.join("npcs/chr_aliases.json"), "npc")?;
    Ok(m)
}

fn build_supplemental_sprites(assets: &Path) -> Result<BTreeMap<String, SpriteDesc>> {
    let mut sprites = BTreeMap::new();
    for relative in ["pets/manifest.json", "summons/manifest.json"] {
        let root = read_manifest(assets, relative)?;
        for visual in visuals(&root, relative)?.values() {
            let chr_file = visual["chr_file"].as_str().unwrap_or("");
            if let Some(desc) =
                desc_from_visual(assets, visual, 120).filter(|_| !chr_file.is_empty())
            {
                sprites.entry(sprite_chr_key(chr_file)).or_insert(desc);
            }
        }
    }
    Ok(sprites)
}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
    }

    #[test]
    fn generated_catalogue_matches_assets() {
        // Arrange
        let Some(assets) = crate::map_transport::test_assets::optional_assets() else {
            return;
        };
        let root = repo_root();

        // Act
        let rebuilt = build_from_assets(&assets).expect("build from assets");
        let checked_in = load(&root.join("data")).expect("checked-in catalogue");

        // Assert
        assert!(
            rebuilt == checked_in,
            "data/{CATALOGUE_RELATIVE_PATH} is stale; regenerate it with \
             `cargo run --release -p xlqy3-server --example export_actor_sprites`"
        );
    }

    #[test]
    fn unknown_schema_version_fails_closed() {
        use xlqy3_shared::world_tables_fb as fb;
        // Arrange
        let dir = std::env::temp_dir().join(format!("xlqy-sprites-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let empty = b.create_string("");
        let strings = Some(b.create_vector(&[empty]));
        let actor_sprites = Some(fb::ActorSpriteCatalogueTable::create(
            &mut b,
            &fb::ActorSpriteCatalogueTableArgs {
                schema_version: SCHEMA_VERSION + 1,
                ..Default::default()
            },
        ));
        let wt = fb::WorldTables::create(
            &mut b,
            &fb::WorldTablesArgs {
                schema_version: fb::WORLD_TABLES_SCHEMA_VERSION,
                strings,
                actor_sprites,
                ..Default::default()
            },
        );
        b.finish(wt, Some("XWT1"));
        std::fs::write(dir.join("world_tables.fbs"), b.finished_data()).unwrap();

        // Act
        let error = load(&dir).unwrap_err();

        // Assert
        assert!(format!("{error:#}").contains("unsupported actor sprite catalogue schema"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_catalogue_fails_closed() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("xlqy-sprites-{}", uuid::Uuid::new_v4()));

        // Act
        let error = load(&dir).unwrap_err();

        // Assert
        assert!(format!("{error:#}").contains("read actor sprite catalogue"));
    }
}
