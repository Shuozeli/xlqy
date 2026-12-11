//! Add complete typed NPC placement declarations to already compiled maps.
//!
//! This mode intentionally preserves terrain and scene data from the verified
//! production FlatBuffers frames. JSON is an offline declaration input only;
//! the rewritten production resources remain size-prefixed FlatBuffers.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::{collections::HashMap, path::Path};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Placement {
    pub(crate) name: String,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) behavior: u8,
}

fn strings<'a>(
    builder: &mut flatbuffers::FlatBufferBuilder<'a>,
    values: impl Iterator<Item = &'a str>,
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>> {
    let values = values
        .map(|value| builder.create_string(value))
        .collect::<Vec<_>>();
    builder.create_vector(&values)
}

/// Source animation for one map object: (`TmImgHead.Frames`, `.obj` 间隔).
pub(crate) type ObjectAnimation = (u16, i32);

/// Replacement animation for both object layers, in typed-frame order.
#[derive(Debug)]
pub(crate) struct MapAnimation {
    pub ground: Vec<ObjectAnimation>,
    pub scene: Vec<ObjectAnimation>,
}

fn objects<'a>(
    builder: &mut flatbuffers::FlatBufferBuilder<'a>,
    values: Option<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::MapSceneObject<'a>>>>,
    animation: Option<&[ObjectAnimation]>,
) -> flatbuffers::WIPOffset<
    flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::MapSceneObject<'a>>>,
