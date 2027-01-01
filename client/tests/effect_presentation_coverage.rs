//! Every effect identity the server can emit has a client presentation in
//! `assets/skills/manifest.json`, or is listed there as absent from the
//! original package (`missing_actor_effect_ids` / `missing_enemy_skill_ids`).
//!
//! Emitted identities come from the server's declarations and code:
//! * task IR `AddEffect` / `AddEffectToMap` / `SendCommandToMap(天气效果)`
//!   arguments and `AddFirework` maxima (`效果/烟花/001..max`);
//! * monster template `magic_files` (NPC `KmMagic` casts);
//! * code-selected families: level-up `效果/升级/001-005`
//!   (session/level_effect, `GmRandom(1, 5)`), login `效果/出生/001-004`
//!   (session/spawn_effect, `GmRandom(1, 4)`) and item preparation
//!   `效果/聚气/001-003` (session/item_preparation, `GmRandom(1, 3)`);
//! * every `附加` attachment of an exported effect.

use std::{collections::BTreeSet, fs, path::Path};

use serde_json::Value;

fn read(relative: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    serde_json::from_str(&fs::read_to_string(&path).expect("read declaration"))
        .expect("valid declaration")
}

fn skill_id(virtual_path: &str) -> String {
    let mut value = virtual_path.trim().replace('/', "\\");
    value = value.trim_start_matches('\\').to_owned();
    if value.to_lowercase().starts_with("skill\\") {
        value = value[6..].to_owned();
    }
    if value.to_lowercase().ends_with(".txt") {
        value.truncate(value.len() - 4);
    }
    value.replace('\\', "/")
}

fn strings(value: &Value) -> impl Iterator<Item = &str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

fn collect_xlqy_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).expect("read scripts dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            collect_xlqy_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("xlqy") {
            out.push(path);
        }
    }
}

fn unescape_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn extract_quoted_args(call_args: &str) -> Vec<String> {
    let mut results = Vec::new();
    let chars: Vec<char> = call_args.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '"' {
            i += 1;
            let mut raw = String::new();
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    raw.push(chars[i]);
                    raw.push(chars[i + 1]);
                    i += 2;
                } else if chars[i] == '"' {
                    i += 1;
                    break;
                } else {
                    raw.push(chars[i]);
                    i += 1;
                }
            }
            results.push(unescape_quoted(&raw));
        } else {
            i += 1;
        }
    }
    results
}

fn emitted_ids() -> BTreeSet<String> {
    let mut script_files = Vec::new();
    let scripts_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/scripts");
    collect_xlqy_files(&scripts_root, &mut script_files);
    let mut ids = BTreeSet::new();
    let mut fireworks = 0i64;
    for path in script_files {
        let content = fs::read_to_string(&path).expect("read .xlqy");
        for line in content.lines() {
            let trimmed = line.trim();
            // Strip optional `@line ` prefix and trailing `@raw(...)`
            let stmt = trimmed
                .strip_prefix('@')
                .and_then(|rest| rest.split_once(' ').map(|(_, s)| s.trim()))
                .unwrap_or(trimmed);
            let stmt = stmt.split(" @raw(").next().unwrap_or(stmt).trim();
            let Some((host, rest)) = stmt.split_once('(') else {
                continue;
            };
            let Some(args_str) = rest.strip_suffix(')') else {
                continue;
            };
            match host {
                "AddEffect" | "AddEffectToMap" => {
                    let quoted = extract_quoted_args(args_str);
                    if quoted.len() == 1 {
                        ids.insert(skill_id(&quoted[0]));
                    }
                }
                "SendCommandToMap" => {
                    let quoted = extract_quoted_args(args_str);
                    if quoted.len() == 2 {
                        ids.insert(skill_id(&quoted[1]));
                    }
                }
                "AddFirework" => {
                    if let Ok(n) = args_str.trim().parse::<i64>() {
                        fireworks = fireworks.max(n);
                    }
                }
                _ => {}
            }
        }
    }
    ids.extend((1..=fireworks).map(|index| format!("效果/烟花/{index:03}")));
    for template in read("../data/monsters/templates.json")
        .as_array()
        .expect("templates")
    {
        ids.extend(
            strings(&template["magic_files"])
                .filter(|path| !path.trim().is_empty())
                .map(skill_id),
        );
    }
    ids.extend((1..=5).map(|index| format!("效果/升级/{index:03}")));
    ids.extend((1..=4).map(|index| format!("效果/出生/{index:03}")));
    ids.extend((1..=3).map(|index| format!("效果/聚气/{index:03}")));
    ids
}

