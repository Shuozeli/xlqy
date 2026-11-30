use std::path::Path;

use serde_json::Value;

use super::model::{Action, LayerKind, Manifest, Variant};
use super::validate_contract::source_contract;
use super::validate_layer::layer;
use super::validate_value::{allowed_keys, array, exact_keys, number, object, required};

const VARIANTS: &[&str] = &[
    "warrior-male",
    "warrior-female",
    "taoist-male",
    "taoist-female",
    "mage-male",
    "mage-female",
];
const ACTIONS: &[&str] = &[
    "站立",
    "跑步",
    "跳跃",
    "死亡",
    "法术",
    "攻01",
    "攻02",
    "打坐",
    "采矿",
    "采集",
    "抱拳",
    "跪拜",
    "睡觉",
    "吹笛子",
    "吹萧",
    "弹琴",
    "坐椅子",
    "打伞",
    "提灯笼",
];

const WARRIOR_ULTIMATE_ACTIONS: &[&str] = &[
    "ultimate-01",
    "ultimate-02",
    "ultimate-03",
    "ultimate-04",
    "ultimate-05",
    "ultimate-06",
    "ultimate-07",
];

pub(super) fn manifest(value: &Value, assets_root: &Path) -> Result<Manifest, String> {
    let root = object(value, "player manifest")?;
    allowed_keys(
        root,
        &["cloth_effects", "schema_version", "source_contract", "variants"],
        "player manifest",
    )?;
    if number(
        required(root, "schema_version", "player manifest")?,
        "schema_version",
    )? != 1
    {
        return Err("unsupported player manifest schema version".into());
    }
    source_contract(required(root, "source_contract", "player manifest")?)?;
    let variants = object(required(root, "variants", "player manifest")?, "variants")?;
    exact_keys(variants, VARIANTS, "variants")?;
    let mut parsed = Vec::with_capacity(VARIANTS.len());
    for &name in VARIANTS {
        let value = required(variants, name, "variants")?;
        parsed.push(variant(name, value, assets_root)?);
    }
    let cloth_effects = match root.get("cloth_effects") {
        Some(value) => super::validate_effect::cloth_effects(value, assets_root)?,
        None => Vec::new(),
    };
    Ok(Manifest {
        variants: parsed,
        cloth_effects,
    })
}

fn variant(name: &str, value: &Value, assets_root: &Path) -> Result<Variant, String> {
    let object = object(value, name)?;
    exact_keys(
        object,
        &[
            "actions",
            "profession",
            "profession_name",
            "sex",
            "sex_name",
            "source_profession",
        ],
        name,
    )?;
    let (profession, profession_name, source_profession) =
        match name.split_once('-').map(|entry| entry.0) {
            Some("warrior") => (1, "武士", 0),
            Some("taoist") => (2, "道士", 2),
            Some("mage") => (3, "法师", 1),
            _ => return Err(format!("{name}: unsupported profession")),
        };
    let (sex, sex_name) = if name.ends_with("-male") {
        (0, "男")
    } else {
        (1, "女")
    };
    if number(&object["profession"], name)? != profession
        || object["profession_name"].as_str() != Some(profession_name)
        || number(&object["source_profession"], name)? != source_profession
        || number(&object["sex"], name)? != sex
        || object["sex_name"].as_str() != Some(sex_name)
    {
        return Err(format!("{name}: variant source identity changed"));
    }
    let actions = super::validate_value::object(required(object, "actions", name)?, "actions")?;
    let mut expected_actions: Vec<&str> = ACTIONS.to_vec();
    if name.starts_with("warrior-") {
        expected_actions.extend_from_slice(WARRIOR_ULTIMATE_ACTIONS);
    }
    exact_keys(actions, &expected_actions, &format!("{name}.actions"))?;
    let mut parsed = Vec::with_capacity(expected_actions.len());
    for action_name in expected_actions {
        parsed.push(action(
            name,
            action_name,
            required(actions, action_name, "actions")?,
            assets_root,
        )?);
    }
    Ok(Variant {
        name: name.to_owned(),
        actions: parsed,
    })
}

