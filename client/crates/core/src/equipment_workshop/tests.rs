use std::sync::Arc;

use crate::activity_hub::ActivityTab;
use crate::craft_start::ENHANCE_ACTION;
use crate::equipment_upgrade::{EquipmentUpgradeMode, EquipmentUpgradePreview, EquipmentUpgradeReply};
use crate::event::ServerAction;
use crate::model::{EquipSlot, SlotRef, UiModel, WindowId};
use crate::world::{ItemDef, ItemInstance, WorldSnapshot};

use super::staging::take_auto_select;
use super::update::take_ouyezi_shortcut;
use super::{
    dispatch_workshop, enhance_preview, view, EquipmentWorkshopUiEvent, WorkshopTab,
};

fn weapon(slot_i: i64, item_class: i64, enchant: i64) -> ItemInstance {
    ItemInstance {
        i: slot_i,
        definition_id: "item/weapon/shuangming".into(),
        name: "霜冥刃".into(),
        equippable: true,
        equip_slot: i64::from(EquipSlot::Weapon.to_idx()),
        item_class,
        enchant,
        qty: 1,
        ..ItemInstance::default()
    }
}

fn world_with_weapon() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.level = 70;
    world.char.gold = 500_000;
    world.char.numen = 50_000;
    world.item_defs = Arc::new(vec![ItemDef {
        definition_id: "item/weapon/shuangming".into(),
        name: "霜冥刃".into(),
        req: crate::item_catalogue::ItemReq {
            level: 60,
            ..Default::default()
        },
        ..ItemDef::default()
    }]);
    world.equip.push(weapon(i64::from(EquipSlot::Weapon.to_idx()), 3, 5));
    world.bag.push(ItemInstance {
        i: 0,
        name: "强化宝石".into(),
        qty: 20,
        ..ItemInstance::default()
    });
    world.bag.push(ItemInstance {
        i: 1,
        name: "强化幸运符".into(),
        qty: 2,
        ..ItemInstance::default()
    });
    world.bag.push(ItemInstance {
        i: 2,
        name: "强化保护".into(),
        qty: 1,
        ..ItemInstance::default()
    });
    world.equipment_upgrade.receive(EquipmentUpgradeReply::Preview(
        EquipmentUpgradePreview::default(),
    ));
    world.equipment_workshop.on_opened(true);
    world
}

#[test]
fn opening_workshop_auto_stages_weapon_and_closing_restores_it() {
    let mut model = UiModel::default();
    let mut world = world_with_weapon();

    // Auto-select moves worn weapon into LifeSkill(0)
    let auto = take_auto_select(&mut world);
    assert_eq!(
        auto,
        Some(ServerAction::MoveItem {
            from: SlotRef::Equip(EquipSlot::Weapon),
            to: SlotRef::LifeSkill(0),
        })
    );
    // Simulate server inventory update moving it to craft[0]
    let item = world.equip.remove(0);
    world.craft.push(ItemInstance { i: 0, ..item });

    let v = view(&world).expect("workshop view");
    assert_eq!(v.equipped_items.len(), 1);
    assert!(v.equipped_items[0].selected);
    assert_eq!(v.selected_item.as_ref().unwrap().origin_label, "穿戴中");

    // Closing restores worn weapon back to Equip(Weapon)
    let out = dispatch_workshop(&mut model, EquipmentWorkshopUiEvent::Close, &mut world);
    assert!(out.contains(&ServerAction::MoveItem {
        from: SlotRef::LifeSkill(0),
        to: SlotRef::Equip(EquipSlot::Weapon),
    }));
    assert!(!world.equipment_upgrade.open);
    assert!(world.equipment_workshop.staged_origin.is_none());
}

/// The numbers a player sees before a try are the ones the server uses.
#[test]
fn every_star_costs_and_risks_what_the_server_says() {
    // Arrange
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/items/enhancement_rules.json");
    let rules = std::fs::read_to_string(path).expect("the rules");
    let rules: serde_json::Value = serde_json::from_str(&rules).expect("JSON");
    let rules = rules["rules_by_star"].as_array().expect("a list");

    // Act
    let shown = super::enhance_preview::RULES_BY_STAR
        .map(|(gems, gold, numen, success, drop)| serde_json::json!([gems, gold, numen, success, drop]));

    // Assert
    for (star, shown) in shown.iter().enumerate() {
        let rule = &rules[star];
        let expected = serde_json::json!([
            rule["gem_quantity"],
            rule["gold_factor"],
            rule["numen_factor"],
            rule["success_percent"],
            rule["failure_regress"]
        ]);
        assert_eq!(shown, &expected, "star {star}");
    }
}

