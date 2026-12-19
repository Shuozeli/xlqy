use std::sync::Arc;

use crate::activity_hub::ActivityTab;
use crate::craft_start::ENHANCE_ACTION;
use crate::equipment_upgrade::{
    EnhanceRow, EnhanceTable, EquipmentUpgradeMode, EquipmentUpgradePreview, EquipmentUpgradeReply,
};
use crate::event::ServerAction;
use crate::model::{EquipSlot, SlotRef, UiModel, WindowId};
use crate::world::{ItemDef, ItemInstance, WorldSnapshot};

use super::update::{take_auto_select, take_ouyezi_shortcut};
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

/// The 霜冥刃 at `star` in the box, and the table of a server whose 元神 price
/// is an eighth, with no setback below +7 and 每日必成 below +10.
fn world_with_server_table(star: i64, sure_available: bool) -> WorldSnapshot {
    let mut world = world_with_weapon();
    let item = world.equip.remove(0);
    world.craft.push(ItemInstance {
        i: 0,
        item_class: 4,
        enchant: star,
        ..item
    });
    let row = |star: i32| EnhanceRow {
        gold_factor: 100 * (star + 1),
        numen_factor: 10 * (star + 1),
        gems: 1,
        success_percent: 40,
        failure_regress: if star > 7 { 1 } else { 0 },
    };
    world
        .equipment_upgrade
        .receive(EquipmentUpgradeReply::Preview(EquipmentUpgradePreview {
            enhance: Some(EnhanceTable {
                rows: (0..16).map(row).collect(),
                numen_divisor: 8,
                no_setback_star: 7,
                sure_below_star: 10,
                sure_available,
            }),
            ..EquipmentUpgradePreview::default()
        }));
    world
}

#[test]
fn the_server_table_sets_the_price_and_unblocks_a_player_short_of_the_old_one() {
    // Arrange: +5 of a level 60 神器 was 60 x 60 x 4 = 14,400 元神.
    let mut world = world_with_server_table(5, false);
    world.char.numen = 1_800;

    // Act
    let shown = enhance_preview(&world);
    world.equipment_upgrade.preview.as_mut().unwrap().enhance = None;
    let older_server = enhance_preview(&world);

    // Assert
    assert_eq!(
        (shown.gold_required, shown.numen_required),
        (144_000, 1_800)
    );
    assert!(shown.can_enhance, "{}", shown.refusal_reason);
    assert_eq!(shown.no_setback_star, 7);
    assert_eq!((shown.sure_today, shown.effective_success_pct), (false, 50));
    assert_eq!(shown.sure_hint, "每日必成：今天已经用过，明天0点后再有一次");
    assert_eq!(older_server.numen_required, 14_400);
    assert!(!older_server.can_enhance);
    assert!(older_server.sure_hint.is_empty());
}

#[test]
fn todays_sure_success_is_shown_before_the_click_and_not_at_ten_stars() {
    // Arrange
    let nine = world_with_server_table(9, true);
    let ten = world_with_server_table(10, true);

    // Act
    let (nine, ten) = (enhance_preview(&nine), enhance_preview(&ten));

    // Assert
    assert_eq!((nine.sure_today, nine.effective_success_pct), (true, 100));
    assert_eq!(nine.effective_fail_drop, 0);
    assert_eq!(
        nine.sure_hint,
        "每日必成：今天第一次强化必定成功，不消耗幸运符和保护"
    );
    assert_eq!((ten.sure_today, ten.effective_success_pct), (false, 50));
    assert_eq!(ten.sure_hint, "每日必成：今天还没用，只对10★以下的装备有效");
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
    assert_eq!(p.gems_required, 6);
    // 600 * 60 * 3 = 108_000 gold, 60 * 60 * 3 = 10_800 numen
    assert_eq!(p.gold_required, 108_000);
    assert_eq!(p.numen_required, 10_800);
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
fn a_pet_is_enhanced_at_its_own_level_up_to_eleven_stars() {
    // Arrange
    let mut world = world_with_weapon();
    world.char.gold = 10_000_000;
    let mut previews = Vec::new();

    // Act
    for star in [4, 11] {
        world.craft = vec![ItemInstance { i: 0, ..pet(star) }];
        previews.push(enhance_preview(&world));
    }

    // Assert: level 80 at faith 220 counts as 10.
    assert!(previews[0].can_enhance, "{}", previews[0].refusal_reason);
    assert_eq!((previews[0].star_cap, previews[0].gold_required), (11, 500 * 10 * 4));
    assert!(!previews[1].can_enhance);
    assert_eq!(previews[1].refusal_reason, "已达到当前品类最高强化星级（11★）");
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