fn action(variant: &str, name: &str, value: &Value, assets_root: &Path) -> Result<Action, String> {
    let context = format!("{variant}/{name}");
    let object = object(value, &context)?;
    allowed_keys(
        object,
        &[
            "equipment_layers",
            "frame_count",
            "frame_ms",
            "frames_per_direction",
            "interval",
            "layer_orders",
            "layers",
            "order_source",
            "order_source_sha256",
            "source_action_id",
            "source_behavior",
        ],
        &context,
    )?;
    for required_key in [
        "equipment_layers",
        "frame_count",
        "frames_per_direction",
        "layer_orders",
        "layers",
    ] {
        required(object, required_key, &context)?;
    }
    let interval = number(required(object, "interval", &context)?, &context)?;
    let frame_ms = number(required(object, "frame_ms", &context)?, &context)?;
    if interval
        .checked_add(2)
        .and_then(|ticks| ticks.checked_mul(40))
        != Some(frame_ms)
    {
        return Err(format!(
            "{context}: frame timing disagrees with source contract"
        ));
    }
    if let Some(source) = object.get("order_source") {
        if source.as_str().is_none_or(str::is_empty)
            || object
                .get("order_source_sha256")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
            || object.contains_key("source_action_id")
            || object.contains_key("source_behavior")
        {
            return Err(format!("{context}: invalid source order metadata"));
        }
    } else if object
        .get("source_action_id")
        .and_then(Value::as_u64)
        .is_none()
        || object
            .get("source_behavior")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        || object.contains_key("order_source_sha256")
    {
        return Err(format!("{context}: invalid synthetic order metadata"));
    }
    let frames_per_direction = number(&object["frames_per_direction"], &context)?;
    let frame_count = number(&object["frame_count"], &context)?;
    if !matches!(frames_per_direction, 1 | 10 | 12) || frame_count != frames_per_direction * 8 {
        return Err(format!("{context}: invalid 8-direction player frame count"));
    }
    let bases = super::validate_value::object(&object["layers"], &format!("{context}.layers"))?;
    allowed_keys(bases, &["clothes", "weapon", "shadow"], &context)?;
    if !bases.contains_key("clothes") {
        return Err(format!("{context}: no clothes layer"));
    }
    let mut base_layers = Vec::new();
    for kind in ["clothes", "weapon", "shadow"] {
        if let Some(value) = bases.get(kind) {
            base_layers.push((
                LayerKind::parse(kind)?,
                layer(
                    value,
                    assets_root,
                    variant,
                    frame_count,
                    frames_per_direction,
                )?,
            ));
        }
    }
    let equipment = super::validate_value::object(
        &object["equipment_layers"],
        &format!("{context}.equipment_layers"),
    )?;
    allowed_keys(equipment, &["clothes", "weapon", "weapon_effect"], &context)?;
    let equipment_kind = |name: &str| -> Result<_, String> {
        let Some(value) = equipment.get(name) else {
            return Ok(Vec::new());
        };
        let entries = super::validate_value::object(value, &format!("{context}.{name}"))?;
        let mut parsed = Vec::new();
        for (id, value) in entries {
            let number = id
                .parse::<u32>()
                .map_err(|_| format!("{context}: bad equipment id"))?;
            if number == 0 || number > 255 || id != &number.to_string() {
                return Err(format!("{context}: invalid equipment id {id:?}"));
            }
            parsed.push((
                number,
                layer(
                    value,
                    assets_root,
                    variant,
                    frame_count,
                    frames_per_direction,
                )?,
            ));
        }
        parsed.sort_by_key(|(id, _)| *id);
        Ok(parsed)
    };
    let clothes = equipment_kind("clothes")?;
    let weapons = equipment_kind("weapon")?;
    let weapon_effects = equipment_kind("weapon_effect")?;
    super::validate_effect::weapon_effect_classes(&weapon_effects, &context)?;
    let orders = array(&object["layer_orders"], &format!("{context}.layer_orders"))?;
    if orders.len() != frame_count as usize {
        return Err(format!(
            "{context}: layer order count differs from frame count"
        ));
    }
    let mut layer_orders = Vec::with_capacity(orders.len());
    for order in orders {
        let names = array(order, &format!("{context}.layer_order"))?;
        if names.is_empty() || names.len() > 3 {
            return Err(format!("{context}: invalid layer order width"));
        }
        let mut kinds = Vec::with_capacity(names.len());
        for name in names {
            let name = name
                .as_str()
                .ok_or_else(|| format!("{context}: non-string layer order"))?;
            let kind = LayerKind::parse(name)?;
            if !bases.contains_key(name) || kinds.contains(&kind) {
                return Err(format!("{context}: undeclared or duplicate layer in order"));
            }
            kinds.push(kind);
        }
        layer_orders.push(kinds);
    }
    Ok(Action {
        name: name.to_owned(),
        frames_per_direction,
        layer_orders,
        base_layers,
        clothes,
        weapons,
        weapon_effects,
    })
}
