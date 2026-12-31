//! The page of another player.

use serde_json::{json, Value};

use super::{equipment::equip_slots, wu_xing_name};
use crate::ui;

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
