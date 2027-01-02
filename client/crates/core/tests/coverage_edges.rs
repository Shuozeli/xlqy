//! Boundary contracts for the pure client core.
//!
//! These cases keep error paths and projections independently testable without
//! a browser, renderer, websocket, storage, or the production server.

mod common;

use common::{sim, world};
use xlqy_core::*;

fn act(verb: &str, arg: &str, idx: u64) -> ServerAction {
    ServerAction::Act {
        verb: verb.into(),
        arg: arg.into(),
        idx,
    }
}

#[test]
fn every_typed_ui_transition_advances_the_presentation_revision() {
    let mut model = UiModel::default();
    let initial = model.presentation_revision();

    reduce(&mut model, UiEvent::OpenWindow(WindowId::Inventory));
    assert_eq!(model.presentation_revision(), initial.wrapping_add(1));

    // Server-bound events still change transient UI presentation (for example
    // a pressed button or modal), so they participate in invalidation too.
    reduce(&mut model, UiEvent::QuickItem(0));
    assert_eq!(model.presentation_revision(), initial.wrapping_add(2));
}

#[test]
fn character_and_life_skill_replace_the_shared_left_dock() {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Character));
    assert!(model.is_open(WindowId::Character));

    reduce(&mut model, UiEvent::OpenWindow(WindowId::LifeSkill));
    assert!(!model.is_open(WindowId::Character));
    assert!(model.is_open(WindowId::LifeSkill));
    assert_eq!(model.z_order, vec![WindowId::LifeSkill]);

    reduce(&mut model, UiEvent::ToggleWindow(WindowId::Character));
    assert!(model.is_open(WindowId::Character));
    assert!(!model.is_open(WindowId::LifeSkill));
    assert_eq!(model.z_order, vec![WindowId::Character]);
}

#[test]
fn inventory_secondary_click_shows_the_original_seven_rows_and_show() {
    let world = world();
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Inventory));
    let slot = SlotRef::Bag(1);
    let occupant = slot_occupant(&world, slot).expect("equipped test item");
    reduce(
        &mut model,
        UiEvent::OpenItemMenu {
            slot,
            occupant,
            anchor_x: 790,
            anchor_y: 590,
        },
    );
    let menu = build_view(&model, &world).item_menu.expect("item menu");
    assert_eq!(menu.item_name, "暗龙冠");
    assert_eq!(menu.x, 742.0);
    assert_eq!(menu.y, 410.0);
    assert_eq!(
        menu.rows.iter().map(|row| row.label).collect::<Vec<_>>(),
        vec!["使用", "装备", "命名", "认主", "拆分", "出售", "销毁", "展示"]
    );
    assert_eq!(
        reduce(&mut model, UiEvent::ActivateItemMenu(1)),
        vec![act("equip", "", 1)]
    );
    assert!(model.item_menu.is_none());
}

#[test]
fn a_usable_stack_gets_a_batch_use_row_right_under_use() {
    // Arrange
    let mut world = world();
    let item = world.bag.iter_mut().find(|item| item.i == 1).unwrap();
    item.qty = 12;
    let mut occupant = slot_occupant(&world, SlotRef::Bag(1)).unwrap();
    occupant.equip_kind = None;
    occupant.not_usable = false;
    let mut model = UiModel::default();

    // Act
    reduce(
        &mut model,
        UiEvent::OpenItemMenu {
            slot: SlotRef::Bag(1),
            occupant,
            anchor_x: 790,
            anchor_y: 590,
        },
    );
    let menu = build_view(&model, &world).item_menu.expect("item menu");

    // Assert: the added row moves the others down, not their numbers.
    assert_eq!(
        menu.rows
            .iter()
            .map(|row| (row.index, row.label))
            .take(3)
            .collect::<Vec<_>>(),
        vec![(0, "使用"), (7, "批量使用"), (1, "装备")]
    );
    assert_eq!((menu.rows.len(), menu.y), (9, 390.0));
}

