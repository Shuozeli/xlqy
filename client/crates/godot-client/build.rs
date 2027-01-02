use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

#[path = "../../src/platform/native/local_assets/build_aliases.rs"]
mod build_aliases;
#[path = "../../src/platform/native/local_assets/build_declaration.rs"]
mod build_declaration;
#[path = "../../src/corpse_peeling/build_targets.rs"]
mod build_peel_targets;
#[path = "../../src/platform/package_assets/frames/mount/build_declaration.rs"]
mod native_mount_declaration;
#[path = "../../src/platform/package_assets/frames/player/build_declaration.rs"]
mod native_player_declaration;
#[path = "../../src/platform/package_assets/build_maps.rs"]
mod package_map_index;
#[path = "../../src/source_font/ttf/mod.rs"]
mod dot_font_ttf;

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("failed to parse {}: {error}", path.display()))
}

fn asset_path(url: &str) -> String {
    url.strip_prefix("/static/")
        .map(|path| format!("assets/{path}"))
        .unwrap_or_else(|| url.to_string())
}

fn compact_skills(source: &Value) -> Value {
    let mut presentations = Map::new();
    for skill in source["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(source["actor_effects"].as_array().into_iter().flatten())
        .chain(source["observed_skills"].as_array().into_iter().flatten())
        .chain(source["map_effects"].as_array().into_iter().flatten())
    {
        let Some(id) = skill["id"].as_str() else {
            continue;
        };
        let mut stages = Map::new();
        for stage in ["cast", "fly", "explode"] {
            let image = &skill["images"][stage];
            let stage_frames: Vec<Value> = image["frames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|frame| frame["url"].as_str())
                .map(|url| Value::String(asset_path(url)))
                .collect();
            if stage_frames.is_empty() {
                continue;
            }
            stages.insert(
                stage.to_string(),
                json!({
                    "frames": stage_frames,
                    "w": image["width"],
                    "h": image["height"],
                    "cx": image["center_x"],
                    "cy": image["center_y"],
                    "quad_offsets": image["quad_offsets"],
                    "directions": image["directions"],
                    "frames_per_direction": image["frames_per_direction"],
                    "frame_ms": skill["state_frame_ms"][stage]
                        .as_i64()
                        .or_else(|| image["frame_ms"].as_i64())
                        .unwrap_or(120),
                    "sound": skill["sounds"][stage]["url"].as_str().map(asset_path),
                }),
            );
        }
        presentations.insert(
            id.to_string(),
            json!({
                "func_name": skill["func_name"],
                "move_code": skill["move_code"],
                "move_type": skill["move_type"],
                "position": skill["position"],
                "follow": skill["follow"],
                "attached": skill["attached_effect_id"],
                "direction": skill["direction"],
                "target": skill["target"],
                "projectile_speed": skill["timing"]["projectile_speed"],
                "max_distance": skill["timing"]["max_distance"],
                "duration": if skill["timing"]["duration"].is_null() {
                    &skill["duration_seconds"]
                } else {
                    &skill["timing"]["duration"]
                },
                "send_frame_ms": skill["state_frame_ms"]["cast"],
                "stages": stages,
            }),
        );
    }
    json!({
        "presentations": presentations,
    })
}

fn write_dialogue_registry(output: &Path, manifest: &Value) {
    let mut portraits: Vec<(String, String)> = manifest["heads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|head| {
            Some((
                head["normalized_path"]
                    .as_str()?
                    .replace('\\', "/")
                    .to_lowercase(),
                asset_path(head["frames"][0]["url"].as_str()?),
            ))
        })
        .collect();
    portraits.sort_by(|left, right| left.0.cmp(&right.0));
    portraits.dedup_by(|left, right| left.0 == right.0);

    let mut source = String::new();
    writeln!(source, "pub const DIALOGUE_PORTRAITS: &[(&str, &str)] = &[").unwrap();
    for (path, url) in portraits {
        writeln!(source, "    ({path:?}, {url:?}),").unwrap();
    }
    writeln!(source, "];").unwrap();
    fs::write(output, source).unwrap();
}

fn write_music_tracks(output: &Path, manifest: &Value) {
    let title = manifest["title"].as_str().unwrap_or("title.mp3");
    let maps = manifest["maps"].as_object();
    let mut source = String::new();
    writeln!(source, "pub const TITLE_TRACK: &str = {title:?};").unwrap();
    writeln!(source, "pub const MAP_TRACKS: &[(&str, &str)] = &[").unwrap();
    if let Some(maps) = maps {
        for (map, track) in maps {
            if let Some(t) = track.as_str() {
                writeln!(source, "    ({map:?}, {t:?}),").unwrap();
            }
        }
    }
    writeln!(source, "];").unwrap();
    fs::write(output, source).unwrap();
}

fn write_warrior_ultimate_skills(skills_dir: &Path, output: &Path) {
    let warrior_dir = skills_dir.join("释家");
    let mut entries: Vec<(String, u64)> = Vec::new();
    if let Ok(dir) = fs::read_dir(&warrior_dir) {
        for entry in dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let skill = read_json(&path);
            let Some(skill_id) = skill["id"].as_str() else {
                continue;
            };
            let ultimate = skill["levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|level| level["timing"]["is_ultimate"].as_u64())
                .find(|&id| (1..=7).contains(&id));
            if let Some(id) = ultimate {
                entries.push((skill_id.to_owned(), id));
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut source = String::from(
        "pub fn warrior_ultimate_action(skill_id: &str) -> Option<&'static str> {\n    match skill_id {\n",
    );
    for (skill_id, id) in entries {
        writeln!(source, "        {skill_id:?} => Some(\"ultimate-{id:02}\"),").unwrap();
    }
    source.push_str("        _ => None,\n    }\n}\n");
    fs::write(output, source).unwrap();
}

fn source_font_glyphs(cp936: &Value) -> Vec<(u32, u16, u8)> {
    let mut glyphs: Vec<(u32, u16, u8)> = cp936["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            Some((
                u32::try_from(entry["codepoint"].as_u64()?).ok()?,
                u16::try_from(entry["font_index"].as_u64()?).ok()?,
                u8::try_from(entry["advance"].as_u64()?).ok()?,
            ))
        })
        .collect();
    glyphs.sort_by_key(|entry| entry.0);
    glyphs.dedup_by_key(|entry| entry.0);
    glyphs
}

fn write_stubs(output: &Path, repo_root: &Path) {
    fs::write(
        output.join("package_asset_registry.rs"),
        "pub const PACKAGE_ASSET_ENTRY_COUNT: usize = 0;\npub const PACKAGE_ASSET_ENTRIES: &[(&str, &str)] = &[];\n",
    )
    .unwrap();
    fs::write(
        output.join("native_player_manifest.rs"),
        concat!(
            "const PLAYER_VARIANTS: &[Variant] = &[];\n",
            "const CLOTH_EFFECTS: &[ClothEffect] = &[\n",
            "    ClothEffect { class: 1, sheet: \"player/effects/clothes-001.png\", frame_width: 300, frame_height: 400, frame_count: 15, center_x: 149, center_y: 299 },\n",
            "    ClothEffect { class: 2, sheet: \"player/effects/clothes-002.png\", frame_width: 300, frame_height: 400, frame_count: 15, center_x: 149, center_y: 299 },\n",
            "    ClothEffect { class: 3, sheet: \"player/effects/clothes-003.png\", frame_width: 300, frame_height: 400, frame_count: 15, center_x: 149, center_y: 299 },\n",
            "    ClothEffect { class: 4, sheet: \"player/effects/clothes-004.png\", frame_width: 300, frame_height: 400, frame_count: 15, center_x: 149, center_y: 299 },\n",
            "];\n",
        ),
    )
    .unwrap();
    fs::write(
        output.join("native_mount_manifest.rs"),
        "const MOUNT_VISUALS: &[MountVisual] = &[];\nconst RIDER_VISUALS: &[RiderVisual] = &[];\n",
    )
    .unwrap();
    fs::write(
        output.join("package_map_files.rs"),
        "pub const PACKAGE_MAP_FILES: &[(&str, &str)] = &[];\n",
    )
    .unwrap();
    let public_peeling = repo_root.join("data/gathering/peeling.json");
    let mut peel_names: Vec<String> = if public_peeling.is_file() {
        let pj = read_json(&public_peeling);
        pj["category"]["tables"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["name"].as_str().map(str::to_owned))
            .collect()
    } else {
        Vec::new()
    };
    peel_names.sort();
    peel_names.dedup();
    let mut peel_src = String::from("pub(super) const PEEL_TARGETS: &[&str] = &[\n");
    for n in &peel_names {
        writeln!(peel_src, "    {n:?},").unwrap();
    }
    peel_src.push_str("];\n");
    fs::write(output.join("peel_targets.rs"), peel_src).unwrap();
    fs::write(
        output.join("dialogue_registry.rs"),
        "pub const DIALOGUE_PORTRAITS: &[(&str, &str)] = &[];\n",
    )
    .unwrap();
    fs::write(
        output.join("music_tracks.rs"),
        "pub const TITLE_TRACK: &str = \"title.mp3\";\npub const MAP_TRACKS: &[(&str, &str)] = &[];\n",
    )
    .unwrap();
    write_warrior_ultimate_skills(&repo_root.join("data/skills"), &output.join("warrior_ultimate_skills.rs"));
    fs::write(
        output.join("ui_skills.json"),
        b"{\"presentations\":{}}",
    )
    .unwrap();
    fs::write(output.join("song12.ttf"), b"").unwrap();
}

fn main() {
    // Godot unloads the library when the app quits, while threads of it still
    // run and others still have to clean up its thread-locals: the process
    // crashed, at times before the restart that loads an update.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-arg-cdylib=-Wl,-z,nodelete");
    }
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.join("../../..");
    let assets = repo_root.join("assets");
    let output = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let asset_registry_path = assets.join("asset-registry.json");
    println!("cargo:rerun-if-env-changed=XLQY_FORCE_ASSET_STUBS");
    println!("cargo:rerun-if-changed={}", asset_registry_path.display());
    if std::env::var("XLQY_FORCE_ASSET_STUBS").as_deref() == Ok("1")
        || !asset_registry_path.is_file()
    {
        write_stubs(&output, &repo_root);
        return;
    }

    let skills_path = assets.join("skills/manifest.json");
    let music_path = assets.join("audio/music/manifest.json");
    let dialogue_path = assets.join("ui/dialogue/manifest.json");
    let dialogue_cp936_path = assets.join("ui/dialogue/font/cp936-map.json");
    let gathering_tables_path = assets.join("data/gathering-tables.json");
    let player_visual_path = assets.join("player/manifest.json");
    let mount_visual_path = repo_root.join("data/items/mounts.json");
    let wrapper_schema_path = repo_root.join("schema/protocol/wrapper.fbs");

    for path in [
        &skills_path,
        &music_path,
        &dialogue_path,
        &dialogue_cp936_path,
        &gathering_tables_path,
        &player_visual_path,
        &mount_visual_path,
        &wrapper_schema_path,
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
    }

    let skills = read_json(&skills_path);
    let music = if music_path.is_file() {
        read_json(&music_path)
    } else {
        json!({ "title": "title.mp3", "maps": {} })
    };
    let dialogue = read_json(&dialogue_path);
    let dialogue_cp936 = read_json(&dialogue_cp936_path);
    let registry_source = fs::read(&asset_registry_path).unwrap();
    let mut registry = build_declaration::decode_registry(&registry_source).unwrap();
    build_aliases::merge_skill_aliases(&assets, &skills, &mut registry).unwrap();
    println!("cargo:rerun-if-changed={}", assets.join("items").display());
    build_aliases::merge_item_pictures(&assets, &mut registry).unwrap();
    build_aliases::require_item_pictures(&assets, &registry).unwrap();

    build_declaration::write_typed_entries(&output.join("package_asset_registry.rs"), &registry)
        .unwrap();
    build_peel_targets::write_typed_targets(&gathering_tables_path, &output.join("peel_targets.rs"))
        .unwrap();
    native_player_declaration::write_typed_manifest(
        &player_visual_path,
        &assets,
        &output.join("native_player_manifest.rs"),
    )
    .unwrap();
    native_mount_declaration::write_typed_manifest(
        &mount_visual_path,
        &assets,
        &output.join("native_mount_manifest.rs"),
    )
    .unwrap();
    let maps_dir = assets.join("maps");
    println!("cargo:rerun-if-changed={}", maps_dir.display());
    if let Ok(canon) = fs::canonicalize(&maps_dir) {
        if canon != maps_dir {
            println!("cargo:rerun-if-changed={}", canon.display());
        }
    }
    let map_files = package_map_index::write_typed_index(
        &assets,
        &wrapper_schema_path,
        &output.join("package_map_files.rs"),
    )
    .unwrap();
    for path in map_files {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    write_warrior_ultimate_skills(
        &repo_root.join("data/skills"),
        &output.join("warrior_ultimate_skills.rs"),
    );
    write_dialogue_registry(&output.join("dialogue_registry.rs"), &dialogue);
    write_music_tracks(&output.join("music_tracks.rs"), &music);
    fs::write(
        output.join("ui_skills.json"),
        serde_json::to_vec(&compact_skills(&skills)).unwrap(),
    )
    .unwrap();

    let dot_font_path = assets.join("ui/dialogue/font/song12.fon");
    if dot_font_path.is_file() {
        let fon = fs::read(&dot_font_path).unwrap();
        let font = dot_font_ttf::build(&fon, &source_font_glyphs(&dialogue_cp936)).unwrap();
        fs::write(output.join("song12.ttf"), font).unwrap();
    } else {
        fs::write(output.join("song12.ttf"), b"").unwrap();
    }
}
