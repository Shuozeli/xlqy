//! Offline-only converter from extracted map JSON to production FlatBuffers.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

use xlqy_map_compiler::audit;
mod animation;
mod enrich;
mod npc_names;
mod obstacles;

#[derive(Deserialize)]
struct Manifest {
    maps: Vec<ManifestMap>,
}

#[derive(Deserialize)]
struct ManifestMap {
    id: String,
    name: String,
    width_px: u32,
    height_px: u32,
    tile_cols: u32,
    tile_rows: u32,
}

#[derive(Default, Deserialize)]
struct Scene {
    #[serde(default)]
    tiles: Vec<Vec<Option<String>>>,
    #[serde(default)]
    ground_objects: Vec<SourceObject>,
    #[serde(default)]
    objects: Vec<SourceObject>,
}

#[derive(Default, Deserialize)]
struct SourceObject {
    #[serde(default)]
    sprite: Option<String>,
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    #[serde(default)]
    x1: i32,
    #[serde(default)]
    y1: i32,
    #[serde(default)]
    x2: i32,
    #[serde(default)]
    y2: i32,
    #[serde(default)]
    quad: Vec<[i32; 2]>,
    #[serde(default)]
    frame_count: u16,
    #[serde(default)]
    frame_interval: i32,
}

fn leaf_tile_name(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or("")
        .strip_suffix(".png")
        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(""))
}

fn source_tile_directory(path: &str) -> Result<String> {
    let components: Vec<_> = path
        .split('/')
        .filter(|component| !component.is_empty())
        .collect();
    let marker = components
        .iter()
        .position(|component| *component == "tile")
        .with_context(|| format!("tile path has no tile directory marker: {path}"))?;
    if marker + 2 >= components.len() {
        bail!("tile path has no source directory and file name: {path}");
    }
    let directory = &components[marker + 1..components.len() - 1];
    if directory.is_empty()
        || directory
            .iter()
            .any(|component| matches!(*component, "." | ".."))
    {
        bail!("tile path has no safe source directory: {path}");
    }
    Ok(directory.join("/"))
}

