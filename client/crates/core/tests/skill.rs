//! 技能窗 ViewState = 静态 SkillDef(目录) ⋈ 已学 SkillEntry。
//! 页签过滤 / 三态(未学·待加点·被动·生活·可用) / 需求 / 每级消耗 —— 断言结构化 state。
mod common;
use common::sim;
use xlqy_core::{
    reduce, CraftIngredientDef, CraftList, CraftRecipeDef, ItemInstance, ServerAction, Sim,
    SkillState, UiEvent,
};

fn names_on(s: &mut Sim, page: &str) -> Vec<String> {
    s.dispatch(page);
    s.view()
        .skill
        .unwrap()
        .skills
        .iter()
        .map(|k| k.name.clone())
        .collect()
}
fn skill<'a>(s: &'a Sim, name: &str) -> xlqy_core::SkillView {
    s.view()
        .skill
        .unwrap()
        .skills
        .into_iter()
        .find(|k| k.name == name)
        .unwrap()
}

#[test]
fn page_filters_catalogue_by_school_and_life() {
    let mut s = sim();
    s.dispatch("open:Skill");
    assert_eq!(names_on(&mut s, "skillpage:0"), vec!["困仙咒"]);
    assert_eq!(
        names_on(&mut s, "skillpage:1"),
        vec!["乾坤符", "炼气符", "夺魄咒"]
    );
    assert_eq!(names_on(&mut s, "skillpage:2"), vec!["索命一剑"]);
    assert_eq!(names_on(&mut s, "skillpage:3"), vec!["采矿"]);
}

#[test]
fn tri_state_from_def_and_entry() {
    let mut s = sim();
    s.dispatch("open:Skill");
    // 困仙咒: 有 def 无 entry → 未学(灰)
    s.dispatch("skillpage:0");
    assert_eq!(skill(&s, "困仙咒").state, SkillState::Unlearned);
    assert!(!skill(&s, "困仙咒").learned);
    // page1: 乾坤符 已学有级=可用; 炼气符 basic=被动; 夺魄咒 已学 Lv0=待加点
    s.dispatch("skillpage:1");
    assert_eq!(skill(&s, "乾坤符").state, SkillState::Usable);
    assert_eq!(skill(&s, "炼气符").state, SkillState::Passive);
    assert_eq!(skill(&s, "夺魄咒").state, SkillState::NeedPoint);
    // 采矿 生活技能
    s.dispatch("skillpage:3");
    assert_eq!(skill(&s, "采矿").state, SkillState::Life);
    assert!(skill(&s, "采矿").is_life);
}

#[test]
fn upgrade_requirements_and_cost_gate_can_advance() {
    let mut s = sim();
    s.dispatch("open:Skill");
    // 乾坤符 Lv3: 施法耗蓝 = 该级(levels[2]) mana=20; 升级到 L4 需 等级24 → 未达(角色 Lv8)
    s.dispatch("skillpage:1");
    let qk = skill(&s, "乾坤符");
    assert_eq!(qk.cast_mana, 20);
    assert_eq!(qk.next_cost, 16);
    assert_eq!(qk.next_req_level, 24);
    assert!(!qk.can_advance, "等级不足 → 不能升级");
    // 索命一剑 Lv1: 升级到 L2 需 等级5/元神100/6点 → 全达标(角色 Lv8/元神1000/9战斗点)
    s.dispatch("skillpage:2");
    let sm = skill(&s, "索命一剑");
    assert_eq!((sm.cast_mana, sm.cast_thew), (8, 2));
    assert_eq!(sm.next_cost, 6);
    assert!(sm.can_advance, "需求与点数均满足 → 可升级");
}

#[test]
fn unlearned_shows_learn_requirement() {
    let mut s = sim();
    s.dispatch("open:Skill");
    s.dispatch("skillpage:0");
    let kx = skill(&s, "困仙咒");
    assert!(!kx.learned);
    assert_eq!(kx.level, 0);
    // 学习需求来自 unlock，学习花费来自 levels[0]
    assert_eq!(kx.next_req_level, 20);
    assert_eq!(kx.next_req_numen, 500);
    assert_eq!(kx.next_cost, 8);
    assert!(!kx.can_advance, "等级 8 < 20 → 不能学");
    assert_eq!((kx.cast_mana, kx.cast_thew), (0, 0), "未学无施法消耗");
}

