use super::*;

fn worn(slot: i64, name: &str, attack: i64) -> (ui::ItemInstance, ui::ItemDef) {
    let item = ui::ItemInstance {
        i: slot,
        definition_id: name.into(),
        name: name.into(),
        qty: 1,
        equippable: true,
        ..Default::default()
    };
    let def = ui::ItemDef {
        definition_id: name.into(),
        name: name.into(),
        kind: ui::ItemKind::Weapon,
        stats: ui::ItemStats {
            attack: [attack, 0, 0, 0, 0, 0],
            ..Default::default()
        },
        ..Default::default()
    };
    (item, def)
}

fn world_with_weapon() -> (ui::WorldSnapshot, ui::ItemInstance) {
    let mut world = ui::WorldSnapshot::default();
    // Slot 6 is the shoes, 7 the weapon; the kind number of a weapon is 6.
    let (shoes, shoes_def) = worn(6, "布鞋", 1);
    let (sword, sword_def) = worn(7, "旧剑", 30);
    let (mut candidate, candidate_def) = worn(0, "新剑", 50);
    candidate.equip_slot = 6;
    world.equip = vec![shoes, sword];
    world.item_defs = vec![shoes_def, sword_def, candidate_def].into();
    (world, candidate)
}

#[test]
fn a_weapon_is_compared_with_the_worn_weapon_not_the_shoes() {
    let (world, candidate) = world_with_weapon();
    let tooltip = ui::item_instance_tooltip(&world, &candidate);

    let card = equip_comparison(&world, &candidate, tooltip.as_ref());

    assert_eq!(card["equippedName"], "旧剑");
    assert_eq!(card["deltas"], json!([{ "label": "物攻", "diff": 20 }]));
}

#[test]
fn an_unidentified_item_gives_no_comparison() {
    let (world, mut candidate) = world_with_weapon();
    candidate.unidentified = true;
    let tooltip = ui::item_instance_tooltip(&world, &candidate);

    let card = equip_comparison(&world, &candidate, tooltip.as_ref());

    assert_eq!(card, Value::Null);
}

#[test]
fn an_element_the_item_does_not_carry_is_not_compared() {
    let tooltip = ui::ItemTooltip {
        kind: ui::ItemKind::Weapon,
        attack: [0, 0, 40, 60, 0, 0],
        appearance_flags: 1 << 13,
        ..Default::default()
    };

    let values = stat_values(&tooltip);

    assert!(values.contains(&("火攻", 0)));
    assert!(values.contains(&("电攻", 60)));
}

#[test]
fn a_pet_hint_names_its_level_experience_and_loyalty() {
    let tooltip = ui::ItemTooltip {
        name: "雪刃虎".into(),
        kind: ui::ItemKind::Pet,
        pet_level: 40,
        pet_exp: 5,
        pet_faith: 85,
        wu_xing: 4,
        ..Default::default()
    };

    let text = item_hint(&tooltip).to_string();

    for expected in ["等级 40", "经验 5/", "忠诚度 85/100", "五行属性 火"] {
        assert!(text.contains(expected), "{expected} missing from {text}");
    }
}

fn learned_skill() -> ui::SkillView {
    let def = ui::SkillDef {
        skill_id: "s".into(),
        max_level: 10,
        levels: vec![
            ui::SkillLevel {
                fight_point_cost: 30,
                ..Default::default()
            };
            10
        ],
        ..Default::default()
    };
    let world = ui::WorldSnapshot {
        skills: vec![ui::SkillEntry {
            skill_id: "s".into(),
            level: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    xlqy_core::skill_view::skill_view(&world, &def)
}

#[test]
fn school_points_are_a_threshold_and_a_level_costs_one_point() {
    let mut world = ui::WorldSnapshot::default();
    world.char.fight_pts = 1;
    let mut view = learned_skill();

    view.school_points = 29;
    let below = skill_can_take_point(&world, &view);
    view.school_points = 30;
    let reached = skill_can_take_point(&world, &view);

    assert_eq!((below, reached), (false, true));
}

#[test]
fn hidden_attributes_of_another_player_are_not_shown_as_zero() {
    let user = ui::UserData {
        name: "路人".into(),
        ..Default::default()
    };

    let shown = inspected_player(&user, |item| json!(item.name));

    assert_eq!(shown["attributes"], Value::Null);
    assert_eq!(shown["combat"], Value::Null);
    assert_eq!(shown["equip"][0]["label"], "帽子");
}

#[test]
fn visible_attributes_and_bag_of_another_player_are_listed() {
    let user = ui::UserData {
        name: "路人".into(),
        inspection_kind: ui::TeamInspectionKind::Equipment,
        details_visible: true,
        strength: 12,
        fire: [3, 4],
        bag: vec![worn(5, "布鞋", 1).0],
        ..Default::default()
    };

    let shown = inspected_player(&user, |item| json!(item.name));

    assert_eq!(shown["page"], "equip");
    assert_eq!(shown["attributes"][0], json!(["力量", "12"]));
    assert_eq!(shown["combat"][2], json!(["火攻/火防", "3/4"]));
    assert_eq!(shown["bag"], json!(["布鞋"]));
}