#[test]
fn newcomer_bundle_use_is_not_misclassified_as_equipment() {
    let mut model = UiModel::default();
    let slot = SlotRef::Bag(1);
    reduce(
        &mut model,
        UiEvent::OpenItemMenu {
            slot,
            occupant: ItemRef {
                name: "新手大礼包".into(),
                server_idx: 1,
                equip_kind: None,
                ..Default::default()
            },
            anchor_x: 100,
            anchor_y: 100,
        },
    );
    assert_eq!(
        reduce(&mut model, UiEvent::ActivateItemMenu(0)),
        vec![act("use", "", 1)]
    );
    assert!(model.item_menu.is_none());
}

#[test]
fn movement_covers_arrival_retreat_idle_and_all_direction_bands() {
    assert_eq!(
        advance_source_waypoint((20.0, 20.0), (0.0, 0.0), 4, 1.0),
        MovementStep {
            x: 0.0,
            y: 0.0,
            reached: true,
        }
    );
    assert_eq!(
        advance_source_waypoint((7.0, 9.0), (7.0, 9.0), 4, -1.0),
        MovementStep {
            x: 7.0,
            y: 9.0,
            reached: true,
        }
    );
    assert_eq!(source_direction_from_vector(1.0, 3.0), 0);
    assert_eq!(source_direction_from_vector(1.0, -3.0), 4);
    assert_eq!(source_direction_from_vector(10.0, 1.0), 6);
    assert_eq!(source_direction_from_vector(-10.0, 1.0), 2);
}

#[test]
fn reducer_exposes_drop_task_and_selection_as_typed_transitions() {
    let mut model = UiModel::default();
    let drop = reduce(&mut model, UiEvent::DropSlot(SlotRef::Bag(4)));
    assert!(drop.is_empty(), "a bare slot cannot authorize deletion");
    assert!(reduce(
        &mut model,
        UiEvent::DropSlot(SlotRef::Equip(EquipSlot::Head))
    )
    .is_empty());

    reduce(&mut model, UiEvent::SelectTask(3));
    assert_eq!(model.win(WindowId::Task).unwrap().selected, 3);
    assert!(reduce(&mut model, UiEvent::TaskAction(TaskAct::Reset)).is_empty());
    assert!(matches!(model.modal, Some(Modal::Confirm { .. })));
    assert_eq!(
        reduce(&mut model, UiEvent::ModalConfirm),
        vec![act("taskreset", "", 3)]
    );
    assert_eq!(
        reduce(&mut model, UiEvent::TaskAction(TaskAct::Hint)),
        vec![act("taskhint", "", 0)]
    );
}

#[test]
fn simulator_reports_parse_failures_and_composes_command_sequences() {
    let mut sim = sim();
    assert!(!sim.dispatch("not-a-command"));
    sim.dispatch_all(&["open:Character", "alloc:力", "confirmalloc"]);
    assert_eq!(sim.backend.world.char.str_, 31);
    assert!(sim.text().contains("测试侠客"));
}

#[test]
fn fake_backend_is_total_for_invalid_stale_and_edge_actions() {
    let mut backend = FakeBackend::new(world());
    let before = backend.world.clone();
    backend.apply(&act("alloc", "unknown", 99));
    backend.apply(&act("equip", "", 199));
    backend.apply(&act("movebag", "1", 1));
    backend.apply(&act("upskill", "missing/skill", 0));
    backend.apply(&act("cast", "missing/skill", 0));
    backend.apply(&act("use", "", 199));
    assert_eq!(backend.world, before);

    // Replacing an occupied equipment slot returns the old item to the bag.
    backend.world.equip.push(ItemInstance {
        i: 0,
        name: "旧头盔".into(),
        ..Default::default()
    });
    backend.apply(&act("equip", "", 1));
    assert!(backend.world.equip.iter().any(|it| it.name == "暗龙冠"));
    assert!(backend.world.bag.iter().any(|it| it.name == "旧头盔"));

    // A maxed skill is a no-op; a life skill consumes the life-point pool.
    let max = backend
        .world
        .skills
        .iter_mut()
        .find(|entry| entry.skill_id == "dao/fu/qiankun")
        .unwrap();
    max.level = 5;
    let fight_before = backend.world.char.fight_pts;
    backend.apply(&act("upskill", "dao/fu/qiankun", 0));
    assert_eq!(backend.world.char.fight_pts, fight_before);
    let life_before = backend.world.char.live_pts;
    backend.apply(&act("upskill", "life/mining", 0));
    assert!(backend.world.char.live_pts <= life_before);
}

