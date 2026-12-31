//! Regenerate the server's actor sprite declaration from the extracted assets:
//!
//! ```text
//! cargo run --release -p xlqy3-server --example export_actor_sprites [assets] [out]
//! ```
//!
//! Defaults: `<repo>/assets` → `<repo>/data/sprites/actor_sprites.json`.
//! After exporting, re-run `xlqy3-tablec` to update `data/world_tables.fbs`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize)]
struct SpriteDesc {
    category: String,
    id: String,
    fw: f32,
    fh: f32,
    dirs: i32,
    frames: i32,
    cx: f32,
    cy: f32,
    frame_ms: i32,
    first_frame_offset_y_by_direction: Vec<i32>,
    sheet_width: u32,
    sheet_height: u32,
    cell_width: u32,
    cell_height: u32,
    actions: Vec<SpriteActionDesc>,
    corpse_fades: bool,
}

#[derive(Clone, Debug, Serialize)]
struct SpriteActionDesc {
    name: String,
    category: String,
    id: String,
    fw: f32,
    fh: f32,
    dirs: i32,
    frames: i32,
    cx: f32,
    cy: f32,
    frame_ms: i32,
    first_frame_offset_y_by_direction: Vec<i32>,
    sheet_width: u32,
    sheet_height: u32,
    cell_width: u32,
    cell_height: u32,
}

#[derive(Clone, Debug, Serialize)]
struct PlayerSpriteMetadata {
    center_y: f32,
    first_frame_offset_y_by_direction: Vec<i32>,
    actions: Vec<(String, i32, i32)>,
}

#[derive(Clone, Debug, Serialize)]
struct ActorSpriteCatalogue {
    schema_version: u32,
    enemies: BTreeMap<String, SpriteDesc>,
    npcs: BTreeMap<String, SpriteDesc>,
    supplemental: BTreeMap<String, SpriteDesc>,
    players: BTreeMap<String, PlayerSpriteMetadata>,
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

fn sprite_chr_key(chr_file: &str) -> String {
    format!(
        "chr:{}",
        chr_file
            .replace('\\', "/")
            .trim_start_matches('/')
            .to_lowercase()
    )
}

fn read_manifest(assets: &Path, relative: &str) -> Result<Value> {
    let path = assets.join(relative);
    let raw = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_slice(&raw).with_context(|| format!("decode {}", path.display()))
}

fn visuals<'a>(root: &'a Value, relative: &str) -> Result<&'a Map<String, Value>> {
    root["visuals"]
        .as_object()
        .with_context(|| format!("{relative} has no visuals object"))
}

fn sheet_identity(sheet: &str) -> Option<(&str, &str)> {
    let relative = sheet.strip_prefix("/static/")?;
    let (category, file) = relative.split_once("/sheets/")?;
    if !matches!(category, "enemies" | "npcs" | "pets" | "summons") {
        return None;
    }
    let id = file.strip_suffix(".png")?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some((category, id))
}

fn atlas_geometry(assets: &Path, sheet: Option<&str>, dirs: u32, frames: u32) -> (u32, u32, u32, u32) {
    let Some(relative) = sheet.and_then(|s| s.strip_prefix("/static/")) else {
        return (0, 0, 0, 0);
    };
    let Ok((sw, sh)) = image::image_dimensions(assets.join(relative)) else {
        return (0, 0, 0, 0);
    };
    if dirs == 0 || frames == 0 || sw % frames != 0 || sh % dirs != 0 {
        return (sw, sh, 0, 0);
    }
    (sw, sh, sw / frames, sh / dirs)
}

fn offsets(value: &Value) -> Vec<i32> {
    value
        .as_array()
        .map(|vs| vs.iter().map(|v| v.as_i64().unwrap_or(0) as i32).collect())
        .unwrap_or_default()
}