> {
    let values = values
        .map(|values| {
            values
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    let (frame_count, frame_interval) = animation
                        .and_then(|values| values.get(index).copied())
                        .unwrap_or((value.frame_count(), value.frame_interval()));
                    let quad = value.quad().map(|points| {
                        let points = points.iter().collect::<Vec<_>>();
                        builder.create_vector(&points)
                    });
                    p::MapSceneObject::create(
                        builder,
                        &p::MapSceneObjectArgs {
                            sprite_index: value.sprite_index(),
                            x: value.x(),
                            y: value.y(),
                            x1: value.x1(),
                            y1: value.y1(),
                            x2: value.x2(),
                            y2: value.y2(),
                            quad,
                            frame_count,
                            frame_interval,
                        },
                    )
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    builder.create_vector(&values)
}

pub(crate) fn rewrite(
    bytes: &[u8],
    declarations: Option<&[Placement]>,
    replacement_tile_base: Option<&str>,
    animation: Option<&MapAnimation>,
) -> Result<Vec<u8>> {
    rewrite_with_obstacles(bytes, declarations, replacement_tile_base, animation, None)
}

/// [`rewrite`] that also replaces the packed static obstacle grid; `None`
/// keeps the frame's current grid.
pub(crate) fn rewrite_with_obstacles(
    bytes: &[u8],
    declarations: Option<&[Placement]>,
    replacement_tile_base: Option<&str>,
    animation: Option<&MapAnimation>,
    obstacles: Option<&crate::obstacles::PackedObstacles>,
) -> Result<Vec<u8>> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(bytes)?;
    let old = wrapper
        .msg_as_s2c_map_resource()
        .context("frame is not S2cMapResource")?;
    let placements = declarations
        .map(|values| values.to_vec())
        .unwrap_or_else(|| {
            old.npc_placements()
                .into_iter()
                .flat_map(|values| values.iter())
                .map(|placement| Placement {
                    name: placement.name().unwrap_or("").to_owned(),
                    x: placement.x(),
                    y: placement.y(),
                    behavior: placement.behavior().0,
                })
                .collect()
        });
    let mut builder = flatbuffers::FlatBufferBuilder::with_capacity(bytes.len() + 16_384);

    let map = builder.create_string(old.map().unwrap_or(""));
    let image = builder.create_string(old.image().unwrap_or(""));
    let tile_base = builder
        .create_string(replacement_tile_base.unwrap_or_else(|| old.tile_base().unwrap_or("")));
    let tile_names = strings(
        &mut builder,
        old.tile_names()
            .into_iter()
            .flat_map(|values| values.iter()),
    );
    let tile_indices = builder.create_vector(
        &old.tile_indices()
            .map(|values| values.iter().collect::<Vec<_>>())
            .unwrap_or_default(),
    );
    let sprite_names = strings(
        &mut builder,
        old.sprite_names()
            .into_iter()
            .flat_map(|values| values.iter()),
    );
    let ground_objects = objects(
        &mut builder,
        old.ground_objects(),
        animation.map(|value| value.ground.as_slice()),
    );
    let scene_objects = objects(
        &mut builder,
        old.scene_objects(),
        animation.map(|value| value.scene.as_slice()),
    );
    let blocked = old.blocked().map(|values| {
        let values = values.iter().collect::<Vec<_>>();
        builder.create_vector(&values)
    });
    let npc_placements = placements
        .iter()
        .map(|placement| {
            let name = builder.create_string(placement.name.trim());
            let behavior = match placement.behavior {
                0 => p::MapNpcBehavior::Friendly,
                1 => p::MapNpcBehavior::PassiveEnemy,
                2 => p::MapNpcBehavior::ActiveEnemy,
                value => bail!("unsupported source NPC behavior {value}"),
            };
            Ok(p::MapNpcPlacement::create(
                &mut builder,
                &p::MapNpcPlacementArgs {
                    name: Some(name),
                    x: placement.x,
                    y: placement.y,
                    behavior,
                },
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let npc_placements = builder.create_vector(&npc_placements);
    let (obstacle_columns, obstacle_rows, obstacle_classes) = match obstacles {
        Some(grid) => (
            grid.columns,
            grid.rows,
            Some(builder.create_vector(&grid.classes)),
        ),
        None => (
            old.obstacle_columns(),
            old.obstacle_rows(),
            old.obstacle_classes()
                .map(|values| builder.create_vector(values.bytes())),
        ),
    };
    let resource = p::S2cMapResource::create(
        &mut builder,
        &p::S2cMapResourceArgs {
            map: Some(map),
            image: Some(image),
            tile_base: Some(tile_base),
            world_width: old.world_width(),
            world_height: old.world_height(),
            tile_columns: old.tile_columns(),
            tile_rows: old.tile_rows(),
            cell_width: old.cell_width(),
            cell_height: old.cell_height(),
            tile_names: Some(tile_names),
            tile_indices: Some(tile_indices),
            sprite_names: Some(sprite_names),
            ground_objects: Some(ground_objects),
            scene_objects: Some(scene_objects),
            blocked,
            npc_placements: Some(npc_placements),
            obstacle_columns,
            obstacle_rows,
            obstacle_classes,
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

pub(super) fn run(assets: &Path, declarations: &Path) -> Result<()> {
    let by_map: HashMap<String, Vec<Placement>> = serde_json::from_slice(
        &std::fs::read(declarations).with_context(|| format!("read {}", declarations.display()))?,
    )
    .with_context(|| format!("decode {}", declarations.display()))?;
    let maps = assets.join("maps");
    let mut paths = std::fs::read_dir(&maps)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("fbs"))
        .collect::<Vec<_>>();
    paths.sort();
    let mut rewritten = 0;
    for path in paths {
        let bytes = std::fs::read(&path)?;
        let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes)?;
        let map = wrapper
            .msg_as_s2c_map_resource()
            .and_then(|resource| resource.map())
            .context("typed map has no name")?
            .to_owned();
        // Source archives contain legitimate maps with no `.npc` rows. An
        // absent declaration therefore means a complete empty placement set,
        // not a compatibility fallback.
        let placements = by_map.get(&map).map(Vec::as_slice).unwrap_or(&[]);
        let frame = rewrite(&bytes, Some(placements), None, None)?;
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame)
            .with_context(|| format!("verify enriched map '{map}'"))?;
        let temporary = path.with_extension("fbs.tmp");
        std::fs::write(&temporary, frame)?;
        std::fs::rename(temporary, &path)?;
        rewritten += 1;
        println!("[{rewritten}] {map}: {} placements", placements.len());
    }
    println!("enriched {rewritten} typed map resources");
    Ok(())
}

#[derive(Deserialize)]
struct QuestTargetDeclaration {
    format: String,
    schema_version: u32,
    groups: Vec<QuestTargetGroup>,
}

#[derive(Deserialize)]
struct QuestTargetGroup {
    name: String,
    map: String,
    positions: Vec<[i32; 2]>,
}

fn same_placements(left: &[Placement], right: &[Placement]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(a, b)| {
            a.name.trim() == b.name.trim() && a.x == b.x && a.y == b.y && a.behavior == b.behavior
        })
}

/// Append the remake quest-target overlay (`data/monsters/quest_target_spawns.json`)
/// to the source `.npc` placements of the maps it names, so the quest-log NPC
/// links and the assistant 任务 page can see those fixed spawns. Only the
/// named maps are rewritten; each must currently hold exactly the source
/// placements (or the source plus an earlier overlay), so the result is
/// reproducible and idempotent. The overlay targets are active attackers.
pub(super) fn run_quest_targets(assets: &Path, by_map: &Path, overlay: &Path) -> Result<()> {
    let source: HashMap<String, Vec<Placement>> = serde_json::from_slice(
        &std::fs::read(by_map).with_context(|| format!("read {}", by_map.display()))?,
    )
    .with_context(|| format!("decode {}", by_map.display()))?;
    let declaration: QuestTargetDeclaration = serde_json::from_slice(
        &std::fs::read(overlay).with_context(|| format!("read {}", overlay.display()))?,
    )
    .with_context(|| format!("decode {}", overlay.display()))?;
    if declaration.format != "xlqy-quest-target-spawns" || declaration.schema_version != 1 {
        bail!(
            "unsupported quest-target overlay {} v{}",
            declaration.format,
            declaration.schema_version
        );
    }
    let mut additions: HashMap<String, Vec<Placement>> = HashMap::new();
    for group in &declaration.groups {
        for [x, y] in &group.positions {
            additions
                .entry(group.map.clone())
                .or_default()
                .push(Placement {
                    name: group.name.clone(),
                    x: *x,
                    y: *y,
                    behavior: 2,
                });
        }
    }
    let maps = assets.join("maps");
    let mut paths = std::fs::read_dir(&maps)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("fbs"))
        .collect::<Vec<_>>();
    paths.sort();
    let mut rewritten = 0;
    for path in paths {
        let bytes = std::fs::read(&path)?;
        let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes)?;
        let resource = wrapper
            .msg_as_s2c_map_resource()
            .context("frame is not S2cMapResource")?;
        let map = resource.map().context("typed map has no name")?.to_owned();
        let Some(extra) = additions.remove(&map) else {
            continue;
        };
        let base = source.get(&map).cloned().unwrap_or_default();
        let current: Vec<Placement> = resource
            .npc_placements()
            .into_iter()
            .flat_map(|values| values.iter())
            .map(|placement| Placement {
                name: placement.name().unwrap_or("").to_owned(),
                x: placement.x(),
                y: placement.y(),
                behavior: placement.behavior().0,
            })
            .collect();
        let mut wanted = base.clone();
        wanted.extend(extra);
        let prefix_matches =
            current.len() >= base.len() && same_placements(&current[..base.len()], &base);
        if !prefix_matches {
            bail!("map '{map}' placements no longer match the source by_map declaration");
        }
        let frame = rewrite(&bytes, Some(&wanted), None, None)?;
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame)
            .with_context(|| format!("verify enriched map '{map}'"))?;
        let temporary = path.with_extension("fbs.tmp");
        std::fs::write(&temporary, frame)?;
        std::fs::rename(temporary, &path)?;
        rewritten += 1;
        println!(
            "[{rewritten}] {map}: {} source + {} quest-target placements",
            base.len(),
            wanted.len() - base.len()
        );
    }
    if let Some(map) = additions.keys().next() {
        bail!("quest-target overlay names map '{map}' with no typed frame");
    }
    println!("enriched {rewritten} typed map resources with quest targets");
    Ok(())
}

pub(super) fn rewrite_tile_base(path: &Path, tile_base: &str) -> Result<()> {
    if !tile_base.starts_with("assets/tiles/")
        || tile_base
            .split('/')
            .any(|component| matches!(component, "." | ".."))
    {
        bail!("tile base must be a safe assets/tiles path");
    }
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let frame = rewrite(&bytes, None, Some(tile_base), None)?;
    flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame)
        .with_context(|| format!("verify rewritten map {}", path.display()))?;
    let temporary = path.with_extension("fbs.tmp");
    std::fs::write(&temporary, frame)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}