#[test]
fn panel_shows_both_point_pools() {
    let mut s = sim();
    s.dispatch("open:Skill");
    let sk = s.view().skill.unwrap();
    assert_eq!(sk.fight_pts, 9);
    assert_eq!(sk.live_pts, 9);
    assert_eq!(sk.tabs.len(), 4);
    assert_eq!(sk.tabs, ["咒术", "符术", "剑术", "生活"]);
}

#[test]
fn each_tab_counts_the_levels_invested_in_its_school() {
    // Arrange: 乾坤符 3 + 炼气符 0 + 夺魄咒 0 on page 1, 索命一剑 1, 采矿 3.
    let mut s = sim();
    s.dispatch("open:Skill");

    // Act
    let sk = s.view().skill.unwrap();

    // Assert: KmMySkill::TotalPoint `名称(点数)` captions.
    assert_eq!(sk.tab_points, [0, 3, 1, 3]);
    assert_eq!(
        (0..4).map(|index| sk.tab_label(index)).collect::<Vec<_>>(),
        ["咒术(0)", "符术(3)", "剑术(1)", "生活(3)"]
    );
}

#[test]
fn a_new_skill_level_updates_its_tab_count() {
    // Arrange
    let mut s = sim();
    s.dispatch("open:Skill");
    let entry = s
        .backend
        .world
        .skills
        .iter_mut()
        .find(|entry| entry.skill_id == "dao/jian/suoming")
        .unwrap();

    // Act: the server's NM_EQUIP_SKILL after 技能加点.
    entry.level = 2;

    // Assert
    assert_eq!(s.view().skill.unwrap().tab_points, [0, 3, 2, 3]);
}

#[test]
fn tabs_use_the_original_school_names_for_every_profession() {
    let cases = [
        ("释家", ["武道", "禅宗", "密宗", "生活"]),
        ("道家", ["咒术", "符术", "剑术", "生活"]),
        ("儒家", ["火系", "电系", "冰系", "生活"]),
    ];
    for (profession, expected) in cases {
        let mut s = sim();
        s.backend.world.char.prof = profession.into();
        s.dispatch("open:Skill");
        assert_eq!(s.view().skill.unwrap().tabs, expected);
    }
}

#[test]
fn life_skill_window_projects_the_independent_combined_container() {
    let mut s = sim();
    s.dispatch("open:生活技能");
    let panel = s.view().life_skill.expect("life skill view");
    // 升华 (15) is gone.
    assert_eq!(panel.operations.len(), 19);
    assert!(panel.operations.iter().all(|entry| entry.label != "升华"));
    assert_eq!(panel.operations[0].label, "造帽子");
    assert_eq!(panel.operations[18].label, "销毁");
    assert_eq!(panel.slots.len(), 32);
}

#[test]
fn combined_joins_recipe_requirements_with_server_owned_inventory() {
    let mut s = sim();
    s.backend.world.skills.push(xlqy_core::SkillEntry {
        name: "锻造".into(),
        level: 3,
        ..Default::default()
    });
    s.backend.world.craft.push(ItemInstance {
        i: 7,
        name: "玄铁".into(),
        qty: 2,
        ..Default::default()
    });
    std::sync::Arc::make_mut(&mut s.backend.world.craft_recipes).push(CraftRecipeDef {
        action: 4,
        operation: "造武器".into(),
        recipe: "玄铁剑".into(),
        output_item_name: "玄铁剑".into(),
        output_quantity: 1,
        required_skill: "锻造".into(),
        required_skill_level: 3,
        ingredients: vec![CraftIngredientDef {
            item_name: "玄铁".into(),
            quantity: 3,
            available: true,
            ..Default::default()
        }],
        available: true,
        ..Default::default()
    });
    s.dispatch("open:生活技能");
    reduce(&mut s.model, UiEvent::SelectCraftOperation(4));
    let panel = s.view().life_skill.expect("combined view");
    assert_eq!(panel.slots[7].as_ref().unwrap().name, "玄铁");
    assert_eq!(panel.recipes[0].output_item_name, "玄铁剑");
    assert_eq!(panel.recipes[0].requirements[0].owned, 2);
    assert_eq!(panel.recipes[0].requirements[0].required, 3);
}

