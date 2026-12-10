//! Ratchet: every actor is drawn with the images its original CHR names.
//!
//! `data/sprites/actor_visual_sources.json` records, per CHR, the `[衣服]`
//! images the original client loads (CHR and .Img resolved by name in the
//! .big archives, PACK_FIRST). It is regenerated offline by
//! `tools/audit_actor_visual_sources.py --write-declaration`, which also checks
//! the sheet pixels against those images. This test needs no original archives:
//! it maps every sheet the server would publish back to the manifest
//! `image_ref` it was exported from and requires it to be the original image.
//! It guards against alias/name fallbacks drawing one monster with another's
//! art (剧毒蜂 used to be served 双斧猪妖/猪精's \Npc\怪物\017 sheets).
#![cfg(test)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use super::*;

const DECLARATION: &str = "sprites/actor_visual_sources.json";
const MANIFESTS: [&str; 4] = ["enemies", "npcs", "pets", "summons"];
/// Template CHRs the original archives do not contain (typo'd or missing
/// files); they are served from a name/CHR fallback that cannot be checked.
const UNDECLARED_SERVED: [&str; 1] = ["chr:char/地图/华东/太湖湖底/黑暗龙女.ch"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VisualSources {
    schema_version: u32,
    #[allow(dead_code)]
    source: String,
    images_by_chr: BTreeMap<String, BTreeMap<String, String>>,
}

fn normalize_ref(value: &str) -> String {
    format!(
        "/{}",
        value.replace('\\', "/").trim_matches('/').to_lowercase()
    )
}

fn declaration(data: &Path) -> VisualSources {
    let raw = std::fs::read(data.join(DECLARATION)).expect("read actor visual source declaration");
    let sources: VisualSources =
        serde_json::from_slice(&raw).expect("valid actor visual source declaration");
    assert_eq!(
        sources.schema_version, 1,
        "unsupported actor visual source schema"
    );
    assert!(!sources.images_by_chr.is_empty());
    sources
}

/// `category/id` → normalized image_refs of every manifest layer using that sheet.
fn sheet_image_refs(assets: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let mut refs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for category in MANIFESTS {
        let raw = std::fs::read(assets.join(category).join("manifest.json")).expect("manifest");
        let manifest: serde_json::Value = serde_json::from_slice(&raw).expect("valid manifest");
        for visual in manifest["visuals"].as_object().expect("visuals").values() {
            let actions = visual["actions"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(_, a)| a);
            for layer in std::iter::once(visual).chain(actions) {
                let (Some(sheet), Some(image_ref)) =
                    (layer["sheet"].as_str(), layer["image_ref"].as_str())
                else {
                    continue;
                };
                if let Some((category, id)) = sheet_identity(sheet) {
                    refs.entry(format!("{category}/{id}"))
                        .or_default()
                        .insert(normalize_ref(image_ref));
                }
            }
        }
    }
    refs
}

fn mismatches(
    sprite: &SpriteDesc,
    want: &BTreeMap<String, String>,
    refs: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let layers = std::iter::once(("站立", &sprite.category, &sprite.id)).chain(
        sprite
            .actions
            .iter()
            .map(|action| (action.name.as_str(), &action.category, &action.id)),
    );
    layers
        .filter_map(|(action, category, id)| {
            let expected = want.get(action)?;
            let sheet = format!("{category}/{id}");
            let served = refs.get(&sheet).cloned().unwrap_or_default();
            (!served.contains(expected))
                .then(|| format!("{action}: served {sheet} {served:?}, original {expected}"))
        })
        .collect()
}

#[test]
fn template_visuals_match_original_chr_images() {
    // Arrange
    let Some(assets) = crate::map_transport::test_assets::optional_assets() else {
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let sources = declaration(&data);
    let refs = sheet_image_refs(&assets);
    let templates = crate::world::load_npc_templates(&data).expect("production NPC templates");
    let mut actors: Vec<(String, &str, String, String)> = templates
        .values()
        .filter(|template| !template.chr_file.trim().is_empty())
        .map(|template| {
            let kind = snap_entity_kind(template.entity_kind);
            (
                template.name.clone(),
                kind,
                template.name.clone(),
                template.chr_file.clone(),
            )
        })
        .filter(|(_, kind, _, _)| matches!(*kind, "enemy" | "npc" | "task"))
        .collect();
    actors.extend((1..=6).map(|index| {
        (
            format!("summon {index}"),
            "summon",
            String::new(),
            format!("/char/召唤/{index:03}.chr"),
        )
    }));

    // Act
    let mut failures = Vec::new();
    let mut undeclared = BTreeSet::new();
    for (label, kind, name, chr_file) in &actors {
        let Some(sprite) = super::sprite_catalogue::test_catalogue().resolve(kind, name, chr_file)
        else {
            continue;
        };
        let key = sprite_chr_key(chr_file);
        let Some(want) = sources.images_by_chr.get(&key) else {
            undeclared.insert(key);
            continue;
        };
        for problem in mismatches(&sprite, want, &refs) {
            failures.push(format!("{label} ({chr_file}) {problem}"));
        }
    }

    // Assert
    failures.sort();
    failures.dedup();
    assert!(
        failures.is_empty(),
        "{} actor layers are not drawn with their original CHR images:\n{}",
        failures.len(),
        failures.join("\n")
    );
    let expected_undeclared: BTreeSet<String> = UNDECLARED_SERVED
        .iter()
        .map(|key| key.to_string())
        .collect();
    assert_eq!(
        undeclared, expected_undeclared,
        "served CHRs missing from {DECLARATION}"
    );
}

#[test]
fn judufeng_uses_its_own_bee_art_not_the_boar_demon() {
    // Arrange
    let chr_file = "/char/地图/华东/天台山/剧毒蜂.chr";

    // Act
    let bee = super::sprite_catalogue::test_catalogue()
        .resolve("enemy", "剧毒蜂", chr_file)
        .expect("剧毒蜂 sprite");
    let boar = super::sprite_catalogue::test_catalogue()
        .resolve(
            "enemy",
            "双斧魔将",
            "/Char/地图/华中/桐柏山秘道/双斧猪妖.chr",
        )
        .expect("双斧魔将 sprite");

    // Assert
    assert_eq!(
        (bee.category.as_str(), bee.id.as_str()),
        ("pets", "dbdf57bf6a142ae835dc")
    );
    assert_ne!(bee.id, boar.id);
    assert_eq!(
        bee.actions.len(),
        4,
        "剧毒蜂 keeps its walk/attack/death sheets"
    );
}
