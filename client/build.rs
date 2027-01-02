use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use std::fmt::Write as _;

#[path = "src/platform/native/local_assets/build_aliases.rs"]
mod build_aliases;
#[path = "src/platform/native/local_assets/build_declaration.rs"]
mod build_declaration;
#[path = "src/corpse_peeling/build_targets.rs"]
mod build_peel_targets;
#[path = "src/platform/package_assets/frames/mount/build_declaration.rs"]
mod native_mount_declaration;
#[path = "src/platform/package_assets/frames/player/build_declaration.rs"]
mod native_player_declaration;
#[path = "src/platform/package_assets/build_maps.rs"]
mod package_map_index;
#[path = "src/source_font/ttf/mod.rs"]
mod dot_font_ttf;
#[path = "../build_support/enlarged_art.rs"]
mod enlarged_art;
#[path = "../build_support/ui_image_i18n.rs"]
mod ui_image_i18n;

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

fn first_frame(image: &Value) -> Option<String> {
    image["frames"][0]["url"].as_str().map(asset_path)
}

fn image_map(manifests: &[Value]) -> Value {
    let mut images = Map::new();
    for manifest in manifests {
        for image in manifest["images"].as_array().into_iter().flatten() {
            if let (Some(id), Some(url)) = (image["id"].as_str(), first_frame(image)) {
                images.insert(id.to_string(), Value::String(url));
            }
        }
    }
    Value::Object(images)
}

