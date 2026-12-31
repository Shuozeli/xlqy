//! Build-only additions to the asset registry: the server's skill-ID aliases
//! for `/asset/{id}`, and item pictures that the registry does not name yet.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

/// The number of every item picture an original client has. No art, so that a
/// build with an art folder that lacks one of them stops instead of shipping.
const ITEM_PICTURES: &str = include_str!("../../../../../build_support/item_picture_ids.txt");

/// Every `items/<16 hex digits>.png` of the art folder is the picture of the item
/// visual with that number. Original pictures that were found after the registry
/// was written need only be put there.
pub fn merge_item_pictures(
    assets_dir: &Path,
    entries: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let files = std::fs::read_dir(assets_dir.join("items"))
        .map_err(|error| format!("the item pictures can not be listed: {error}"))?;
    for file in files {
        let name = file.map_err(|error| error.to_string())?.file_name();
        let Some(number) = name.to_str().and_then(|name| name.strip_suffix(".png")) else {
            continue;
        };
        if number.len() == 16
            && number
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            let picture = format!("items/{number}.png");
            entries
                .entry(format!("item-visual/{number}"))
                .or_insert(picture);
        }
    }
    Ok(())
}

/// Fails when the art folder lacks a picture of the list.
pub fn require_item_pictures(
    assets_dir: &Path,
    entries: &BTreeMap<String, String>,
) -> Result<(), String> {
    let lacking: Vec<_> = ITEM_PICTURES
        .lines()
        .filter(|number| {
            let picture = entries.get(&format!("item-visual/{number}"));
            !picture.is_some_and(|picture| assets_dir.join(picture).is_file())
        })
        .collect();
    if lacking.is_empty() {
        return Ok(());
    }
    let (count, folder) = (lacking.len(), assets_dir.join("items"));
    Err(format!(
        "{count} original item pictures are not in {}: {}",
        folder.display(),
        lacking.join(", ")
    ))
}

fn resolved_url<'a>(entry: &'a Value) -> Result<Option<&'a str>, String> {
    let icon = &entry["icon"];
    if icon["status"] == "resolved" {
        return icon["url"]
            .as_str()
            .map(Some)
            .ok_or_else(|| "resolved skill icon has no URL".into());
    }
    for stage in ["fly", "cast", "explode"] {
        let image = &entry["images"][stage];
        if image["status"] == "resolved" {
            return image["frames"][0]["url"]
                .as_str()
                .map(Some)
                .ok_or_else(|| format!("resolved skill {stage} frame has no URL"));
        }
    }
    Ok(None)
}

pub fn merge_skill_aliases(
    assets_dir: &Path,
    manifest: &Value,
    entries: &mut BTreeMap<String, String>,
) -> Result<usize, String> {
    if manifest["schema_version"].as_u64() != Some(8) {
        return Err("unsupported skill icon manifest schema version".into());
    }
    let skills = manifest["skills"]
        .as_array()
        .ok_or_else(|| "skill icon manifest has no skills array".to_owned())?;
    // Monster skills (`observed_skills`) and the `NewSysSkill` flag icons are
    // drawn by the top-left status strip through the same `/asset/{id}` route.
    let observed = manifest["observed_skills"].as_array().into_iter().flatten();
    let mut candidates = Vec::new();
    for entry in skills.iter().chain(observed) {
        let id = entry["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| "skill icon manifest has an empty or invalid skill ID".to_owned())?;
        candidates.push((id, resolved_url(entry)?));
    }
    for icon in manifest["ui"]["status"]["system"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let id = icon["effect_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| "status icon has an empty or invalid effect ID".to_owned())?;
        let url = (icon["status"] == "resolved")
            .then(|| icon["frames"][0]["url"].as_str())
            .flatten();
        candidates.push((id, url));
    }
    let mut added = 0;
    let mut seen = BTreeSet::new();
    for (id, url) in candidates {
        if !seen.insert(id) {
            return Err(format!("duplicate skill icon alias ID {id:?}"));
        }
        let Some(url) = url else {
            continue;
        };
        let relative = url
            .strip_prefix("/static/")
            .filter(|path| path.starts_with("skills/"))
            .ok_or_else(|| format!("skill {id:?} has a non-package icon URL"))?;
        if !assets_dir.join(relative).is_file() {
            return Err(format!("skill {id:?} icon is missing from the package"));
        }
        match entries.get(id) {
            Some(existing) if existing == relative => {}
            Some(_) => return Err(format!("skill {id:?} conflicts with asset registry")),
            None => {
                entries.insert(id.to_owned(), relative.to_owned());
                added += 1;
            }
        }
    }
    Ok(added)
}

#[cfg(test)]
#[path = "build_aliases_tests.rs"]
mod tests;
