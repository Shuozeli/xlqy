//! Item, skill and character details of the phone snapshot. Their text is the
//! desktop's own hint text (`item_hint`, `skill_hint`), so the two clients
//! cannot disagree about what an item does.
use std::hash::{Hash, Hasher};

use serde_json::{json, Value};
use xlqy_core::{
    item_hint::{hint_lines, HintTone},
    tr,
};

use crate::ui;

/// Slot captions by equip-array index: the item kinds each slot accepts.
pub(crate) const EQUIP_LABELS: [&str; 10] = [
    "帽子", "佩戴", "戒指", "戒指", "护腕", "衣服", "鞋子", "武器", "坐骑", "宠物",
];

const WU_XING: [&str; 6] = ["无", "金", "木", "水", "火", "土"];

pub(crate) fn wu_xing_name(index: i64) -> &'static str {
    usize::try_from(index)
        .ok()
        .and_then(|index| WU_XING.get(index))
        .copied()
        .unwrap_or("无")
}

/// The desktop hint colours, with purple and blue lifted for a dark card.
fn tone_color(tone: HintTone) -> &'static str {
    const CLASS: [&str; 7] = [
        "#ffffff", "#32ff32", "#46aaff", "#e664e6", "#ffc800", "#fafa00", "#ff4d00",
    ];
    match tone {
        HintTone::White => "#ffffff",
        HintTone::Red => "#ff5046",
        HintTone::Yellow => "#ffff00",
        HintTone::Cyan => "#00ffff",
        HintTone::Blue => "#46aaff",
        HintTone::Green => "#32ff32",
        HintTone::Purple => "#e664e6",
        HintTone::Class(index) => CLASS[usize::from(index).min(6)],
        HintTone::Description => "#80ff80",
    }
}

/// `[[text, "#rrggbb"], …]`, top to bottom.
pub(crate) fn item_hint(tooltip: &ui::ItemTooltip) -> Value {
    hint_lines(tooltip)
        .into_iter()
        .map(|line| json!([line.text, tone_color(line.tone)]))
        .collect()
}

/// `[[text, "#rrggbb"], …]` for a skill, without its running cooldown: the
/// snapshot is rebuilt on change, not every second.
pub(crate) fn skill_hint(view: &ui::SkillView) -> Value {
    let mut view = view.clone();
    view.cooldown = 0;
    xlqy_core::skill_hint::lines(&view, true)
        .into_iter()
        .map(|(text, (r, g, b))| json!([text, format!("#{r:02x}{g:02x}{b:02x}")]))
        .collect()
}

/// Why the server (`skills.rs` `upgrade_skill`) would take no point now; a
/// level costs one free point, 本系点数 is a threshold. The first level has
/// further conditions that only the server knows, and it names them itself.
pub(crate) fn skill_point_refusal(
    world: &ui::WorldSnapshot,
    definition: &ui::SkillDef,
    view: &ui::SkillView,
) -> Option<String> {
    if !view.learned {
        return Some(tr!("还没学会").into());
    }
    if view.level >= view.max_level {
        return Some(tr!("已经满级").into());
    }
    if view.is_life {
        let missing = view
            .required_proficiency
            .filter(|need| view.proficiency < *need);
        if let Some(need) = missing {
            return Some(tr!("熟练度 {}/{}", view.proficiency, need));
        }
        return (world.char.live_pts <= 0).then(|| tr!("没有可用的生活点").into());
    }
    let (level, numen) = match &view.current_level {
        Some(current) => (current.req_level, current.req_numen),
        None => (definition.unlock_req_level, definition.unlock_req_numen),
    };
    if world.char.level < level {
        return Some(tr!("需要等级 {}", level));
    }
    if world.char.numen < numen {
        return Some(tr!("需要元神 {}", numen));
    }
    if let Some(current) = &view.current_level {
        if view.school_points < current.fight_point_cost {
            return Some(tr!(
                "需要本系点数 {}，现在 {}",
                current.fight_point_cost,
                view.school_points
            ));
        }
        if !view.current_req_skill_met {
            return Some(tr!(
                "需要 {} {}级",
                skill_name(world, &current.req_skill),
                current.req_skill_level
            ));
        }
    }
    (world.char.fight_pts <= 0).then(|| tr!("没有可用的战斗点").into())
}

