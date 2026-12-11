//! Add source map-object animation (frame count + `.obj` 间隔) to compiled maps.
//!
//! The original client loads every `.obj` row into one `KmObjList`
//! (`blade2/src/KmObjList.cpp` `Load`), and `KmObjList::Activate` advances
//! every object whose `.img` has more than one frame through
//! `KmObj::NextFrame`. The previous export kept only `_f000.png`, so fire,
//! light, water and swaying-tree objects were frozen. The offline declaration
//! is produced by `tools/map_object_animation_source.py` from the original BIG
//! archives; production resources stay size-prefixed FlatBuffers.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    path::{Path, PathBuf},
};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

use crate::enrich::{self, MapAnimation, ObjectAnimation};

const FORMAT: &str = "xlqy-map-object-animation-source";
const VERSION: u32 = 1;
/// `blade2/src/KmObj.h` `STATE_TILE`; `KmObjList::Load` clamps larger values.
const STATE_TILE: i32 = 101;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Source {
    format: String,
    schema_version: u32,
    #[allow(dead_code)]
    archives: Vec<serde_json::Value>,
    images: BTreeMap<String, u16>,
    /// Sprites whose shipped frame 0 is not the source decode; kept static.
    static_sprites: Vec<String>,
    maps: BTreeMap<String, SourceMap>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceMap {
    #[allow(dead_code)]
    source: String,
    /// Rows of the `.obj` copy the original client loads.
    objects: Vec<SourceRow>,
    /// Rows only lower-priority archive copies declare.
    shadowed_objects: Vec<SourceRow>,
}

/// `[sprite, X, Y, 类型, 间隔]` in `.obj` section order.
type SourceRow = (String, i32, i32, i32, i32);

impl Source {
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self> {
        let source: Self = serde_json::from_slice(bytes).context("decode animation source")?;
        if source.format != FORMAT || source.schema_version != VERSION {
            bail!(
                "unsupported animation source {} v{}",
                source.format,
                source.schema_version
            );
        }
        Ok(source)
    }
}

/// Frame `n` of an exported `_f000.png` sprite path.
pub(crate) fn frame_path(sprite: &str, frame: u16) -> Option<String> {
    let stem = sprite.strip_suffix("_f000.png")?;
    Some(format!("{stem}_f{frame:03}.png"))
}

/// Same layout rules as the client's `static_image_url`.
fn asset_file(assets: &Path, sprite: &str) -> PathBuf {
    let relative = sprite.trim_start_matches('/');
    if let Some(image) = relative.strip_prefix("png/source/image/") {
        assets.join("img").join(image)
    } else if let Some(tile) = relative.strip_prefix("png/source/tile/") {
        assets.join("tiles").join(tile)
    } else if let Some(asset) = relative.strip_prefix("assets/") {
        assets.join(asset)
    } else {
        assets.join(relative)
    }
}

type ObjectKey = (bool, String, i32, i32);
type Rows = HashMap<ObjectKey, VecDeque<i32>>;

fn source_rows(objects: &[SourceRow]) -> Rows {
    let mut rows: Rows = HashMap::new();
    for (sprite, x, y, state, interval) in objects {
        let ground = *state >= STATE_TILE;
        rows.entry((ground, sprite.clone(), *x, *y))
            .or_default()
            .push_back(*interval);
    }
    rows
}

/// Per-map matcher from typed objects back to their `.obj` rows.
struct Resolver<'a> {
    map: &'a str,
    source: &'a Source,
    rows: Rows,
    shadowed: Rows,
    frame_exists: &'a dyn Fn(&str) -> bool,
    errors: Vec<String>,
    shadow_hits: usize,
}

