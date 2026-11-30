//! Keep the NPC names inside the typed map frames equal to the spawn
//! declarations (`data/monsters/by_map.json`) the server populates maps from.
//!
//! The typed `npc_placements` feed 查找NPC, the assistant 任务 targets and the
//! web companion's walk-and-talk, which matches the placement name against the
//! live NPC. A data-only rename (游戏推广员 → 活动大使) therefore has to reach
//! the frames too. Only a row at the same index and position as its
//! declaration takes the declared name; count or position drift (the
//! quest-target overlay, later source corrections) is left untouched.

use anyhow::{Context, Result};
use std::{collections::HashMap, path::Path};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

use crate::enrich::{rewrite, Placement};

/// Placements of one typed map frame.
pub(crate) fn typed_placements(bytes: &[u8]) -> Result<(String, Vec<Placement>)> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(bytes)?;
    let resource = wrapper
        .msg_as_s2c_map_resource()
        .context("frame is not S2cMapResource")?;
    let map = resource.map().context("typed map has no name")?.to_owned();
    let placements = resource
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
    Ok((map, placements))
}

/// `current` with the declared names, or `None` when nothing differs.
pub(crate) fn renamed(current: &[Placement], declared: &[Placement]) -> Option<Vec<Placement>> {
    let mut wanted = current.to_vec();
    let mut changed = false;
    for (typed, source) in wanted.iter_mut().zip(declared) {
        if (typed.x, typed.y) == (source.x, source.y) && typed.name.trim() != source.name.trim() {
            typed.name = source.name.trim().to_owned();
            changed = true;
        }
    }
    changed.then_some(wanted)
}

fn declarations(by_map: &Path) -> Result<HashMap<String, Vec<Placement>>> {
    serde_json::from_slice(
        &std::fs::read(by_map).with_context(|| format!("read {}", by_map.display()))?,
    )
    .with_context(|| format!("decode {}", by_map.display()))
}

fn frames(assets: &Path) -> Result<Vec<std::path::PathBuf>> {
    let mut paths = std::fs::read_dir(assets.join("maps"))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("fbs"))
        .collect::<Vec<_>>();
    paths.sort();
    Ok(paths)
}

/// Every typed placement whose name differs from its declaration. Used by the
/// drift guard test; `run` rewrites instead of listing.
#[cfg(test)]
pub(crate) fn mismatches(assets: &Path, by_map: &Path) -> Result<Vec<String>> {
    let declared = declarations(by_map)?;
    let mut out = Vec::new();
    for path in frames(assets)? {
        let (map, current) = typed_placements(&std::fs::read(&path)?)?;
        let source = declared.get(&map).map(Vec::as_slice).unwrap_or(&[]);
        if let Some(wanted) = renamed(&current, source) {
            for (index, (typed, want)) in current.iter().zip(&wanted).enumerate() {
                if typed.name != want.name {
                    out.push(format!("{map}[{index}]: {} -> {}", typed.name, want.name));
                }
            }
        }
    }
    Ok(out)
}

/// `--sync-npc-names`: rewrite the frames whose placement names drifted.
pub(super) fn run(assets: &Path, by_map: &Path) -> Result<()> {
    let declared = declarations(by_map)?;
    let mut rewritten = 0;
    for path in frames(assets)? {
        let bytes = std::fs::read(&path)?;
        let (map, current) = typed_placements(&bytes)?;
        let source = declared.get(&map).map(Vec::as_slice).unwrap_or(&[]);
        let Some(wanted) = renamed(&current, source) else {
            continue;
        };
        let frame = rewrite(&bytes, Some(&wanted), None, None)?;
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame)
            .with_context(|| format!("verify renamed map '{map}'"))?;
        let temporary = path.with_extension("fbs.tmp");
        std::fs::write(&temporary, frame)?;
        std::fs::rename(temporary, &path)?;
        rewritten += 1;
        println!("[{rewritten}] {map}: placement names synced");
    }
    println!("synced NPC names in {rewritten} typed map resources");
    Ok(())
}

#[cfg(test)]
#[path = "npc_names_tests.rs"]
mod tests;