fn inferred_tile_base(info: &ManifestMap, scene: &Scene) -> Result<String> {
    let mut directories = BTreeSet::new();
    for path in scene.tiles.iter().flatten().flatten() {
        directories.insert(source_tile_directory(path).with_context(|| {
            format!("infer tile directory for map {} ({})", info.name, info.id)
        })?);
    }
    if directories.is_empty() {
        bail!(
            "map {} ({}) has no source tile directory",
            info.name,
            info.id
        );
    }
    if directories.len() != 1 {
        bail!(
            "map {} ({}) uses multiple source tile directories that one tile_base cannot represent: {}",
            info.name,
            info.id,
            directories.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    let directory = directories
        .into_iter()
        .next()
        .expect("non-empty directory set checked above");
    Ok(format!("assets/tiles/{directory}"))
}

fn intern(value: &str, names: &mut Vec<String>, indices: &mut HashMap<String, u32>) -> u32 {
    if let Some(index) = indices.get(value) {
        return *index;
    }
    let index = names.len() as u32;
    names.push(value.to_owned());
    indices.insert(value.to_owned(), index);
    index
}

fn encode_objects<'a>(
    builder: &mut flatbuffers::FlatBufferBuilder<'a>,
    objects: &[SourceObject],
    sprite_indices: &HashMap<String, u32>,
) -> flatbuffers::WIPOffset<
    flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::MapSceneObject<'a>>>,
> {
    let offsets: Vec<_> = objects
        .iter()
        .filter_map(|object| {
            let sprite_index = *sprite_indices.get(object.sprite.as_deref()?)?;
            let quad: Vec<_> = object
                .quad
                .iter()
                .map(|point| p::MapCoord::new(point[0], point[1]))
                .collect();
            let quad = builder.create_vector(&quad);
            Some(p::MapSceneObject::create(
                builder,
                &p::MapSceneObjectArgs {
                    sprite_index,
                    x: object.x,
                    y: object.y,
                    x1: object.x1,
                    y1: object.y1,
                    x2: object.x2,
                    y2: object.y2,
                    quad: Some(quad),
                    frame_count: object.frame_count,
                    frame_interval: object.frame_interval,
                },
            ))
        })
        .collect();
    builder.create_vector(&offsets)
}

fn encode_map(info: &ManifestMap, scene: &Scene) -> Result<Vec<u8>> {
    let tile_base = inferred_tile_base(info, scene)?;
    let mut tile_names = Vec::new();
    let mut tile_dictionary = HashMap::new();
    let expected_cells = info.tile_cols.saturating_mul(info.tile_rows) as usize;
    let mut tile_indices = Vec::with_capacity(expected_cells);
    for row in &scene.tiles {
        for tile in row {
            let encoded = tile
                .as_deref()
                .map(leaf_tile_name)
                .filter(|name| !name.is_empty())
                .map(|name| intern(name, &mut tile_names, &mut tile_dictionary) + 1)
                .and_then(|index| u16::try_from(index).ok())
                .unwrap_or(0);
            tile_indices.push(encoded);
        }
    }
    tile_indices.resize(expected_cells, 0);
    tile_indices.truncate(expected_cells);

    let mut sprite_names = Vec::new();
    let mut sprite_dictionary = HashMap::new();
    for object in scene.ground_objects.iter().chain(&scene.objects) {
        if let Some(sprite) = object.sprite.as_deref().filter(|sprite| !sprite.is_empty()) {
            intern(sprite, &mut sprite_names, &mut sprite_dictionary);
        }
    }

    let mut builder = flatbuffers::FlatBufferBuilder::with_capacity(256 * 1024);
    let map = builder.create_string(&info.name);
    let image = builder.create_string(&format!("assets/maps/{}.jpg", info.id));
    let tile_base = builder.create_string(&tile_base);
    let tile_name_offsets: Vec<_> = tile_names
        .iter()
        .map(|value| builder.create_string(value))
        .collect();
    let tile_names = builder.create_vector(&tile_name_offsets);
    let tile_indices = builder.create_vector(&tile_indices);
    let sprite_name_offsets: Vec<_> = sprite_names
        .iter()
        .map(|value| builder.create_string(value))
        .collect();
    let sprite_names = builder.create_vector(&sprite_name_offsets);
    let ground_objects = encode_objects(&mut builder, &scene.ground_objects, &sprite_dictionary);
    let scene_objects = encode_objects(&mut builder, &scene.objects, &sprite_dictionary);
    let resource = p::S2cMapResource::create(
        &mut builder,
        &p::S2cMapResourceArgs {
            map: Some(map),
            image: Some(image),
            tile_base: Some(tile_base),
            world_width: info.width_px,
            world_height: info.height_px,
            tile_columns: info.tile_cols,
            tile_rows: info.tile_rows,
            cell_width: if info.tile_cols == 0 {
                128.0
            } else {
                info.width_px as f32 / info.tile_cols as f32
            },
            cell_height: if info.tile_rows == 0 {
                64.0
            } else {
                info.height_px as f32 / info.tile_rows as f32
            },
            tile_names: Some(tile_names),
            tile_indices: Some(tile_indices),
            sprite_names: Some(sprite_names),
            ground_objects: Some(ground_objects),
            scene_objects: Some(scene_objects),
            blocked: None,
            npc_placements: None,
            // `--embed-obstacles` adds the static grid in a later pass.
            obstacle_columns: 0,
            obstacle_rows: 0,
            obstacle_classes: None,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cMapResource,
            msg: Some(resource.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    Ok(builder.finished_data().to_vec())
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let first = args
        .next()
        .map(std::path::PathBuf::from)
        .context(
            "usage: xlqy-map-compiler <source-directory> | --audit-images <assets-directory> | --enrich-npcs <assets-directory> <by-map.json> | --sync-npc-names <assets-directory> <by-map.json> | --enrich-quest-targets <assets-directory> <by-map.json> <quest_target_spawns.json> | --enrich-animation <assets-directory> <animation-source.json> | --rewrite-tile-base <map.fbs> <assets/tiles/path> | --embed-obstacles <assets-directory> <data/maps/obstacles>",
        )?;
    if first == std::path::Path::new("--audit-images") {
        let assets = args
            .next()
            .map(std::path::PathBuf::from)
            .context("usage: xlqy-map-compiler --audit-images <assets-directory>")?;
        if args.next().is_some() {
            bail!("usage: xlqy-map-compiler --audit-images <assets-directory>");
        }
        let report = audit::run(&assets)?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        if !report.passed() {
            bail!("map image audit failed; see offline report");
        }
        return Ok(());
    }
    if first == std::path::Path::new("--enrich-npcs") {
        let assets = args
            .next()
            .map(std::path::PathBuf::from)
            .context("usage: xlqy-map-compiler --enrich-npcs <assets-directory> <by-map.json>")?;
        let declarations = args
            .next()
            .map(std::path::PathBuf::from)
            .context("usage: xlqy-map-compiler --enrich-npcs <assets-directory> <by-map.json>")?;
        if args.next().is_some() {
            bail!("usage: xlqy-map-compiler --enrich-npcs <assets-directory> <by-map.json>");
        }
        return enrich::run(&assets, &declarations);
    }
    if first == std::path::Path::new("--sync-npc-names") {
        let usage = "usage: xlqy-map-compiler --sync-npc-names <assets-directory> <by-map.json>";
        let assets = args.next().map(std::path::PathBuf::from).context(usage)?;
        let by_map = args.next().map(std::path::PathBuf::from).context(usage)?;
        if args.next().is_some() {
            bail!(usage);
        }
        return npc_names::run(&assets, &by_map);
    }
    if first == std::path::Path::new("--enrich-quest-targets") {
        let usage = "usage: xlqy-map-compiler --enrich-quest-targets <assets-directory> <by-map.json> <quest_target_spawns.json>";
        let assets = args.next().map(std::path::PathBuf::from).context(usage)?;
        let by_map = args.next().map(std::path::PathBuf::from).context(usage)?;
        let overlay = args.next().map(std::path::PathBuf::from).context(usage)?;
        if args.next().is_some() {
            bail!(usage);
        }
        return enrich::run_quest_targets(&assets, &by_map, &overlay);
    }
    if first == std::path::Path::new("--enrich-animation") {
        let usage = "usage: xlqy-map-compiler --enrich-animation <assets-directory> <animation-source.json>";
        let assets = args.next().map(std::path::PathBuf::from).context(usage)?;
        let declaration = args.next().map(std::path::PathBuf::from).context(usage)?;
        if args.next().is_some() {
            bail!(usage);
        }
        return animation::run(&assets, &declaration);
    }
    if first == std::path::Path::new("--embed-obstacles") {
        let usage =
            "usage: xlqy-map-compiler --embed-obstacles <assets-directory> <data/maps/obstacles>";
        let assets = args.next().map(std::path::PathBuf::from).context(usage)?;
        let obstacles = args.next().map(std::path::PathBuf::from).context(usage)?;
        if args.next().is_some() {
            bail!(usage);
        }
        return obstacles::run(&assets, &obstacles);
    }
    if first == std::path::Path::new("--rewrite-tile-base") {
        let map = args.next().map(std::path::PathBuf::from).context(
            "usage: xlqy-map-compiler --rewrite-tile-base <map.fbs> <assets/tiles/path>",
        )?;
        let tile_base = args
            .next()
            .and_then(|value| value.into_string().ok())
            .context(
                "usage: xlqy-map-compiler --rewrite-tile-base <map.fbs> <assets/tiles/path>",
            )?;
        if args.next().is_some() {
            bail!("usage: xlqy-map-compiler --rewrite-tile-base <map.fbs> <assets/tiles/path>");
        }
        return enrich::rewrite_tile_base(&map, &tile_base);
    }
    let assets = first;
    if args.next().is_some() {
        bail!("usage: xlqy-map-compiler <assets-directory>");
    }

    let manifest_path = assets.join("manifest.json");
    let manifest: Manifest = serde_json::from_slice(
        &std::fs::read(&manifest_path)
            .with_context(|| format!("read {}", manifest_path.display()))?,
    )
    .with_context(|| format!("decode {}", manifest_path.display()))?;
    let maps_dir = assets.join("maps");
    for (index, info) in manifest.maps.iter().enumerate() {
        let source = maps_dir.join(format!("{}.json", info.id));
        let scene: Scene = serde_json::from_slice(
            &std::fs::read(&source).with_context(|| format!("read {}", source.display()))?,
        )
        .with_context(|| format!("decode {}", source.display()))?;
        let frame = encode_map(info, &scene)?;
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame)
            .with_context(|| format!("verify compiled map {}", info.name))?;
        let destination = maps_dir.join(format!("{}.fbs", info.id));
        let temporary = maps_dir.join(format!("{}.fbs.tmp", info.id));
        std::fs::write(&temporary, frame)
            .with_context(|| format!("write {}", temporary.display()))?;
        std::fs::rename(&temporary, &destination)
            .with_context(|| format!("publish {}", destination.display()))?;
        println!("[{}/{}] {}", index + 1, manifest.maps.len(), info.name);
    }
    println!("compiled {} map resources", manifest.maps.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(name: &str) -> ManifestMap {
        ManifestMap {
            id: "test-map".to_owned(),
            name: name.to_owned(),
            width_px: 128,
            height_px: 64,
            tile_cols: 1,
            tile_rows: 1,
        }
    }

    fn scene(paths: &[&str]) -> Scene {
        Scene {
            tiles: vec![paths.iter().map(|path| Some((*path).to_owned())).collect()],
            ..Scene::default()
        }
    }

    #[test]
    fn tile_base_uses_authoritative_source_directory_not_map_name() {
        let source = scene(&["png/source/tile/情缘岛/0007_f006.png"]);
        assert_eq!(
            inferred_tile_base(&map("桃花岛"), &source).unwrap(),
            "assets/tiles/情缘岛"
        );
    }

    #[test]
    fn tile_base_keeps_native_map_directory() {
        let source = scene(&["/png/source/tile/杭州城/0006_f000.png"]);
        assert_eq!(
            inferred_tile_base(&map("杭州城"), &source).unwrap(),
            "assets/tiles/杭州城"
        );
    }

    #[test]
    fn mixed_tile_directories_fail_closed() {
        let source = scene(&[
            "png/source/tile/情缘岛/0007_f006.png",
            "png/source/tile/桃花岛/0007_f006.png",
        ]);
        let error = inferred_tile_base(&map("桃花岛"), &source).unwrap_err();
        assert!(error
            .to_string()
            .contains("multiple source tile directories"));
    }
}