#[test]
fn item_and_identity_projection_handles_every_input_shape() {
    assert_eq!(Gender::from_str("female"), Gender::Female);
    assert_eq!(Gender::from_str("女"), Gender::Female);
    assert_eq!(Gender::from_str("anything"), Gender::Male);
    assert_eq!(
        (Gender::Male.head_dir(), Gender::Male.label()),
        ("男主角", "男")
    );
    assert_eq!(
        (Gender::Female.head_dir(), Gender::Female.label()),
        ("女主角", "女")
    );

    for (input, expected) in [
        ("head", ItemKind::Hat),
        ("hat", ItemKind::Hat),
        ("adorn", ItemKind::Adorn),
        ("ring", ItemKind::Ring),
        ("wrist", ItemKind::Wrist),
        ("glove", ItemKind::Wrist),
        ("cloth", ItemKind::Cloth),
        ("body", ItemKind::Cloth),
        ("shoes", ItemKind::Shoes),
        ("foot", ItemKind::Shoes),
        ("weapon", ItemKind::Weapon),
        ("mount", ItemKind::Mount),
        ("pet", ItemKind::Pet),
        ("gem", ItemKind::Gem),
        ("material", ItemKind::Material),
        ("food", ItemKind::Food),
        ("petfood", ItemKind::PetFood),
        ("charm", ItemKind::Charm),
        ("task", ItemKind::Task),
        ("obj", ItemKind::Obj),
        ("unknown", ItemKind::Unknown),
    ] {
        assert_eq!(ItemKind::parse(input), expected);
    }

    let mut w = world();
    assert!(item_tooltip(&w, SlotRef::Storage(0)).is_none());
    w.bag.push(ItemInstance {
        i: 9,
        ..Default::default()
    });
    assert!(item_tooltip(&w, SlotRef::Bag(9)).is_none());
    assert_eq!(
        trade_item_tooltip(&w, true, 0).map(|tooltip| tooltip.name),
        Some("玄铁剑".into())
    );
    let partner = trade_item_tooltip(&w, false, 0).expect("partner trade tooltip");
    assert_eq!(partner.name, "回城符");
    assert_eq!(partner.qty, 3);
    assert!(trade_item_tooltip(&w, false, 23).is_none());
}

#[test]
fn pet_tooltip_uses_source_effective_stats_in_bag_and_equipment() {
    let mut w = world();
    std::sync::Arc::make_mut(&mut w.item_defs).push(ItemDef {
        definition_id: "item/test-snail".into(),
        visual_asset_id: "item-visual/test-snail".into(),
        name: "蜗牛".into(),
        kind: ItemKind::Pet,
        equip_slot: 8,
        req: ItemReq {
            level: 99,
            ..Default::default()
        },
        stats: ItemStats {
            attack: [40, 28, 5, 5, 5, 0],
            defend: [200, 135, 5, 5, 5, 0],
            accuracy: 20,
            dodge: 20,
            life: 112,
            ..Default::default()
        },
        ..Default::default()
    });
    let pet = ItemInstance {
        definition_id: "item/test-snail".into(),
        name: "蜗牛".into(),
        qty: 1,
        pet_level: 1,
        pet_life: 112,
        pet_faith: 50,
        equippable: true,
        equip_slot: 8,
        ..Default::default()
    };
    w.bag.push(ItemInstance {
        i: 63,
        ..pet.clone()
    });
    w.equip.push(ItemInstance { i: 9, ..pet });

    let bag = item_tooltip(&w, SlotRef::Bag(63)).expect("bag pet tooltip");
    let equipped = item_tooltip(&w, SlotRef::Equip(EquipSlot::Pet)).expect("equipped pet tooltip");
    assert_eq!(bag, equipped);
    assert_eq!(bag.req_level, 1);
    assert_eq!(bag.pet_life, 112);
    assert_eq!(bag.life, 123);
    assert_eq!(bag.attack, [41, 28, 5, 5, 5, 0]);
    assert_eq!(bag.defend, [220, 148, 5, 5, 5, 0]);
    assert_eq!((bag.accuracy, bag.dodge), (21, 21));
}