fn recipe(action: u8, recipe: &str, skill: &str, level: u8) -> CraftRecipeDef {
    CraftRecipeDef {
        action,
        recipe: recipe.into(),
        output_item_name: format!("{recipe}成品"),
        required_skill: skill.into(),
        required_skill_level: level,
        available: true,
        ..Default::default()
    }
}

#[test]
fn recipe_list_shows_only_learned_sections_by_section_name() {
    // Arrange (ITEM-13, Combined.cpp:213-228)
    let mut s = sim();
    s.backend.world.skills.push(xlqy_core::SkillEntry {
        name: "锻造".into(),
        level: 5,
        ..Default::default()
    });
    let recipes = std::sync::Arc::make_mut(&mut s.backend.world.craft_recipes);
    recipes.push(recipe(4, "玄铁剑", "锻造", 5));
    recipes.push(recipe(4, "屠龙刀", "锻造", 6));
    recipes.push(recipe(4, "青铜剑", "未学技能", 1));
    s.dispatch("open:生活技能");

    // Act
    reduce(&mut s.model, UiEvent::SelectCraftOperation(4));

    // Assert
    let panel = s.view().life_skill.expect("combined view");
    let listed: Vec<_> = panel.recipes.iter().map(|r| r.recipe.as_str()).collect();
    assert_eq!(listed, ["玄铁剑"]);
}

#[test]
fn combined_execute_emits_the_selected_typed_recipe_identity() {
    let mut s = sim();
    assert!(reduce(
        &mut s.model,
        UiEvent::StartCraft {
            action: 8,
            recipe: "九转金丹".into(),
            items: 1,
        },
    )
    .is_empty());
    assert!(matches!(
        s.model.modal,
        Some(xlqy_core::Modal::CraftQuantityInput {
            owner: xlqy_core::ModalOwner::Craft,
            action: 8,
            ..
        })
    ));
    let actions = reduce(&mut s.model, UiEvent::ModalInput("12".into()));
    assert!(matches!(
        actions.as_slice(),
        [ServerAction::Craft { action: 8, recipe, quantity: 12 }]
            if recipe == "九转金丹"
    ));
}

#[test]
fn combined_single_item_operation_requires_confirmation_and_can_cancel() {
    let mut s = sim();
    assert!(reduce(
        &mut s.model,
        UiEvent::StartCraft {
            action: 4,
            recipe: "玄铁剑".into(),
            items: 2,
        },
    )
    .is_empty());
    assert!(matches!(
        s.model.modal,
        Some(xlqy_core::Modal::Confirm {
            owner: xlqy_core::ModalOwner::Craft,
            ..
        })
    ));
    assert!(reduce(&mut s.model, UiEvent::ModalCancel).is_empty());
    assert!(s.model.modal.is_none());
}

fn start(s: &mut Sim, action: u8, items: u8) -> Vec<ServerAction> {
    reduce(
        &mut s.model,
        UiEvent::StartCraft {
            action,
            recipe: String::new(),
            items,
        },
    )
}

#[test]
fn destroy_confirms_the_displayed_stack_and_rechecks_before_sending() {
    for replaced in [false, true] {
        let mut s = sim();
        let world = &mut s.backend.world;
        world.craft = vec![ItemInstance {
            i: 7,
            name: "止血散".into(),
            qty: 2,
            discard_guard: 23,
            ..Default::default()
        }];
        let start = UiEvent::StartCraft {
            action: 20,
            recipe: String::new(),
            items: 1,
        };
        xlqy_core::reduce_with_world(&mut s.model, start, world);
        assert!(
            matches!(&s.model.modal, Some(xlqy_core::Modal::Confirm { msg, .. })
            if msg.contains("止血散」×2") && msg.contains("永久删除"))
        );
        if replaced {
            world.craft[0].discard_guard = 24;
        }
        let actions = xlqy_core::reduce_with_world(&mut s.model, UiEvent::ModalConfirm, world);
        if replaced {
            assert!(actions.is_empty());
        } else {
            assert_eq!(
                actions,
                [ServerAction::Discard {
                    target: xlqy_core::DiscardTarget::Craft(7),
                    guard: 23
                }]
            );
        }
    }
}