impl Resolver<'_> {
    /// Every object must match one unused `.obj` row with the same layer,
    /// sprite and anchor; anything else fails closed. Rows only a shadowed
    /// (lower-priority) archive copy declares are accepted but counted.
    fn layer(
        &mut self,
        ground: bool,
        objects: Option<
            flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<p::MapSceneObject<'_>>>,
        >,
        sprites: &[&str],
    ) -> Vec<ObjectAnimation> {
        let label = if ground { "ground" } else { "scene" };
        let mut result = Vec::new();
        for (index, object) in objects
            .into_iter()
            .flat_map(|values| values.iter())
            .enumerate()
        {
            let at = format!("{} {label}[{index}]", self.map);
            let animation = sprites
                .get(object.sprite_index() as usize)
                .ok_or_else(|| format!("{at}: sprite index out of range"))
                .and_then(|sprite| self.object(ground, sprite, object.x(), object.y(), &at));
            result.push(animation.unwrap_or_else(|error| {
                self.errors.push(error);
                (0, 0)
            }));
        }
        result
    }

    fn object(
        &mut self,
        ground: bool,
        sprite: &str,
        x: i32,
        y: i32,
        at: &str,
    ) -> std::result::Result<ObjectAnimation, String> {
        let key = (ground, sprite.to_owned(), x, y);
        let interval = match self.rows.get_mut(&key).and_then(VecDeque::pop_front) {
            Some(interval) => interval,
            None => {
                let interval = self
                    .shadowed
                    .get_mut(&key)
                    .and_then(VecDeque::pop_front)
                    .ok_or_else(|| format!("{at}: no source .obj row for {sprite} at {x},{y}"))?;
                self.shadow_hits += 1;
                interval
            }
        };
        if self
            .source
            .static_sprites
            .iter()
            .any(|value| value == sprite)
        {
            return Ok((1, interval));
        }
        let frames = *self
            .source
            .images
            .get(sprite)
            .ok_or_else(|| format!("{at}: no source .img header for {sprite}"))?;
        if frames > 1 {
            let missing = (0..frames)
                .filter(|frame| {
                    frame_path(sprite, *frame).is_none_or(|path| !(self.frame_exists)(&path))
                })
                .count();
            if missing > 0 {
                return Err(format!(
                    "{at}: {sprite} declares {frames} frames; {missing} exported frame files missing"
                ));
            }
        }
        Ok((frames, interval))
    }
}

/// Resolve one typed map. Returns its name, animation and how many objects
/// matched only a shadowed `.obj` copy.
pub(crate) fn map_animation(
    bytes: &[u8],
    source: &Source,
    frame_exists: &dyn Fn(&str) -> bool,
) -> Result<(String, MapAnimation, usize)> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(bytes)?;
    let map = wrapper
        .msg_as_s2c_map_resource()
        .context("frame is not S2cMapResource")?;
    let name = map
        .map()
        .filter(|name| !name.is_empty())
        .context("typed map has no name")?;
    let declaration = source
        .maps
        .get(name)
        .with_context(|| format!("no source .obj declaration for map {name}"))?;
    let sprites = map
        .sprite_names()
        .map(|values| values.iter().collect::<Vec<_>>())
        .unwrap_or_default();
    let mut resolver = Resolver {
        map: name,
        source,
        rows: source_rows(&declaration.objects),
        shadowed: source_rows(&declaration.shadowed_objects),
        frame_exists,
        errors: Vec::new(),
        shadow_hits: 0,
    };
    let ground = resolver.layer(true, map.ground_objects(), &sprites);
    let scene = resolver.layer(false, map.scene_objects(), &sprites);
    if !resolver.errors.is_empty() {
        bail!(
            "{} animation errors:\n{}",
            resolver.errors.len(),
            resolver.errors.join("\n")
        );
    }
    Ok((
        name.to_owned(),
        MapAnimation { ground, scene },
        resolver.shadow_hits,
    ))
}

pub(super) fn run(assets: &Path, declaration: &Path) -> Result<()> {
    let source = Source::decode(
        &std::fs::read(declaration).with_context(|| format!("read {}", declaration.display()))?,
    )?;
    let frame_exists = |sprite: &str| asset_file(assets, sprite).is_file();
    let maps = assets.join("maps");
    let mut paths = std::fs::read_dir(&maps)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("fbs"))
        .collect::<Vec<_>>();
    paths.sort();
    // Resolve every map before publishing any of them, so one bad map never
    // leaves a partially enriched catalogue behind.
    let mut planned = Vec::with_capacity(paths.len());
    let mut failures = Vec::new();
    for path in &paths {
        let bytes = std::fs::read(path)?;
        let (name, animation, shadow_hits) = match map_animation(&bytes, &source, &frame_exists) {
            Ok(resolved) => resolved,
            Err(error) => {
                failures.push(format!("{}: {error:#}", path.display()));
                continue;
            }
        };
        let frame = enrich::rewrite(&bytes, None, None, Some(&animation))?;
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame)
            .with_context(|| format!("verify animated map '{name}'"))?;
        let animated = animation
            .ground
            .iter()
            .chain(&animation.scene)
            .filter(|(frames, _)| *frames > 1)
            .count();
        if shadow_hits > 0 {
            println!("{name}: {shadow_hits} objects exist only in a shadowed .obj copy");
        }
        planned.push((path.clone(), name, frame, animated));
    }
    if !failures.is_empty() {
        bail!("{} maps failed:\n{}", failures.len(), failures.join("\n"));
    }
    for (path, name, frame, animated) in planned {
        let temporary = path.with_extension("fbs.tmp");
        std::fs::write(&temporary, frame)?;
        std::fs::rename(temporary, &path)?;
        println!("{name}: {animated} animated objects");
    }
    println!("animated {} typed map resources", paths.len());
    Ok(())
}

#[cfg(test)]
#[path = "animation_tests.rs"]
mod tests;
