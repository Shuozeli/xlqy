use serde_json::Value;

use super::validate_value::{array, exact_keys, number, object, required};

pub(super) fn source_contract(value: &Value) -> Result<(), String> {
    let object = object(value, "source_contract")?;
    exact_keys(
        object,
        &[
            "archive",
            "equipment_visual_ids",
            "directions",
            "source_tick_ms",
            "frame_rule",
            "layer_indices",
            "action_fallbacks",
        ],
        "source_contract",
    )?;
    if number(
        required(object, "directions", "source_contract")?,
        "directions",
    )? != 8
        || number(
            required(object, "source_tick_ms", "source_contract")?,
            "source_tick_ms",
        )? != 40
        || required(object, "archive", "source_contract")?.as_str()
            != Some("originalxlqy2/extracted_big")
        || required(object, "frame_rule", "source_contract")?.as_str()
            != Some("KmObj::NextFrame advances when timer++ > interval")
    {
        return Err("player source contract changed".into());
    }
    let ids = array(
        required(object, "equipment_visual_ids", "source_contract")?,
        "equipment_visual_ids",
    )?;
    if ids.len() != 11
        || ids
            .iter()
            .enumerate()
            .any(|(index, value)| value.as_str() != Some(format!("{:03}", index + 1).as_str()))
    {
        return Err("player equipment visual IDs changed".into());
    }
    let indices = super::validate_value::object(
        required(object, "layer_indices", "source_contract")?,
        "layer_indices",
    )?;
    exact_keys(indices, &["0", "1"], "layer_indices")?;
    if indices["0"].as_str() != Some("clothes") || indices["1"].as_str() != Some("weapon") {
        return Err("player source layer indices changed".into());
    }
    let fallback = super::validate_value::object(
        required(object, "action_fallbacks", "source_contract")?,
        "action_fallbacks",
    )?;
    exact_keys(fallback, &["受伤"], "action_fallbacks")?;
    if fallback["受伤"].as_str() != Some("站立") {
        return Err("player source action fallback changed".into());
    }
    Ok(())
}