#[test]
fn enhance_preview_matches_server_table_and_charms() {
    let mut world = world_with_weapon();
    let item = world.equip.remove(0);
    world.craft.push(ItemInstance { i: 0, ..item });

    let p = enhance_preview(&world);
    assert!(p.can_enhance);
    assert_eq!(p.current_star, 5);
    assert_eq!(p.star_cap, 7);
    assert_eq!(p.gems_required, 1);
    // 180 * 60 * 3 = 32_400 gold, 6 * 60 * 3 = 1_080 numen
    assert_eq!(p.gold_required, 32_400);
    assert_eq!(p.numen_required, 1_080);
    // Base 60% + 10% luck charm = 70%; protect charm zeroes fail drop
    assert_eq!(p.base_success_pct, 60);
    assert_eq!(p.effective_success_pct, 70);
    assert_eq!(p.base_fail_drop, 2);
    assert_eq!(p.effective_fail_drop, 0);
}

fn pet(enchant: i64) -> ItemInstance {
    ItemInstance {
        i: i64::from(EquipSlot::Pet.to_idx()),
        definition_id: "item/pet/snowblade".into(),
        name: "雪刃虎".into(),
        equippable: true,
        equip_slot: 8, // the source item kind, as the wire sends it
        item_class: 4,
        pet_level: 80,
        pet_faith: 220,
        enchant,
        qty: 1,
        ..ItemInstance::default()
    }
}

#[test]
fn a_pet_is_enhanced_at_its_own_level() {
    // Arrange
    let mut world = world_with_weapon();
    world.char.gold = 10_000_000;
    world.pet_star_cap = 16;
    world.craft = vec![ItemInstance { i: 0, ..pet(4) }];

    // Act
    let preview = enhance_preview(&world);

    // Assert: level 80 at faith 220 counts as 10.
    assert!(preview.can_enhance, "{}", preview.refusal_reason);
    assert_eq!((preview.star_cap, preview.gold_required), (16, 150 * 10 * 4));
}

#[test]
fn a_pet_stops_where_the_server_says_and_at_eleven_when_it_does_not() {
    // Arrange: what the server says, and a pet with that many stars; the
    // last one was enhanced while the limit was higher.
    let mut world = world_with_weapon();
    let cases = [(16, 16), (13, 13), (0, 11), (11, 14)];
    let mut answers = Vec::new();

    // Act
    for (said, stars) in cases {
        world.pet_star_cap = said;
        world.craft = vec![ItemInstance { i: 0, ..pet(stars) }];
        let preview = enhance_preview(&world);
        answers.push((preview.can_enhance, preview.current_star, preview.refusal_reason));
    }

    // Assert
    let full = |cap: u8| format!("已达到当前品类最高强化星级（{cap}★）");
    assert_eq!(answers, [(false, 16, full(16)), (false, 13, full(13)), (false, 11, full(11)), (false, 14, full(11))]);
}

#[test]
fn the_class_of_a_pet_limits_it_too() {
    // Arrange
    let mut world = world_with_weapon();
    world.pet_star_cap = 16;

    // Act
    let caps = [1, 2, 3, 4].map(|item_class| super::star_cap(&world, &ItemInstance { item_class, ..pet(0) }));

    // Assert
    assert_eq!(caps, [3, 5, 7, 16]);
}

#[test]
fn pets_are_listed_on_the_enhance_tab_only() {
    // Arrange
    let mut world = world_with_weapon();
    world.equip.push(pet(4));
    world.bag.push(ItemInstance { i: 5, ..pet(0) });
    let pet_slot = SlotRef::Equip(EquipSlot::Pet);

    // Act
    let mut listed = Vec::new();
    for tab in [WorkshopTab::Enhance, WorkshopTab::Refine] {
        world.equipment_workshop.active_tab = tab;
        let view = view(&world).expect("workshop view");
        listed.push((
            view.equipped_items.iter().any(|row| row.slot == pet_slot),
            view.bag_items.iter().any(|row| row.slot == SlotRef::Bag(5)),
        ));
    }

    // Assert
    assert_eq!(listed, [(true, true), (false, false)]);
}

#[test]
fn closing_after_upgrade_above_player_level_falls_back_to_free_bag_slot() {
    let mut model = UiModel::default();
    let mut world = world_with_weapon();
    world.char.level = 55; // below item's required_level 60
    let item = world.equip.remove(0);
    world.craft.push(ItemInstance { i: 0, ..item });
    world.equipment_workshop.staged_origin = Some(SlotRef::Equip(EquipSlot::Weapon));

    let out = dispatch_workshop(&mut model, EquipmentWorkshopUiEvent::Close, &mut world);
    assert!(out.contains(&ServerAction::MoveItem {
        from: SlotRef::LifeSkill(0),
        to: SlotRef::Bag(3), // 0, 1, 2 are occupied by gems/charms
    }));
}