#[test]
fn destroying_two_items_is_a_notice_that_sends_nothing() {
    // Arrange
    let mut s = sim();
    start(&mut s, 20, 2);

    // Act
    let actions = reduce(&mut s.model, UiEvent::ModalConfirm);

    // Assert: ShowMessage("一次只能销毁一个物品") has no OK event.
    assert!(actions.is_empty());
    assert!(s.model.modal.is_none());
}

#[test]
fn an_empty_combined_box_starts_nothing() {
    // Arrange
    let mut s = sim();

    // Act: CombItem returns while m_ItemList is empty.
    let actions = start(&mut s, 20, 0);

    // Assert
    assert!(actions.is_empty());
    assert!(s.model.modal.is_none());
}

#[test]
fn decompose_and_epurate_start_without_a_recipe_and_send_the_empty_name() {
    // ITEM-01: 分解 (10) and 精炼 (11) work on the first box item.
    for action in [10_u8, 11] {
        // Arrange
        let mut s = sim();
        start(&mut s, action, 1);

        // Act
        let actions = reduce(&mut s.model, UiEvent::ModalConfirm);

        // Assert
        assert!(
            matches!(
                actions.as_slice(),
                [ServerAction::Craft { action: a, recipe, quantity: 1 }]
                    if *a == action && recipe.is_empty()
            ),
            "action {action}: {actions:?}"
        );
    }
}

#[test]
fn refine_asks_the_server_for_the_cost_confirm() {
    // ITEM-01 / ITEM-04: 炼化 (14) starts without a recipe and the confirm
    // sentence comes from the server.
    // Arrange
    let mut s = sim();

    // Act
    let actions = start(&mut s, 14, 1);

    // Assert
    assert_eq!(actions, vec![ServerAction::CraftPrompt { action: 14 }]);
    assert!(s.model.modal.is_none());
}

#[test]
fn the_server_cost_sentence_confirms_and_starts_the_operation() {
    // Arrange
    let mut s = sim();
    reduce(
        &mut s.model,
        UiEvent::CraftPrompt {
            action: 14,
            ok: true,
            sentence: "炼化玄铁剑需要金钱100，元神10。确定开始炼化吗？".into(),
        },
    );
    assert!(matches!(
        &s.model.modal,
        Some(xlqy_core::Modal::Confirm { msg, .. }) if msg.starts_with("炼化玄铁剑需要金钱100")
    ));

    // Act
    let actions = reduce(&mut s.model, UiEvent::ModalConfirm);

    // Assert
    assert!(matches!(
        actions.as_slice(),
        [ServerAction::Craft { action: 14, recipe, quantity: 1 }] if recipe.is_empty()
    ));
}

#[test]
fn a_server_cost_refusal_is_a_notice_that_starts_nothing() {
    // Arrange
    let mut s = sim();
    reduce(
        &mut s.model,
        UiEvent::CraftPrompt {
            action: 14,
            ok: false,
            sentence: "此物品无法炼化".into(),
        },
    );
    assert!(matches!(
        &s.model.modal,
        Some(xlqy_core::Modal::Notice { msg, .. }) if msg == "此物品无法炼化"
    ));

    // Act
    let actions = reduce(&mut s.model, UiEvent::ModalConfirm);

    // Assert
    assert!(actions.is_empty());
}

#[test]
fn a_locked_inventory_refuses_every_life_skill_before_any_confirm() {
    // Arrange (ITEM-05)
    let mut s = sim();
    s.dispatch("open:生活技能");
    let mut view = s.view().life_skill.expect("combined view");
    view.item_locked = true;
    view.selected_operation = 20;
    view.slots[0] = Some(xlqy_core::ItemView {
        name: "玄铁".into(),
        icon: String::new(),
        qty: 1,
        enchant: 0,
        item_class: 0,
        gold_affix_count: 0,
        has_v3_enchant: false,
        equip_kind: None,
        equippable: false,
        usable: false,
    });

    // Act
    let event = xlqy_core::craft_start::request(&view);

    // Assert
    assert!(matches!(
        event,
        Some(UiEvent::ShowNotice(msg)) if msg == "物品已经加锁，无法使用生活技能。"
    ));
}

