//! Build-only parity with the server's skill-ID aliases for `/asset/{id}`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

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
