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

fn emitted_ids() -> BTreeSet<String> {
    let task_ir = read("../data/tasks/task_ir.json");
    let mut ids = BTreeSet::new();
    let mut fireworks = 0;
    for runtime in ["client_scripts", "server_scripts"] {
        let scripts = task_ir[runtime].as_array().expect("task IR scripts");
        for instruction in scripts
            .iter()
            .flat_map(|script| script["instructions"].as_array().into_iter().flatten())
            .filter(|instruction| instruction["source_vm_reachable"].as_bool() != Some(false))
        {
            let arguments = instruction["arguments"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let value = |index: usize| arguments.get(index).map(|argument| &argument["value"]);
            match (instruction["host_name"].as_str(), arguments.len()) {
                (Some("AddEffect" | "AddEffectToMap"), 1) => {
                    ids.extend(value(0).and_then(Value::as_str).map(skill_id));
                }
                (Some("SendCommandToMap"), 2) => {
                    ids.extend(value(1).and_then(Value::as_str).map(skill_id));
                }
                (Some("AddFirework"), 1) => {
                    fireworks = fireworks.max(value(0).and_then(Value::as_i64).unwrap_or(0));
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
