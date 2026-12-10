//! The character save as framework components (`kit-save`).
//!
//! Version 12 and earlier stored one flat `player` object. From now on a
//! character is saved as named components, each with its own version, so
//! one domain (the mailbox, the 挂机 state, …) can change its format without
//! a whole-save version bump. See `docs/design/kit-capabilities.md` §3.2.
//!
//! The split works on the flat JSON object that `PlayerState` serializes
//! to: every top-level key belongs to exactly one component, and joining
//! the components gives back the same object. Decoding joins them into the
//! version-12 shape and runs the existing validation and migrations, so the
//! rules for what a valid character is stay in one place.

use anyhow::{bail, Context, Result};
use kit_save::{SaveReader, SaveWriter};
use serde_json::{Map, Value};

/// Components other than `character`, with the top-level keys each owns.
/// `character` owns every key not listed here. A component is written only
/// when at least one of its keys is present, so keys that serde skips when
/// empty stay absent after a round trip.
const COMPONENTS: &[(&str, &[&str])] = &[
    ("inventory", &["inventory"]),
    ("skills", &["skills", "quick_skill_ids"]),
    ("assistant", &["assistant_profile"]),
    (
        "quests",
        &[
            "task_vars",
            "task_strings",
            "task_log",
            "task_state",
            "stage_skill_grant",
        ],
    ),
    ("dungeons", &["tower", "trials"]),
    ("event_log", &["event_log"]),
    ("welfare", &["welfare"]),
    ("mailbox", &["mailbox"]),
    ("afk", &["afk"]),
    ("goals", &["goals"]),
    ("equipment_progress", &["equipment_progress"]),
];

/// The component holding every key not owned by another component.
const CHARACTER: &str = "character";

/// Each component's current version. All start at 1; raise one together
/// with an upgrade step in [`upgrade`].
const fn current_version(_key: &str) -> u32 {
    1
}

/// Upgrade steps per component. None exist yet: every component is at its
/// first version.
fn upgrade(key: &str, from: u32, _data: &mut Value) -> std::result::Result<(), String> {
    Err(format!(
        "component '{key}' has no upgrade from version {from}"
    ))
}

/// Split a flat player object into a component save.
pub(super) fn encode(format: &str, player: Value, saved_at_unix_ms: u64) -> Result<String> {
    let Value::Object(mut flat) = player else {
        bail!("player did not serialize to an object");
    };
    let mut writer = SaveWriter::new(format);
    for (key, fields) in COMPONENTS {
        let mut data = Map::new();
        for field in *fields {
            if let Some(value) = flat.remove(*field) {
                data.insert((*field).into(), value);
            }
        }
        if !data.is_empty() {
            writer.put_value(key, current_version(key), Value::Object(data))?;
        }
    }
    writer.put_value(CHARACTER, current_version(CHARACTER), Value::Object(flat))?;
    Ok(writer.finish(saved_at_unix_ms))
}

/// A component save joined back into the version-12 envelope shape
/// (`{format, version, saved_at_unix_ms, player}`), and whether any
/// component was upgraded.
pub(super) fn decode_to_flat(
    value: Value,
    format: &str,
    flat_version: u32,
) -> Result<(Value, bool)> {
    let mut reader = SaveReader::from_value(value, format)?;
    let saved_at = reader.saved_at_unix_ms();
    let mut flat =
        take_object(&mut reader, CHARACTER, true)?.context("character component is required")?;
    if let Some(field) = flat.keys().find(|field| owner(field).is_some()) {
        bail!(
            "field '{field}' is in the character component but belongs to '{}'",
            owner(field).unwrap()
        );
    }
    for (key, fields) in COMPONENTS {
        let Some(data) = take_object(&mut reader, key, false)? else {
            continue;
        };
        for (field, value) in data {
            if !fields.contains(&field.as_str()) {
                bail!("component '{key}' holds unexpected field '{field}'");
            }
            if flat.insert(field.clone(), value).is_some() {
                bail!("field '{field}' appears in two components");
            }
        }
    }
    let upgraded = !reader.finish()?.is_empty();
    let mut envelope = Map::new();
    envelope.insert("format".into(), Value::from(format));
    envelope.insert("version".into(), Value::from(flat_version));
    envelope.insert("saved_at_unix_ms".into(), Value::from(saved_at));
    envelope.insert("player".into(), Value::Object(flat));
    Ok((Value::Object(envelope), upgraded))
}

fn take_object(
    reader: &mut SaveReader,
    key: &str,
    required: bool,
) -> Result<Option<Map<String, Value>>> {
    let current = current_version(key);
    let step = |from: u32, data: &mut Value| upgrade(key, from, data);
    let data = if required {
        Some(reader.take_value(key, current, step)?)
    } else {
        reader.take_value_opt(key, current, step)?
    };
    match data {
        None => Ok(None),
        Some(Value::Object(object)) => Ok(Some(object)),
        Some(_) => bail!("component '{key}' is not an object"),
    }
}

/// The component that owns a top-level player field, if not `character`.
fn owner(field: &str) -> Option<&'static str> {
    COMPONENTS
        .iter()
        .find(|(_, fields)| fields.contains(&field))
        .map(|(key, _)| *key)
}

/// For tools and tests that read stored saves: any stored save as the flat
/// version-12 envelope (`{format, version, saved_at_unix_ms, player}`).
/// A flat save comes back unchanged; writing the result back stores a flat
/// save, which the server reads and converts on the next load.
pub fn stored_save_as_flat_envelope(json: &str) -> Result<Value> {
    let value: Value = serde_json::from_str(json).context("parse stored save")?;
    if !kit_save::is_component_save(&value) {
        return Ok(value);
    }
    let format = value
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let (envelope, _) = decode_to_flat(value, &format, super::PLAYER_SAVE_VERSION)?;
    Ok(envelope)
}