fn image_frame_map(manifests: &[Value]) -> Value {
    let mut images = Map::new();
    for manifest in manifests {
        for image in manifest["images"].as_array().into_iter().flatten() {
            let Some(id) = image["id"].as_str() else {
                continue;
            };
            let frames = image["frames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|frame| frame["url"].as_str())
                .map(|url| Value::String(asset_path(url)))
                .collect::<Vec<_>>();
            if !frames.is_empty() {
                images.insert(id.to_string(), Value::Array(frames));
            }
        }
    }
    Value::Object(images)
}

fn compact_hud(source: &Value) -> Value {
    json!({
        "canvas": source["layout"]["canvas"],
        "top": source["layout"]["top"],
        "bottom": source["layout"]["bottom"],
        "images": image_map(std::slice::from_ref(source)),
        "image_frames": image_frame_map(std::slice::from_ref(source)),
    })
}

fn compact_windows(
    character: &Value,
    items: &Value,
    tasks: &Value,
    trade: &Value,
    guild: &Value,
    friend: &Value,
) -> Value {
    let mut images = image_map(&[character.clone(), items.clone(), tasks.clone()]);
    let mut image_frames = image_frame_map(&[character.clone(), items.clone(), tasks.clone()]);
    let Value::Object(ref mut image_values) = images else {
        unreachable!("image_map always returns an object")
    };
    for (prefix, manifest) in [("trade", trade), ("guild", guild), ("friend", friend)] {
        for image in manifest["images"].as_array().into_iter().flatten() {
            if let (Some(id), Some(url)) = (image["id"].as_str(), first_frame(image)) {
                image_values.insert(format!("{prefix}-{id}"), Value::String(url));
            }
        }
    }
    let Value::Object(ref mut frame_values) = image_frames else {
        unreachable!("image_frame_map always returns an object")
    };
    for (prefix, manifest) in [("trade", trade), ("guild", guild), ("friend", friend)] {
        for image in manifest["images"].as_array().into_iter().flatten() {
            let Some(id) = image["id"].as_str() else {
                continue;
            };
            let frames = image["frames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|frame| frame["url"].as_str())
                .map(|url| Value::String(asset_path(url)))
                .collect::<Vec<_>>();
            if !frames.is_empty() {
                frame_values.insert(format!("{prefix}-{id}"), Value::Array(frames));
            }
        }
    }
    json!({
        "char": character["layout"]["character"],
        "trade": trade["layout"],
        "images": images,
        "image_frames": image_frames,
        "character_portraits": character["portraits"].as_array().into_iter().flatten().map(|portrait| json!({
            "gender": portrait["sex"],
            "portrait": portrait["portrait"],
            "url": portrait["url"].as_str().map(asset_path),
        })).collect::<Vec<_>>(),
    })
}

fn compact_skills(source: &Value) -> Value {
    let frames: Vec<Value> = source["ui"]["window"]["frames"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|frame| frame["url"].as_str())
        .map(|url| Value::String(asset_path(url)))
        .collect();

    let mut metadata = std::collections::HashMap::new();
    for skill in source["skills"].as_array().into_iter().flatten() {
        let Some(id) = skill["id"].as_str() else {
            continue;
        };
        metadata.insert(
            id,
            (
                skill["name"].as_str().unwrap_or(""),
                skill["icon"]["url"].as_str().map(asset_path),
            ),
        );
    }

    let layout: Vec<Value> = source["layout"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let id = entry["skill_id"].as_str().unwrap_or("");
            let (name, icon) = metadata
                .get(id)
                .map(|(name, icon)| (*name, icon.clone()))
                .unwrap_or(("", None));
            json!({
                "id": entry["skill_id"],
                "page": entry["page"],
                "x": entry["x"],
                "y": entry["y"],
                "school": entry["school"],
                "profession": entry["profession"],
                "icon": icon,
                "name": name,
            })
        })
        .collect();

    let mut presentations = Map::new();
    for skill in source["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(source["actor_effects"].as_array().into_iter().flatten())
        // Monster 法术文件 (`\Skill\怪物\*`, `\Skill\新增\*`): drawn by the
        // NPC's `KmMagic` (blade2 KmNpc.cpp:886) but never learnable.
        .chain(source["observed_skills"].as_array().into_iter().flatten())
        // Map-scoped self-attached KmEffects (`S2cMapPresentation`), e.g.
        // 效果/结婚/005 龙凤呈祥.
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
                // Source 位置: m_Pos = 位置 * 16 (KmMagic.cpp:44, 57).
                "position": skill["position"],
                // KmEffect::Activate `跟随` (default 1): re-anchor on the owner.
                "follow": skill["follow"],
                // KmEffect::Activate adds `Init.附加` to the owner on SEND.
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
                // Source SEND NextFrame cycle, `(时间.发出 + 2) * 40` ms.
                "send_frame_ms": skill["state_frame_ms"]["cast"],
                // KmMagic::PlaySound keys: 发出 plays on entering MAGIC_MOVE,
                // 爆炸 on entering MAGIC_BLOW, even when that state has no
                // image (KmMagic.cpp:937-947).
                "sounds": {
                    "cast": skill["sounds"]["cast"]["url"].as_str().map(asset_path),
                    "explode": skill["sounds"]["explode"]["url"].as_str().map(asset_path),
                },
                "stages": stages,
            }),
        );
    }

    // `KmGame::WeatherEffect` Init keys (GameMain.cpp 4472-4488): 运动,
    // 速度, 时间, 数量 and the 图像 frames of one `KmFallItem` layer.
    let mut weather_effects = Map::new();
    for weather in source["weather_effects"].as_array().into_iter().flatten() {
        let Some(id) = weather["id"].as_str() else {
            continue;
        };
        let image = &weather["image"];
        let frames: Vec<Value> = image["frames"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|frame| frame["url"].as_str())
            .map(|url| Value::String(asset_path(url)))
            .collect();
        weather_effects.insert(
            id.to_string(),
            json!({
                "motion": weather["motion"],
                "speed": weather["speed"],
                "duration_seconds": weather["duration_seconds"],
                "particle_count": weather["particle_count"],
                "w": image["width"],
                "h": image["height"],
                "cx": image["center_x"],
                "cy": image["center_y"],
                "frames": frames,
            }),
        );
    }

    let actor_effect_ids = source["actor_effects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|skill| skill["id"].as_str())
        .map(|id| Value::String(id.to_string()))
        .collect::<Vec<_>>();

    let mut status_icons = Map::new();
    for skill in source["skills"].as_array().into_iter().flatten() {
        if let (Some(id), Some(url)) = (skill["id"].as_str(), skill["icon"]["url"].as_str()) {
            status_icons.insert(id.to_string(), Value::String(asset_path(url)));
        }
    }
    for effect in source["ui"]["status"]["system"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let (Some(id), Some(url)) = (
            effect["effect_id"].as_str(),
            effect["frames"][0]["url"].as_str(),
        ) {
            status_icons.insert(id.to_string(), Value::String(asset_path(url)));
        }
    }

    json!({
        "frames": frames,
        "layout": layout,
        "geometry": source["ui"]["geometry"],
        "close": source["ui"]["close"]["frames"][0]["url"].as_str().map(asset_path),
        "presentations": presentations,
        "actor_effect_ids": actor_effect_ids,
        "weather_effects": weather_effects,
        "status": {
            "geometry": source["ui"]["status"]["geometry"],
            "icons": status_icons,
        },
    })
}

