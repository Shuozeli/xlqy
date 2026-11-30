//! Read-only, offline dependency gate for the tiled-world renderer, not an E2E
//! or source-identity assertion. Mirrors client::static_asset_url; its path
//! contract is tested against the client's actual pure resolver.
use anyhow::{bail, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

#[derive(Serialize)]
pub struct Report {
    schema: &'static str,
    assets: PathBuf,
    scope: &'static str,
    pub maps: Vec<MapReport>,
    pub images: BTreeMap<String, ImageReport>,
    pub errors: Vec<String>,
}

#[derive(Serialize)]
pub struct MapReport {
    pub name: String,
    file: String,
    sha256: String,
    pub tile_base: String,
    pub npc_placements: usize,
    references: BTreeSet<String>,
    pub errors: Vec<String>,
}

#[derive(Serialize)]
pub struct ImageReport {
    sha256: Option<String>,
    dimensions: Option<(u32, u32)>,
    pub error: Option<String>,
}

impl Report {
    pub fn passed(&self) -> bool {
        !self.maps.is_empty()
            && self.errors.is_empty()
            && self.maps.iter().all(|map| map.errors.is_empty())
            && self.images.values().all(|image| image.error.is_none())
    }
}

fn relative(reference: &str) -> Result<String> {
    let path = reference.trim_start_matches('/');
    if path.is_empty()
        || path.contains(['\\', ':', '?', '#', '%'])
        || path.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        bail!("unsupported or unsafe image reference {reference:?}");
    }
    Ok(
        if let Some(suffix) = path.strip_prefix("png/source/image/") {
            format!("img/{suffix}")
        } else if let Some(suffix) = path.strip_prefix("png/source/tile/") {
            format!("tiles/{suffix}")
        } else {
            path.strip_prefix("assets/").unwrap_or(path).to_owned()
        },
    )
}

fn inspect_image(path: &Path) -> ImageReport {
    let mut result = ImageReport {
        sha256: None,
        dimensions: None,
        error: None,
    };
    match std::fs::read(path) {
        Err(error) => result.error = Some(format!("read: {error}")),
        Ok(bytes) => {
            result.sha256 = Some(format!("{:x}", Sha256::digest(&bytes)));
            if bytes.starts_with(b"version https://git-lfs.github.com/spec/v1\n") {
                result.error = Some("Git LFS pointer: image bytes are not materialized".into());
                return result;
            }
            match image::load_from_memory_with_format(&bytes, image::ImageFormat::Png) {
                Ok(image) => result.dimensions = Some((image.width(), image.height())),
                Err(error) => result.error = Some(format!("PNG decode: {error}")),
            }
        }
    }
    result
}

fn inspect_map(bytes: &[u8], file: &str) -> Result<MapReport> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(bytes)?;
    let map = wrapper
        .msg_as_s2c_map_resource()
        .context("not an S2cMapResource")?;
    let name = map
        .map()
        .filter(|s| !s.is_empty())
        .context("missing map name")?;
    let mut result = MapReport {
        name: name.to_owned(),
        file: file.to_owned(),
        sha256: format!("{:x}", Sha256::digest(bytes)),
        tile_base: map.tile_base().unwrap_or_default().to_owned(),
        npc_placements: map.npc_placements().map_or(0, |items| items.len()),
        references: BTreeSet::new(),
        errors: Vec::new(),
    };
    let tile_count = map.tile_names().map_or(0, |items| items.len());
    let cells = u64::from(map.tile_columns()) * u64::from(map.tile_rows());
    if cells == 0 || result.tile_base.is_empty() {
        result
            .errors
            .push("non-tiled map: fallback image rendering is outside this audit".into());
    }
    if cells != map.tile_indices().map_or(0, |items| items.len()) as u64 {
        result.errors.push("tile grid length mismatch".into());
    }
    if map
        .tile_indices()
        .is_some_and(|items| items.iter().any(|i| usize::from(i) > tile_count))
    {
        result
            .errors
            .push("tile dictionary index out of range".into());
    }
    let mut references = Vec::new();
    if let Some(names) = map.tile_names() {
        for name in names {
            references.push(format!("{}/{name}.png", result.tile_base));
        }
    }
    if let Some(names) = map.sprite_names() {
        references.extend(names.iter().map(str::to_owned));
    }
    let sprite_count = map.sprite_names().map_or(0, |names| names.len());
    for (label, objects) in [
        ("ground", map.ground_objects()),
        ("scene", map.scene_objects()),
    ] {
        if objects.is_some_and(|items| {
            items
                .iter()
                .any(|item| item.sprite_index() as usize >= sprite_count)
        }) {
            result
                .errors
                .push(format!("{label} sprite dictionary index out of range"));
        }
    }
    for reference in references {
        match relative(&reference) {
            Ok(path) => {
                result.references.insert(path);
            }
            Err(error) => result.errors.push(error.to_string()),
        }
    }
    Ok(result)
}

pub fn run(assets: &Path) -> Result<Report> {
    let assets = assets.canonicalize()?;
    let mut paths = std::fs::read_dir(assets.join("maps"))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    paths.retain(|path| {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("fbs"))
    });
    paths.sort();
    let mut report = Report { assets, schema: "xlqy-map-image-audit-v1",
        scope: "Local tiled-world PNG dependencies and typed indices; not NPC presence, source identity, minimap JPEG, browser delivery, or gameplay parity",
        maps: Vec::new(), images: BTreeMap::new(), errors: Vec::new() };
    let mut names = BTreeSet::new();
    for path in paths {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let result = std::fs::read(&path)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| inspect_map(&bytes, &file));
        match result {
            Err(error) => report.errors.push(format!("{file}: {error}")),
            Ok(map) => {
                if !names.insert(map.name.clone()) {
                    report
                        .errors
                        .push(format!("duplicate map name {}", map.name));
                }
                for reference in &map.references {
                    report
                        .images
                        .entry(reference.clone())
                        .or_insert_with(|| inspect_image(&report.assets.join(reference)));
                }
                report.maps.push(map);
            }
        }
    }
    if report.maps.is_empty() {
        report.errors.push("no typed maps found".into());
    }
    Ok(report)
}

#[cfg(test)]
#[path = "audit_tests.rs"]
mod tests;