const PRESENTATION_KEYS: [&str; 5] = [
    "skills",
    "observed_skills",
    "actor_effects",
    "map_effects",
    "weather_effects",
];

#[test]
fn every_emitted_effect_has_a_client_presentation_or_is_missing_in_the_original() {
    // Arrange
    let manifest = read("../assets/skills/manifest.json");
    let presented: BTreeSet<&str> = PRESENTATION_KEYS
        .iter()
        .flat_map(|key| manifest[*key].as_array().into_iter().flatten())
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    let missing: BTreeSet<&str> = strings(&manifest["missing_actor_effect_ids"])
        .chain(strings(&manifest["missing_enemy_skill_ids"]))
        .collect();
    let attached: BTreeSet<String> = manifest["actor_effects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["attached_effect_id"].as_str())
        .map(str::to_owned)
        .collect();

    // Act
    let uncovered: Vec<String> = emitted_ids()
        .into_iter()
        .chain(attached)
        .filter(|id| !presented.contains(id.as_str()) && !missing.contains(id.as_str()))
        .collect();

    // Assert
    assert!(
        uncovered.is_empty(),
        "effects without a client presentation: {uncovered:?}"
    );
}

#[test]
fn ids_listed_as_missing_really_have_no_presentation() {
    // Arrange
    let manifest = read("../assets/skills/manifest.json");
    let presented: BTreeSet<&str> = PRESENTATION_KEYS
        .iter()
        .flat_map(|key| manifest[*key].as_array().into_iter().flatten())
        .filter_map(|entry| entry["id"].as_str())
        .collect();

    // Act
    let contradictory: Vec<&str> = strings(&manifest["missing_actor_effect_ids"])
        .chain(strings(&manifest["missing_enemy_skill_ids"]))
        .filter(|id| presented.contains(id))
        .collect();

    // Assert
    assert!(
        contradictory.is_empty(),
        "listed missing but exported: {contradictory:?}"
    );
}

#[test]
fn login_spawn_effects_draw_both_source_layers() {
    // Arrange
    let manifest = read("../assets/skills/manifest.json");
    let effect = |id: &str| {
        manifest["actor_effects"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|entry| entry["id"] == id)
            .cloned()
    };

    // Act
    let layers: Vec<(Value, Value)> = (1..=4)
        .map(|index| {
            let upper = effect(&format!("效果/出生/{index:03}")).expect("upper layer");
            let lower = effect(&format!("效果/出生/{index:03}下")).expect("lower layer");
            (upper, lower)
        })
        .collect();

    // Assert
    for (index, (upper, lower)) in layers.iter().enumerate() {
        assert_eq!(
            upper["attached_effect_id"],
            format!("效果/出生/{:03}下", index + 1)
        );
        assert_eq!(
            (upper["position"].as_i64(), lower["position"].as_i64()),
            (Some(1), Some(0))
        );
        for layer in [upper, lower] {
            let frames = layer["images"]["fly"]["frames"]
                .as_array()
                .expect("fly frames");
            assert_eq!(
                frames.len() as u64,
                layer["images"]["fly"]["frame_count"].as_u64().unwrap()
            );
            for frame in frames {
                let file = frame["url"]
                    .as_str()
                    .unwrap()
                    .replace("/static/", "../assets/");
                let bytes =
                    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).expect("frame");
                assert_eq!(
                    bytes.len() as u64,
                    frame["bytes"].as_u64().unwrap(),
                    "pinned size"
                );
            }
        }
    }
}