fn compact_cursors(source: &Value) -> Value {
    let cursors = source["cursors"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|cursor| {
            let frames = cursor["frames"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|frame| {
                    json!({
                        "url": frame["file"].as_str().map(|file| {
                            format!("assets/ui/cursors/{file}")
                        }),
                        "width": frame["width"],
                        "height": frame["height"],
                        "hotspot_x": frame["hotspot_x"],
                        "hotspot_y": frame["hotspot_y"],
                    })
                })
                .collect::<Vec<_>>();
            json!({
                "id": cursor["id"],
                "source_enum": cursor["source_enum"],
                "frames": frames,
                "sequence": cursor["sequence"],
                "step_durations_ms": cursor["step_durations_ms"],
            })
        })
        .collect::<Vec<_>>();
    json!({
        "schema_version": source["schema_version"],
        "cursors": cursors,
    })
}

fn write_json(output: &Path, value: &Value) {
    fs::write(
        output,
        serde_json::to_vec(value).expect("serialize compact manifest"),
    )
    .unwrap_or_else(|error| panic!("failed to write {}: {error}", output.display()));
}

fn write_dialogue_registry(output: &Path, manifest: &Value, cp936: &Value) {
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

    let mut source = String::new();
    writeln!(source, "pub const DIALOGUE_PORTRAITS: &[(&str, &str)] = &[").unwrap();
    for (path, url) in portraits {
        writeln!(source, "    ({path:?}, {url:?}),").unwrap();
    }
    writeln!(
        source,
        "];\n#[allow(dead_code)]\npub const DIALOGUE_GLYPHS: &[(u32, u16, u8)] = &["
    )
    .unwrap();
    for (codepoint, font_index, advance) in glyphs {
        writeln!(source, "    ({codepoint}, {font_index}, {advance}),").unwrap();
    }
    writeln!(source, "];").unwrap();
    fs::write(output, source)
        .unwrap_or_else(|error| panic!("failed to write {}: {error}", output.display()));
}