#[test]
fn a_recipe_operation_without_a_recipe_starts_nothing() {
    // Arrange
    let mut s = sim();

    // Act
    start(&mut s, 4, 1);

    // Assert
    assert!(s.model.modal.is_none());
}

#[test]
fn combined_list_scroll_is_independent_and_clamped_by_the_view() {
    let mut s = sim();
    s.dispatch("open:生活技能");
    reduce(
        &mut s.model,
        UiEvent::ScrollCraftList {
            list: CraftList::Operations,
            line: 999,
        },
    );
    let panel = s.view().life_skill.expect("combined view");
    // 20 operations, 11 rows.
    assert_eq!(panel.scroll_starts[0], 9);
    assert_eq!(panel.scroll_starts[1], 0);
    assert_eq!(panel.scroll_starts[2], 0);
}

#[test]
fn combat_pages_exclude_other_professions() {
    let mut s = sim();
    let mut foreign = s.backend.world.skill_defs[0].clone();
    foreign.skill_id = "儒家/火系/999".into();
    foreign.name = "不属于道家的技能".into();
    std::sync::Arc::make_mut(&mut s.backend.world.skill_defs).push(foreign);
    s.dispatch("open:Skill");
    assert_eq!(names_on(&mut s, "skillpage:0"), vec!["困仙咒"]);
}

#[test]
fn original_skill_pick_assign_and_drop_are_typed_local_state() {
    let mut s = sim();
    let skill_id = "dao/jian/suoming".to_string();

    assert!(reduce(&mut s.model, UiEvent::PickSkill(skill_id.clone())).is_empty());
    let cursor = s.view().skill_cursor.expect("picked skill cursor");
    assert_eq!(cursor.skill_id, skill_id);
    assert_eq!(cursor.name, "索命一剑");

    assert!(reduce(&mut s.model, UiEvent::AssignPickedSkill(10)).is_empty());
    assert_eq!(s.model.picked_skill.as_deref(), Some(skill_id.as_str()));

    let actions = reduce(&mut s.model, UiEvent::AssignPickedSkill(2));
    assert!(matches!(
        actions.as_slice(),
        [ServerAction::Act { verb, arg, idx: 2 }]
            if verb == "assignskill" && arg == &skill_id
    ));
    assert!(s.model.picked_skill.is_none());

    reduce(&mut s.model, UiEvent::PickSkill(skill_id));
    assert!(reduce(&mut s.model, UiEvent::DropPickedSkill).is_empty());
    assert!(s.model.picked_skill.is_none());
}

#[test]
fn left_click_refusals_follow_the_original_check_order() {
    // Arrange: 炼气符 is BASIC at level 0, 夺魄咒 an active level-0 skill,
    // 乾坤符 an active level-3 skill and 采矿 a LIVE skill.
    let mut s = sim();
    s.dispatch("open:Skill");
    s.dispatch("skillpage:1");
    let passive_zero = skill(&s, "炼气符");
    let active_zero = skill(&s, "夺魄咒");
    let usable = skill(&s, "乾坤符");
    s.dispatch("skillpage:3");
    let life = skill(&s, "采矿");

    // Act
    let refusals = [&passive_zero, &active_zero, &usable, &life]
        .map(xlqy_core::skill_view::pick_refusal);

    // Assert: Skill.cpp:135-157 tests 生活, then level 0, then BASIC.
    assert_eq!(
        refusals,
        [
            Some("此技能无法使用，鼠标右键点击技能加点后即可使用"),
            Some("此技能无法使用，鼠标右键点击技能加点后即可使用"),
            None,
            Some("此技能无需拿起，在生活技能窗口中可以直接使用"),
        ]
    );
}

#[test]
fn a_notice_opens_the_message_box_and_both_buttons_only_close_it() {
    // Arrange
    let mut s = sim();
    reduce(
        &mut s.model,
        UiEvent::ShowNotice("被动技能加点后直接起效，不必拿起使用".into()),
    );

    // Act
    let actions = reduce(&mut s.model, UiEvent::ModalConfirm);

    // Assert
    assert!(actions.is_empty());
    assert!(s.model.modal.is_none());
}