#[test]
fn jumping_to_material_source_restores_item_and_opens_activity_hub_tab() {
    let mut model = UiModel::default();
    let mut world = world_with_weapon();
    let item = world.equip.remove(0);
    world.craft.push(ItemInstance { i: 0, ..item });
    world.equipment_workshop.staged_origin = Some(SlotRef::Equip(EquipSlot::Weapon));

    let out = dispatch_workshop(
        &mut model,
        EquipmentWorkshopUiEvent::JumpMaterialSource(ActivityTab::Dungeon),
        &mut world,
    );
    assert!(!world.equipment_upgrade.open);
    assert!(model.is_open(WindowId::ActivityHub));
    assert_eq!(model.activity_hub.active_tab, ActivityTab::Dungeon);
    assert!(out.contains(&ServerAction::MoveItem {
        from: SlotRef::LifeSkill(0),
        to: SlotRef::Equip(EquipSlot::Weapon),
    }));
}

#[test]
fn tab_switches_emit_matching_server_requests_and_enhance_once_uses_enhance_action() {
    let mut model = UiModel::default();
    let mut world = world_with_weapon();

    let forge = dispatch_workshop(
        &mut model,
        EquipmentWorkshopUiEvent::SelectTab(WorkshopTab::Forge),
        &mut world,
    );
    assert_eq!(world.equipment_upgrade.mode, EquipmentUpgradeMode::ForgeArtifact);
    assert!(!forge.is_empty());

    let enhance = dispatch_workshop(
        &mut model,
        EquipmentWorkshopUiEvent::EnhanceOnce,
        &mut world,
    );
    assert_eq!(
        enhance,
        vec![ServerAction::Craft {
            action: ENHANCE_ACTION,
            recipe: String::new(),
            quantity: 1,
        }]
    );
}

#[test]
fn pity_parser_tracks_server_system_messages() {
    let mut world = world_with_weapon();
    world
        .equipment_workshop
        .observe_system_line("强化保底：140/200（满了下一次强化必定成功）");
    assert_eq!(world.equipment_workshop.enhance_pity, Some(140));
    world
        .equipment_workshop
        .observe_system_line("恭喜你，强化成功！");
    assert_eq!(world.equipment_workshop.enhance_pity, Some(0));
}

fn choice(id: &str, label: &str) -> crate::DialogueChoice {
    crate::DialogueChoice {
        id: id.into(),
        label: label.into(),
        ..Default::default()
    }
}

fn make_convo(
    speaker: &str,
    kind: crate::DialogueNodeKind,
    choices: Vec<crate::DialogueChoice>,
) -> crate::world::Convo {
    crate::world::Convo {
        interaction_id: "ix-1".into(),
        node_id: "n-1".into(),
        npc_id: "npc/ouyezi".into(),
        kind,
        speaker: speaker.into(),
        portrait: String::new(),
        text: "...".into(),
        choices,
        input_max_bytes: 0,
        requires_response: true,
        allow_cancel: true,
        password_input: false,
        presentation: crate::DialoguePresentation::default(),
    }
}

#[test]
fn ouyezi_shortcut_skips_legacy_dialogue_in_zh_and_en_and_ignores_other_npcs() {
    for (speaker, enh, upg, want) in [
        ("欧冶子", "强化装备", "升级装备", "我要升级装备"),
        (
            "Ou Yezi",
            "Enhance Equipment",
            "Level Up Equipment",
            "I want to Level Up Equipment",
        ),
    ] {
        let mut world = WorldSnapshot::default();
        // Step 1: root menu picks Upgrade Equipment
        world.convo = Some(make_convo(
            speaker,
            crate::DialogueNodeKind::Choice,
            vec![choice("c0", enh), choice("c1", upg)],
        ));
        let s1 = take_ouyezi_shortcut(&mut world).expect("step 1");
        assert_eq!(s1.choice_id.as_deref(), Some("c1"));
        assert!(world.convo.is_none());

        // Step 2: intro line continues automatically
        world.convo = Some(make_convo(speaker, crate::DialogueNodeKind::Line, vec![]));
        let s2 = take_ouyezi_shortcut(&mut world).expect("step 2");
        assert_eq!(s2.choice_id, None);
        assert!(world.convo.is_none());

        // Step 3: sub-menu clicks "我要升级装备"
        world.convo = Some(make_convo(
            speaker,
            crate::DialogueNodeKind::Choice,
            vec![choice("w0", want)],
        ));
        let s3 = take_ouyezi_shortcut(&mut world).expect("step 3");
        assert_eq!(s3.choice_id.as_deref(), Some("w0"));
        assert!(world.convo.is_none());
        assert_eq!(world.equipment_workshop.ouyezi_shortcut_steps, 0);
    }

    // Unrelated NPC dialogue must never be intercepted
    let mut other = WorldSnapshot::default();
    other.convo = Some(make_convo(
        "村长",
        crate::DialogueNodeKind::Choice,
        vec![choice("a", "接受任务")],
    ));
    assert!(take_ouyezi_shortcut(&mut other).is_none());
    assert!(other.convo.is_some());
}
