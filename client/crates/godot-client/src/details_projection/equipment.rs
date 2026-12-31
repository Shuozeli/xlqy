//! Worn equipment and the comparison with it.

use serde_json::{json, Value};

use crate::ui;

/// Slot captions by equip-array index: the item kinds each slot accepts.
pub(crate) const EQUIP_LABELS: [&str; 10] = [
    "帽子", "佩戴", "戒指", "戒指", "护腕", "衣服", "鞋子", "武器", "坐骑", "宠物",
];

/// A stat of `tooltip` as the hint counts it: an elemental or bonus value
/// only exists when the item carries its appearance flag.
pub(super) fn stat_values(tooltip: &ui::ItemTooltip) -> Vec<(&'static str, i64)> {
    let flagged = |bit: u32, value: i64| {
        if tooltip.appearance_flags & (1 << bit) == 0 {
            0
        } else {
            value
        }
    };
    let pet = tooltip.kind == ui::ItemKind::Pet;
    let element = |bit, value| if pet { value } else { flagged(bit, value) };
    vec![
        ("命中", tooltip.accuracy),
        ("闪避", tooltip.dodge),
        ("物攻", tooltip.attack[0]),
        ("物防", tooltip.defend[0]),
        ("法攻", tooltip.attack[1]),
        ("法防", tooltip.defend[1]),
        ("火攻", element(12, tooltip.attack[2])),
        ("电攻", element(13, tooltip.attack[3])),
        ("冰攻", element(14, tooltip.attack[4])),
        ("毒攻", element(15, tooltip.attack[5])),
        ("火防", element(16, tooltip.defend[2])),
        ("电防", element(17, tooltip.defend[3])),
        ("冰防", element(18, tooltip.defend[4])),
        ("毒防", element(19, tooltip.defend[5])),
        (
            "生命",
            if pet {
                tooltip.life
            } else {
                flagged(20, tooltip.life)
            },
        ),
        ("体力", flagged(21, tooltip.thew)),
        ("法力", flagged(22, tooltip.mana)),
        ("力量", flagged(0, tooltip.enhance[0])),
        ("敏捷", flagged(1, tooltip.enhance[1])),
        ("体质", flagged(2, tooltip.enhance[2])),
        ("精神", flagged(3, tooltip.enhance[3])),
        ("速度", tooltip.speed),
        ("幸运", tooltip.luck),
    ]
}

/// What changes when bag item `item` replaces the worn one, or null when the
/// item cannot be worn.
pub(crate) fn equip_comparison(
    world: &ui::WorldSnapshot,
    item: &ui::ItemInstance,
    tooltip: Option<&ui::ItemTooltip>,
) -> Value {
    if !item.equippable {
        return Value::Null;
    }
    // `equip_slot` of an item is its kind (0–8), not a slot (0–9).
    let Some(slot) = u8::try_from(item.equip_slot)
        .ok()
        .and_then(ui::EquipSlot::first_for_kind)
    else {
        return Value::Null;
    };
    let Some(tooltip) = tooltip else {
        return Value::Null;
    };
    let worn = world
        .equip
        .iter()
        .find(|worn| worn.i == i64::from(slot.to_idx()) && !worn.name.is_empty());
    let worn_tooltip = worn.and_then(|worn| ui::item_instance_tooltip(world, worn));
    let before = worn_tooltip.as_ref().map(stat_values);
    let deltas: Vec<Value> = stat_values(tooltip)
        .into_iter()
        .enumerate()
        .filter_map(|(index, (label, value))| {
            let diff = value - before.as_ref().map_or(0, |before| before[index].1);
            (diff != 0).then(|| json!({ "label": label, "diff": diff }))
        })
        .collect();
    let worn_name = worn.map_or_else(String::new, |worn| {
        if worn.enchant > 0 {
            format!("{} +{}", worn.name, worn.enchant)
        } else {
            worn.name.clone()
        }
    });
    json!({
        "hasEquipped": worn.is_some(),
        "equippedName": worn_name,
        "deltas": deltas,
    })
}

/// Ten captioned equipment slots, `project` turning a worn item into JSON.
pub(crate) fn equip_slots(
    items: &[ui::ItemInstance],
    project: impl Fn(&ui::ItemInstance) -> Value,
) -> Vec<Value> {
    EQUIP_LABELS
        .iter()
        .enumerate()
        .map(|(slot, label)| {
            let item = items
                .iter()
                .find(|it| it.i == slot as i64 && !it.name.is_empty());
            json!({ "slotIdx": slot, "label": label, "item": item.map(&project) })
        })
        .collect()
}

/// The 洗练 line colours: white, blue, purple, gold.
pub(crate) fn refine_color(
    tier: Option<xlqy_core::equipment_progression::RefineTier>,
) -> &'static str {
    use xlqy_core::equipment_progression::RefineTier;
    match tier {
        None => "#9aa4b0",
        Some(RefineTier::White) => "#ffffff",
        Some(RefineTier::Blue) => "#46aaff",
        Some(RefineTier::Purple) => "#e664e6",
        Some(RefineTier::Gold) => "#ffc800",
    }
}