fn desc_from_visual(assets: &Path, visual: &Value, default_ms: i64) -> Option<SpriteDesc> {
    let idle = visual
        .get("actions")
        .and_then(|a| a.get("站立"))
        .unwrap_or(visual);
    let sheet = idle["sheet"].as_str()?;
    if sheet.is_empty() {
        return None;
    }
    let (category, id) = sheet_identity(sheet)?;
    let dirs = idle["directions"].as_u64().unwrap_or(1) as u32;
    let frames = idle["frames_per_direction"].as_u64().unwrap_or(1) as u32;
    let (sw, sh, cw, ch) = atlas_geometry(assets, Some(sheet), dirs, frames);
    let mut desc = SpriteDesc {
        category: category.to_owned(),
        id: id.to_owned(),
        fw: idle["frame_width"].as_i64().unwrap_or(0) as f32,
        fh: idle["frame_height"].as_i64().unwrap_or(0) as f32,
        dirs: dirs as i32,
        frames: frames as i32,
        cx: idle["center_x"].as_i64().unwrap_or(0) as f32,
        cy: idle["center_y"].as_i64().unwrap_or(0) as f32,
        frame_ms: idle["frame_ms"].as_i64().unwrap_or(default_ms) as i32,
        first_frame_offset_y_by_direction: offsets(&idle["first_frame_offset_y_by_direction"]),
        sheet_width: sw,
        sheet_height: sh,
        cell_width: cw,
        cell_height: ch,
        actions: Vec::new(),
        corpse_fades: visual["corpse_persists"].as_bool() == Some(false),
    };
    desc.actions = visual["actions"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, action)| {
            let sheet = action["sheet"].as_str()?;
            let (cat, id) = sheet_identity(sheet)?;
            let adirs = action["directions"].as_u64().unwrap_or(desc.dirs as u64) as u32;
            let aframes = action["frames_per_direction"].as_u64().unwrap_or(desc.frames as u64) as u32;
            let (sw, sh, cw, ch) = atlas_geometry(assets, Some(sheet), adirs, aframes);
            (!sheet.is_empty()).then(|| SpriteActionDesc {
                name: name.clone(),
                category: cat.to_owned(),
                id: id.to_owned(),
                fw: action["frame_width"].as_i64().unwrap_or(desc.fw as i64) as f32,
                fh: action["frame_height"].as_i64().unwrap_or(desc.fh as i64) as f32,
                dirs: adirs as i32,
                frames: aframes as i32,
                cx: action["center_x"].as_i64().unwrap_or(desc.cx as i64) as f32,
                cy: action["center_y"].as_i64().unwrap_or(desc.cy as i64) as f32,
                frame_ms: action["frame_ms"].as_i64().unwrap_or(i64::from(desc.frame_ms)) as i32,
                first_frame_offset_y_by_direction: offsets(&action["first_frame_offset_y_by_direction"]),
                sheet_width: sw,
                sheet_height: sh,
                cell_width: cw,
                cell_height: ch,
            })
        })
        .collect();
    Some(desc)
}

fn apply_chr_aliases(
    sprites: &mut BTreeMap<String, SpriteDesc>,
    shared: &BTreeMap<String, SpriteDesc>,
    path: &Path,
    name: &str,
) -> Result<()> {
    let Ok(txt) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    let cat: ChrAliasCatalogue =
        serde_json::from_str(&txt).with_context(|| format!("invalid {name} CHR alias catalogue"))?;
    if cat.version != 1 {
        bail!("unsupported {name} CHR alias catalogue version {}", cat.version);
    }
    for (src, alias) in cat.aliases {
        if alias.evidence.trim().is_empty() {
            continue;
        }
        let target_key = sprite_chr_key(&alias.target_chr_file);
        if let Some(desc) = sprites.get(&target_key).or_else(|| shared.get(&target_key)).cloned() {
            sprites.insert(sprite_chr_key(&src), desc);
        }
    }
    Ok(())
}

