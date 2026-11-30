use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::model::{Layer, Manifest, MountVisual, RiderAction, RiderVisual};
use super::validate_layer::{exact_keys, layer, object, required, text, u32_field};

const PROFESSIONS: [&str; 3] = ["武士", "道士", "法师"];
const GENDERS: [&str; 2] = ["男", "女"];
const ACTIONS: [&str; 2] = ["骑站", "骑行"];

pub(super) fn manifest(value: &Value, assets_root: &Path) -> Result<Manifest, String> {
    let root = object(value, "mount manifest")?;
    exact_keys(
        root,
        &[
            "schema_version",
            "source_contract",
            "mounts",
            "visuals",
            "rider_visuals",
            "layer_orders",
        ],
        "mount manifest",
    )?;
    if u32_field(root, "schema_version", "mount manifest")? != 2 {
        return Err("unsupported mount manifest schema version".into());
    }
    let contract = object(
        required(root, "source_contract", "mount manifest")?,
        "source_contract",
    )?;
    exact_keys(
        contract,
        &[
            "base_speed",
            "item_kind",
            "item_list",
            "item_list_sha256",
            "max_speed",
            "min_speed",
            "mount_configs",
            "mounted_z_offset",
            "tick_ms",
        ],
        "source_contract",
    )?;
    if u32_field(contract, "mounted_z_offset", "source_contract")? != 60
        || u32_field(contract, "tick_ms", "source_contract")? != 40
    {
        return Err("source mounted offset or tick contract changed".into());
    }
    let source_mounts = required(root, "mounts", "mount manifest")?
        .as_array()
        .ok_or_else(|| "source mount inventory must be an array".to_owned())?;
    if source_mounts.len() != 30 {
        return Err("source mount inventory is incomplete".into());
    }
    let visuals = object(required(root, "visuals", "mount manifest")?, "visuals")?;
    let riders = object(
        required(root, "rider_visuals", "mount manifest")?,
        "rider_visuals",
    )?;
    let orders = object(
        required(root, "layer_orders", "mount manifest")?,
        "layer_orders",
    )?;
    if visuals.len() != 30 || riders.len() != 6 || orders.len() != 12 {
        return Err("source mount visual catalogue is incomplete".into());
    }
    let mut mounts = Vec::with_capacity(30);
    for profession in PROFESSIONS {
        for id in 1..=10_u32 {
            let key = format!("{profession}/{id:03}");
            let value = required(visuals, &key, "visuals")?;
            let visual = object(value, &key)?;
            exact_keys(visual, &["actions", "mount_id", "render_profession"], &key)?;
            if u32_field(visual, "mount_id", &key)? != id
                || text(visual, "render_profession", &key)? != profession
            {
                return Err(format!("{key}: source mount identity changed"));
            }
            let actions = object(required(visual, "actions", &key)?, &key)?;
            exact_keys(actions, &ACTIONS, &key)?;
            mounts.push(MountVisual {
                key,
                stand: layer(&actions["骑站"], assets_root, "mount/骑站")?,
                run: layer(&actions["骑行"], assets_root, "mount/骑行")?,
            });
        }
    }
    let mut rider_visuals = Vec::with_capacity(6);
    for profession in PROFESSIONS {
        for gender in GENDERS {
            let key = format!("{profession}/{gender}");
            let value = required(riders, &key, "rider_visuals")?;
            let rider = object(value, &key)?;
            exact_keys(rider, &["actions", "gender", "render_profession"], &key)?;
            if text(rider, "gender", &key)? != gender
                || text(rider, "render_profession", &key)? != profession
            {
                return Err(format!("{key}: source rider identity changed"));
            }
            let actions = object(required(rider, "actions", &key)?, &key)?;
            exact_keys(actions, &ACTIONS, &key)?;
            let stand_order = required(orders, &format!("{key}/骑站"), "layer_orders")?;
            let run_order = required(orders, &format!("{key}/骑行"), "layer_orders")?;
            rider_visuals.push(RiderVisual {
                key: key.clone(),
                stand: rider_action(&actions["骑站"], stand_order, assets_root, &key)?,
                run: rider_action(&actions["骑行"], run_order, assets_root, &key)?,
            });
        }
    }
    Ok(Manifest {
        mounts,
        riders: rider_visuals,
    })
}

fn rider_action(
    value: &Value,
    orders: &Value,
    assets_root: &Path,
    context: &str,
) -> Result<RiderAction, String> {
    let action = object(value, context)?;
    let keys: &[&str] = if action.contains_key("weapon_effect") {
        &["clothes", "weapon", "equipment_layers", "weapon_effect"]
    } else {
        &["clothes", "weapon", "equipment_layers"]
    };
    exact_keys(action, keys, context)?;
    let equipment = object(required(action, "equipment_layers", context)?, context)?;
    exact_keys(equipment, &["clothes", "weapon"], context)?;
    let orders = orders
        .as_array()
        .ok_or_else(|| format!("{context}: layer orders missing"))?;
    if orders.len() != 80 {
        return Err(format!("{context}: expected 80 layer orders"));
    }
    let mut parsed_orders = Vec::with_capacity(80);
    for order in orders {
        let order = order
            .as_str()
            .ok_or_else(|| format!("{context}: non-string layer order"))?;
        if order.len() != 3 || !order.bytes().all(|byte| matches!(byte, b'0'..=b'2')) {
            return Err(format!("{context}: invalid layer order"));
        }
        parsed_orders.push(order.to_owned());
    }
    Ok(RiderAction {
        clothes: layer(&action["clothes"], assets_root, "rider/clothes")?,
        weapon: layer(&action["weapon"], assets_root, "rider/weapon")?,
        equipment_clothes: equipment_layers(&equipment["clothes"], assets_root, context)?,
        equipment_weapons: equipment_layers(&equipment["weapon"], assets_root, context)?,
        weapon_effects: match action.get("weapon_effect") {
            Some(value) => super::validate_glow::weapon_effects(value, assets_root, context)?,
            None => BTreeMap::new(),
        },
        orders: parsed_orders,
    })
}

fn equipment_layers(
    value: &Value,
    assets_root: &Path,
    context: &str,
) -> Result<BTreeMap<u32, Layer>, String> {
    let entries = object(value, context)?;
    let mut parsed = BTreeMap::new();
    for (id, value) in entries {
        let number = id
            .parse::<u32>()
            .map_err(|_| format!("{context}: invalid equipment ID"))?;
        if number == 0 || number > 255 || id != &number.to_string() {
            return Err(format!("{context}: noncanonical equipment ID {id:?}"));
        }
        parsed.insert(number, layer(value, assets_root, context)?);
    }
    Ok(parsed)
}