/// A prerequisite names a skill by id or by name.
fn skill_name(world: &ui::WorldSnapshot, skill: &str) -> String {
    let known = world.skill_defs.iter().find(|def| def.skill_id == skill);
    known.map_or(skill, |def| def.name.as_str()).to_owned()
}

/// Why a skill has no place on the quick bar: the desktop's
/// `pick_refusal` in words that fit a touch screen.
pub(crate) fn skill_bind_refusal(view: &ui::SkillView) -> Option<&'static str> {
    xlqy_core::skill_view::pick_refusal(view)?;
    Some(match view.state {
        ui::SkillState::Unlearned => tr!("还没学会，学会并加点后才能放到快捷栏"),
        ui::SkillState::Life => tr!("生活技能在生活技能窗口中使用，不用放到快捷栏"),
        ui::SkillState::Passive if view.level > 0 => {
            tr!("被动技能加点后一直有效，不用放到快捷栏")
        }
        _ => tr!("加点后才能放到快捷栏"),
    })
}

/// A stat of `tooltip` as the hint counts it: an elemental or bonus value
/// only exists when the item carries its appearance flag.
fn stat_values(tooltip: &ui::ItemTooltip) -> Vec<(&'static str, i64)> {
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
/// item cannot be worn or its stats are still hidden.
pub(crate) fn equip_comparison(
    world: &ui::WorldSnapshot,
    item: &ui::ItemInstance,
    tooltip: Option<&ui::ItemTooltip>,
) -> Value {
    if !item.equippable || item.unidentified {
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

/// Everything an item hint depends on besides the item itself: the viewer
/// decides which requirements are red and what a potion restores.
pub(crate) fn hash_viewer<H: Hasher>(h: &mut H, world: &ui::WorldSnapshot) {
    let ch = &world.char;
    (ch.level, ch.numen, ch.str_, ch.cel, ch.body, ch.soul).hash(h);
    (ch.life[1], ch.thew[1], ch.mana[1]).hash(h);
    ch.prof.hash(h);
}

pub(crate) fn hash_items<H: Hasher>(h: &mut H, items: &[ui::ItemInstance]) {
    items.len().hash(h);
    for it in items {
        (
            it.i,
            &it.definition_id,
            &it.name,
            it.qty,
            it.enchant,
            it.wear,
            it.wear_max,
        )
            .hash(h);
        (
            it.bound,
            it.unidentified,
            it.quality,
            it.item_class,
            it.sale_price,
        )
            .hash(h);
        (
            it.wu_xing,
            it.appearance_flags,
            it.gem_count,
            it.expires_at_day,
        )
            .hash(h);
        (
            &it.pet_name,
            it.pet_level,
            it.pet_exp,
            it.pet_life,
            it.pet_faith,
        )
            .hash(h);
        (
            it.pet_spring_expires_day,
            it.pet_spring_heal,
            it.pet_aptitude,
            it.mount_tier,
        )
            .hash(h);
        for stack in &it.inlay_stacks {
            stack.text().hash(h);
        }
        for line in &it.refine_lines {
            line.text().hash(h);
        }
    }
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

fn pair(value: [i64; 2]) -> String {
    format!("{}/{}", value[0], value[1])
}

/// `[[label, value], …]` combat rows of the character and inspect pages.
#[allow(clippy::too_many_arguments)]
pub(crate) fn combat_rows(
    phys: [i64; 2],
    magic: [i64; 2],
    fire: [i64; 2],
    thunder: [i64; 2],
    ice: [i64; 2],
    poison: [i64; 2],
    accuracy: i64,
    dodge: i64,
    wu_xing: (i64, i64),
) -> Value {
    json!([
        ["物攻/物防", pair(phys)],
        ["法攻/法防", pair(magic)],
        ["火攻/火防", pair(fire)],
        ["电攻/电防", pair(thunder)],
        ["冰攻/冰防", pair(ice)],
        ["毒攻/毒防", pair(poison)],
        ["命中", accuracy.to_string()],
        ["闪避", dodge.to_string()],
        ["攻击五行", wu_xing_name(wu_xing.0)],
        ["防御五行", wu_xing_name(wu_xing.1)],
    ])
}

/// The player opened with 查看: identity, attributes when the server sent
/// them, and the ten worn items with their full hints.
pub(crate) fn inspected_player(
    user: &ui::UserData,
    project: impl Fn(&ui::ItemInstance) -> Value,
) -> Value {
    let names: Vec<&str> = user
        .equip
        .iter()
        .filter(|item| !item.name.is_empty())
        .map(|item| item.name.as_str())
        .collect();
    let attributes = if user.details_visible {
        json!([
            ["力量", user.strength.to_string()],
            ["敏捷", user.celerity.to_string()],
            ["体质", user.body.to_string()],
            ["精神", user.soul.to_string()],
            ["生命", pair(user.life)],
            ["体力", pair(user.thew)],
            ["法力", pair(user.mana)],
        ])
    } else {
        Value::Null
    };
    let combat = if user.details_visible {
        combat_rows(
            user.phys,
            user.magic,
            user.fire,
            user.thunder,
            user.ice,
            user.poison,
            user.accuracy,
            user.dodge,
            (user.attack_wu_xing, user.defend_wu_xing),
        )
    } else {
        Value::Null
    };
    let text = |value: &str| {
        if value.is_empty() {
            "无".to_owned()
        } else {
            value.to_owned()
        }
    };
    let rank = if user.rank > 0 {
        format!("全区第{}名", user.rank)
    } else {
        "没有排名".to_owned()
    };
    let (teacher, teacher_name) = if user.master.is_empty() && !user.prentice.is_empty() {
        ("徒弟", &user.prentice)
    } else {
        ("师傅", &user.master)
    };
    // What anyone may see; the rest needs 情侣 or a 天眼符.
    let profile = user.inspection_kind == ui::TeamInspectionKind::Unspecified;
    let identity = if profile {
        // A friend's 资料 answers with these fields only.
        json!([
            ["声望", user.fame.to_string()],
            ["好感", user.favor.to_string()],
            ["情侣", text(&user.partner)],
        ])
    } else {
        json!([
            ["经验", user.exp.to_string()],
            ["元神", user.numen.to_string()],
            ["声望", user.fame.to_string()],
            ["PK值", user.honor.to_string()],
            ["排名", rank],
            ["花名", text(&user.flower)],
            [
                if user.married { "配偶" } else { "情侣" },
                text(&user.partner)
            ],
            [teacher, text(teacher_name)],
        ])
    };
    let bag: Vec<Value> = user
        .bag
        .iter()
        .filter(|item| !item.name.is_empty())
        .map(&project)
        .collect();
    json!({
        "page": match user.inspection_kind {
            ui::TeamInspectionKind::Equipment => "equip",
            ui::TeamInspectionKind::Unspecified => "profile",
            _ => "state",
        },
        "identity": identity,
        "detailsVisible": user.details_visible,
        "bag": bag,
        "gold": user.gold,
        "name": user.name,
        "level": user.level,
        "prof": user.prof,
        "guild": user.guild,
        "fame": user.fame,
        "honor": user.honor,
        "favor": user.favor,
        "partner": user.partner,
        "location": user.location,
        "x": user.x,
        "y": user.y,
        "equipNames": names,
        "attributes": attributes,
        "combat": combat,
        "equip": equip_slots(&user.equip, project),
    })
}

#[cfg(test)]
#[path = "details_projection_tests.rs"]
mod tests;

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

/// The quest list in the desktop's groups: 未完成 first, then 已完成. A row is
/// `{label, depth}` for a heading or `{quest, depth}` for a quest index.
pub(crate) fn task_tree(quests: &[ui::Quest]) -> Vec<Value> {
    let quests: Vec<ui::QuestView> = quests
        .iter()
        .map(|quest| ui::QuestView {
            title: quest.title.clone(),
            status: quest.status.clone(),
            category: quest.category.clone(),
            hierarchy: quest.hierarchy.clone(),
            selected: false,
        })
        .collect();
    let mut rows = Vec::new();
    for (done, heading) in [
        (false, xlqy_core::tr!("未完成任务")),
        (true, xlqy_core::tr!("已完成任务")),
    ] {
        let group = xlqy_core::task_tree_rows(&quests, |quest| (quest.status == "已完成") == done);
        if group.is_empty() {
            continue;
        }
        rows.push(json!({ "label": heading, "depth": 0 }));
        rows.extend(group.into_iter().map(|row| match row {
            xlqy_core::TaskTreeRow::Node { depth, label, .. } => {
                json!({ "label": label, "depth": depth + 1 })
            }
            xlqy_core::TaskTreeRow::Quest { depth, index } => {
                json!({ "quest": index, "depth": depth + 1 })
            }
        }));
    }
    rows
}