fn build_from_assets(assets: &Path) -> Result<ActorSpriteCatalogue> {
    let mut supplemental = BTreeMap::new();
    for rel in ["pets/manifest.json", "summons/manifest.json"] {
        let root = read_manifest(assets, rel)?;
        for v in visuals(&root, rel)?.values() {
            let chr = v["chr_file"].as_str().unwrap_or("");
            if let Some(d) = desc_from_visual(assets, v, 120).filter(|_| !chr.is_empty()) {
                supplemental.entry(sprite_chr_key(chr)).or_insert(d);
            }
        }
    }
    let mut enemies = BTreeMap::new();
    let eroot = read_manifest(assets, "enemies/manifest.json")?;
    for vv in visuals(&eroot, "enemies/manifest.json")?.values() {
        let Some(desc) = desc_from_visual(assets, vv, 120) else {
            continue;
        };
        if let Some(chr) = vv["chr_file"].as_str().filter(|s| !s.is_empty()) {
            enemies.entry(sprite_chr_key(chr)).or_insert_with(|| desc.clone());
        }
        let mut names = vec![vv["character_name"].as_str().unwrap_or("").to_string()];
        if let Some(arr) = vv["names"].as_array() {
            names.extend(arr.iter().filter_map(|n| n.as_str().map(str::to_string)));
        }
        for n in names.into_iter().filter(|n| !n.is_empty()) {
            enemies.entry(n).or_insert_with(|| desc.clone());
        }
    }
    apply_chr_aliases(&mut enemies, &supplemental, &assets.join("enemies/chr_aliases.json"), "enemy")?;

    let mut npcs = BTreeMap::new();
    let nroot = read_manifest(assets, "npcs/manifest.json")?;
    for vv in visuals(&nroot, "npcs/manifest.json")?.values() {
        let chr = vv["chr_file"].as_str().unwrap_or("");
        if let Some(d) = desc_from_visual(assets, vv, 160).filter(|_| !chr.is_empty()) {
            npcs.insert(sprite_chr_key(chr), d);
        }
    }
    apply_chr_aliases(&mut npcs, &BTreeMap::new(), &assets.join("npcs/chr_aliases.json"), "npc")?;

    let mut players = BTreeMap::new();
    let proot = read_manifest(assets, "player/manifest.json")?;
    if let Some(variants) = proot["variants"].as_object() {
        for (name, value) in variants {
            let idle_layer = &value["actions"]["站立"]["layers"]["clothes"];
            let fpd = idle_layer["frames_per_direction"].as_u64().unwrap_or(0) as usize;
            let Some(frames) = idle_layer["frames"].as_array().filter(|_| fpd > 0) else {
                continue;
            };
            let offsets = (0..8)
                .filter_map(|d| frames.get(d * fpd))
                .map(|f| f.get(3).and_then(Value::as_i64).unwrap_or(0) as i32)
                .collect();
            let actions = value["actions"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(aname, act)| {
                    let layer = &act["layers"]["clothes"];
                    let fr = act["frames_per_direction"]
                        .as_i64()
                        .or_else(|| layer["frames_per_direction"].as_i64())?;
                    let ms = act["frame_ms"]
                        .as_i64()
                        .or_else(|| layer["frame_ms"].as_i64())
                        .unwrap_or(80);
                    Some((aname.clone(), fr as i32, ms as i32))
                })
                .collect();
            players.insert(
                name.clone(),
                PlayerSpriteMetadata {
                    center_y: idle_layer["center_y"].as_i64().unwrap_or(160) as f32,
                    first_frame_offset_y_by_direction: offsets,
                    actions,
                },
            );
        }
    }
    Ok(ActorSpriteCatalogue {
        schema_version: SCHEMA_VERSION,
        enemies,
        npcs,
        supplemental,
        players,
    })
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let assets = args.next().unwrap_or_else(|| root.join("assets"));
    let out = args
        .next()
        .unwrap_or_else(|| root.join("data/sprites/actor_sprites.json"));
    let catalogue = build_from_assets(&assets)?;
    let mut bytes = serde_json::to_vec(&catalogue).context("encode actor sprite catalogue")?;
    bytes.push(b'\n');
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    std::fs::write(&out, &bytes).with_context(|| format!("write {}", out.display()))?;
    println!("wrote {} ({} bytes)", out.display(), bytes.len());
    Ok(())
}