#[test]
fn pet_tooltip_requirement_ignores_stars() {
    // Arrange: 需要等级 is the pet's own level, faith 160 lowering it by 10;
    // its 3 stars add nothing (XLQY2 rule, owner 2026-12-07; the original
    // KmItem showed m_Level + m_Star * 2 = 26).
    let mut w = world();
    std::sync::Arc::make_mut(&mut w.item_defs).push(ItemDef {
        definition_id: "item/test-star-pet".into(),
        name: "星宠".into(),
        kind: ItemKind::Pet,
        equip_slot: 8,
        ..Default::default()
    });
    w.bag.push(ItemInstance {
        i: 7,
        definition_id: "item/test-star-pet".into(),
        name: "星宠".into(),
        qty: 1,
        pet_level: 30,
        pet_life: 1,
        pet_faith: 160,
        enchant: 3,
        ..Default::default()
    });

    // Act
    let tooltip = item_tooltip(&w, SlotRef::Bag(7)).expect("pet tooltip");

    // Assert
    assert_eq!(tooltip.req_level, 20);
}

#[test]
fn view_projection_covers_cursor_sources_max_skills_quests_and_dialogue() {
    let mut w = world();
    w.team.item_mode = TeamItemMode::Personal;
    w.quests.push(Quest {
        title: "边界任务".into(),
        objectives: vec![QuestObj {
            kind: "收集".into(),
            target: "草药".into(),
            progress: 2,
            required: 2,
            complete: true,
        }],
        ..Default::default()
    });
    w.skills
        .iter_mut()
        .find(|entry| entry.skill_id == "dao/fu/qiankun")
        .unwrap()
        .level = 5;

    let mut model = UiModel::default();
    for id in [WindowId::Task, WindowId::Skill] {
        reduce(&mut model, UiEvent::OpenWindow(id));
    }
    reduce(&mut model, UiEvent::SelectTask(w.quests.len() - 1));
    reduce(&mut model, UiEvent::SkillPage(1));
    model.modal = Some(Modal::Dialogue);
    model.carried = Some(Carried {
        source: SlotRef::Equip(EquipSlot::Head),
        item: ItemRef {
            name: "旧头盔".into(),
            qty: 1,
            ..Default::default()
        },
    });
    let view = build_view(&model, &w);
    assert_eq!(view.modal, Some(ModalView::Dialogue));
    assert!(view.task.unwrap().detail.unwrap().objectives[0].complete);
    let maxed = view
        .skill
        .unwrap()
        .skills
        .into_iter()
        .find(|skill| skill.skill_id == "dao/fu/qiankun")
        .unwrap();
    assert!(!maxed.can_advance);

    reduce(&mut model, UiEvent::OpenWindow(WindowId::Team));
    assert_eq!(
        build_view(&model, &w).team.unwrap().item_mode,
        TeamItemMode::Personal
    );

    model.carried = Some(Carried {
        source: SlotRef::Bag(1),
        item: ItemRef {
            name: "暗龙冠".into(),
            qty: 1,
            ..Default::default()
        },
    });
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Inventory));
    let inventory = build_view(&model, &w).inventory.unwrap();
    assert!(inventory.bag[1].item.is_none());
}