/// Map warrior skills whose source level data declares `大招 = 1..7`
/// (`levels[].timing.is_ultimate`) to their packaged player action name
/// (`"ultimate-01"`..`"ultimate-07"`, `KmNpc::GreatAction`).
fn write_warrior_ultimate_skills(skills_dir: &Path, output: &Path) {
    let warrior_dir = skills_dir.join("释家");
    println!("cargo:rerun-if-changed={}", warrior_dir.display());
    let mut entries: Vec<(String, u64)> = Vec::new();
    let dir = fs::read_dir(&warrior_dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", warrior_dir.display()));
    for entry in dir {
        let path = entry
            .unwrap_or_else(|error| panic!("failed to walk {}: {error}", warrior_dir.display()))
            .path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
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
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut source = String::from(
        "// Generated from data/skills/释家/*.json; do not edit.\n\
         pub fn warrior_ultimate_action(skill_id: &str) -> Option<&'static str> {\n\
             match skill_id {\n",
    );
    for (skill_id, id) in entries {
        writeln!(source, "        {skill_id:?} => Some(\"ultimate-{id:02}\"),").unwrap();
    }
    source.push_str("        _ => None,\n    }\n}\n");
    fs::write(output, source)
        .unwrap_or_else(|error| panic!("failed to write {}: {error}", output.display()));
}

/// `Music.ini` as exported to assets/audio/music/manifest.json: the title
/// track and each map's track (KmGame::PlayMusic), as typed Rust constants.
fn write_music_tracks(output: &Path, manifest: &Value) {
    let title = manifest["title"]
        .as_str()
        .unwrap_or_else(|| panic!("music manifest has no title track"));
    let tracks = manifest["tracks"]
        .as_object()
        .unwrap_or_else(|| panic!("music manifest has no tracks"));
    let maps = manifest["maps"]
        .as_object()
        .unwrap_or_else(|| panic!("music manifest has no maps"));
    for (map, track) in maps {
        let track = track
            .as_str()
            .unwrap_or_else(|| panic!("map {map} has no track"));
        assert!(
            tracks.contains_key(track),
            "map {map} names unknown track {track}"
        );
    }
    assert!(tracks.contains_key(title), "unknown title track {title}");
    let mut source = String::new();
    writeln!(source, "pub const TITLE_TRACK: &str = {title:?};").unwrap();
    writeln!(source, "pub const MAP_TRACKS: &[(&str, &str)] = &[").unwrap();
    for (map, track) in maps {
        writeln!(source, "    ({map:?}, {:?}),", track.as_str().unwrap()).unwrap();
    }
    writeln!(source, "];").unwrap();
    fs::write(output, source)
        .unwrap_or_else(|error| panic!("failed to write {}: {error}", output.display()));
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

/// `song12.fon` (the source `KmDotFont`) as the TrueType font every egui
/// text style and Bevy world label uses.
fn write_dot_font(output: &Path, fon_path: &Path, cp936: &Value) {
    let fon = fs::read(fon_path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", fon_path.display()));
    let font = dot_font_ttf::build(&fon, &source_font_glyphs(cp936))
        .unwrap_or_else(|error| panic!("failed to build dot font: {error}"));
    fs::write(output, font)
        .unwrap_or_else(|error| panic!("failed to write {}: {error}", output.display()));
}

fn write_source_font_registry(output: &Path, cp936: &Value) {
    let glyphs = source_font_glyphs(cp936);
    let mut source = String::from("pub const SOURCE_FONT_GLYPHS: &[(u32, u16, u8)] = &[\n");
    for (codepoint, font_index, advance) in glyphs {
        writeln!(source, "    ({codepoint}, {font_index}, {advance}),").unwrap();
    }
    source.push_str("];\n");
    fs::write(output, source)
        .unwrap_or_else(|error| panic!("failed to write {}: {error}", output.display()));
}

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets = manifest_dir.join("../assets");
    let asset_registry_path = assets.join("asset-registry.json");
    if !asset_registry_path.is_file() {
        panic!(
            "cannot build the graphical client (xlqy-bevy): {} is missing.\n\
             Original game art and manifests under `assets/` are excluded from the public repository.\n\
             Workspaces that build and test without `assets/`: `server/`, `client/crates/*` \
             (`cargo test --workspace --exclude xlqy-bevy`), `web-companion/`, `dist/`, `launcher/`, and `desktop/electron/`.",
            asset_registry_path.display()
        );
    }
    let hud_path = assets.join("ui/game-hud/manifest.json");
    let character_path = assets.join("ui/character-team/manifest.json");
    let items_path = assets.join("ui/items/manifest.json");
    let tasks_path = assets.join("ui/tasks/manifest.json");
    let trade_path = assets.join("ui/trade/manifest.json");
    let guild_path = assets.join("ui/guild/manifest.json");
    let friend_path = assets.join("ui/friend/manifest.json");
    let skills_path = assets.join("skills/manifest.json");
    let dialogue_path = assets.join("ui/dialogue/manifest.json");
    let cursors_path = assets.join("ui/cursors/manifest.json");
    let music_path = assets.join("audio/music/manifest.json");
    let dialogue_cp936_path = assets.join("ui/dialogue/font/cp936-map.json");
    let gathering_tables_path = assets.join("data/gathering-tables.json");
    let player_visual_path = assets.join("player/manifest.json");
    let mount_visual_path = manifest_dir.join("../data/items/mounts.json");
    for path in [
        &hud_path,
        &character_path,
        &items_path,
        &tasks_path,
        &trade_path,
        &guild_path,
        &friend_path,
        &skills_path,
        &dialogue_path,
        &cursors_path,
        &music_path,
        &dialogue_cp936_path,
        &asset_registry_path,
        &gathering_tables_path,
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    // Native and browser builds share one package renderer, so both carry the
    // typed player/mount declarations and the map index.
    for path in [&player_visual_path, &mount_visual_path] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let wrapper_schema_path = manifest_dir.join("../schema/protocol/wrapper.fbs");
    println!("cargo:rerun-if-changed={}", wrapper_schema_path.display());
    println!("cargo:rerun-if-changed={}", assets.join("maps").display());

    let hud = read_json(&hud_path);
    let character = read_json(&character_path);
    let items = read_json(&items_path);
    let tasks = read_json(&tasks_path);
    let trade = read_json(&trade_path);
    let guild = read_json(&guild_path);
    let friend = read_json(&friend_path);
    let skills = read_json(&skills_path);
    let dialogue = read_json(&dialogue_path);
    let cursors = read_json(&cursors_path);
    let dialogue_cp936 = read_json(&dialogue_cp936_path);
    let registry_source = fs::read(&asset_registry_path).unwrap_or_else(|error| {
        panic!("failed to read {}: {error}", asset_registry_path.display())
    });
    let mut registry = build_declaration::decode_registry(&registry_source)
        .unwrap_or_else(|error| panic!("invalid versioned asset registry: {error}"));
    build_aliases::merge_skill_aliases(&assets, &skills, &mut registry)
        .unwrap_or_else(|error| panic!("invalid skill icon aliases: {error}"));
    println!("cargo:rerun-if-changed={}", assets.join("items").display());
    build_aliases::merge_item_pictures(&assets, &mut registry)
        .and_then(|()| build_aliases::require_item_pictures(&assets, &registry))
        .unwrap_or_else(|error| panic!("invalid item pictures: {error}"));
    build_declaration::validate_package(&assets, &registry)
        .unwrap_or_else(|error| panic!("asset package failed validation: {error}"));
    // Cargo must revisit the exact files inspected by the build-time package
    // validators. Watching only the JSON declarations would otherwise let an
    // edited (or replaced) PNG bypass the next validation run.
    let mut inspected_assets: BTreeSet<PathBuf> = registry
        .values()
        .map(|relative| assets.join(relative))
        .collect();
    let output = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    write_warrior_ultimate_skills(
        &manifest_dir.join("../data/skills"),
        &output.join("warrior_ultimate_skills.rs"),
    );
    write_music_tracks(&output.join("music_tracks.rs"), &read_json(&music_path));
    build_peel_targets::write_typed_targets(
        &gathering_tables_path,
        &output.join("peel_targets.rs"),
    )
    .unwrap_or_else(|error| panic!("invalid peel targets: {error}"));
    build_declaration::write_typed_entries(&output.join("package_asset_registry.rs"), &registry)
        .unwrap_or_else(|error| panic!("failed to generate typed asset registry: {error}"));
    let player_sheets = native_player_declaration::write_typed_manifest(
        &player_visual_path,
        &assets,
        &output.join("native_player_manifest.rs"),
    )
    .unwrap_or_else(|error| panic!("invalid packaged player sprites: {error}"));
    inspected_assets.extend(
        player_sheets
            .into_iter()
            .map(|relative| assets.join(relative)),
    );
    let mount_sheets = native_mount_declaration::write_typed_manifest(
        &mount_visual_path,
        &assets,
        &output.join("native_mount_manifest.rs"),
    )
    .unwrap_or_else(|error| panic!("invalid packaged mount sprites: {error}"));
    inspected_assets.extend(
        mount_sheets
            .into_iter()
            .map(|relative| assets.join(relative)),
    );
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
    .unwrap_or_else(|error| panic!("invalid typed map package: {error}"));
    inspected_assets.extend(map_files);
    for path in inspected_assets {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    write_json(&output.join("ui_hud.json"), &compact_hud(&hud));
    write_json(
        &output.join("ui_windows.json"),
        &compact_windows(&character, &items, &tasks, &trade, &guild, &friend),
    );
    write_json(&output.join("ui_skills.json"), &compact_skills(&skills));
    write_json(&output.join("ui_cursors.json"), &compact_cursors(&cursors));
    write_dialogue_registry(
        &output.join("dialogue_registry.rs"),
        &dialogue,
        &dialogue_cp936,
    );
    write_source_font_registry(&output.join("source_font_registry.rs"), &dialogue_cp936);
    let dot_font_path = assets.join("ui/dialogue/font/song12.fon");
    println!("cargo:rerun-if-changed={}", dot_font_path.display());
    println!("cargo:rerun-if-changed=src/source_font/ttf");
    write_dot_font(&output.join("song12.ttf"), &dot_font_path, &dialogue_cp936);
    println!("cargo:rerun-if-changed=../build_support/enlarged_art.rs");
    println!("cargo:rerun-if-changed=../build_support/picture_size.rs");
    enlarged_art::write_list(
        &assets,
        &output.join("enlarged_art.rs"),
        &output.join("enlarged_layers.rs"),
    );
    // English variants of UI images with baked Chinese (i18n Phase 3).
    println!("cargo:rerun-if-changed=../build_support/ui_image_i18n.rs");
    ui_image_i18n::compile_for_build(
        &manifest_dir.join("../data/i18n/images/en.json"),
        "en",
        &assets,
        &output.join("ui_image_i18n_en.rs"),
    );
}
