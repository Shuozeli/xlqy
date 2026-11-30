use super::*;
use crate::{ItemDef, ItemInstance, ItemKind, ServerAction, UiEvent};

#[test]
fn suggestions_join_by_definition_identity_classify_all_resources_and_deduplicate_names() {
    // Arrange
    let defs = vec![
        ItemDef {
            definition_id: "food".into(),
            kind: ItemKind::Food,
            stats: crate::ItemStats {
                life: 2,
                mana: 3,
                ..Default::default()
            },
            ..Default::default()
        },
        ItemDef {
            definition_id: "pet".into(),
            kind: ItemKind::PetFood,
            ..Default::default()
        },
        ItemDef {
            definition_id: "thew".into(),
            kind: ItemKind::Food,
            stats: crate::ItemStats {
                thew: 1,
                ..Default::default()
            },
            ..Default::default()
        },
    ];
    let item = |id: &str, name: &str| ItemInstance {
        definition_id: id.into(),
        name: name.into(),
        qty: 1,
        ..Default::default()
    };
    let quick = vec![item("food", "快捷药")];
    let bag = vec![
        item("food", "背包药"),
        item("food", "快捷药"),
        item("pet", "宠物食物"),
        item("thew", "体力药"),
        item("missing", "快捷药"),
        item("", "无身份"),
    ];
    // Act
    let mut result = Default::default();
    append_item_choices(&mut result, &quick, &bag, &defs);
    // Assert: pet-food inclusion does not require a positive player-food stat.
    assert_eq!(
        result,
        [
            vec!["快捷药", "背包药"],
            vec!["体力药"],
            vec!["快捷药", "背包药"],
            vec!["宠物食物"]
        ]
    );
}

#[test]
fn reopening_appends_new_choices_but_consumed_items_remain_like_source_form_show() {
    // Arrange
    let mut model = crate::UiModel::default();
    let mut world = crate::WorldSnapshot::default();
    std::sync::Arc::make_mut(&mut world.item_defs).push(ItemDef {
        definition_id: "food".into(),
        kind: ItemKind::Food,
        stats: crate::ItemStats {
            life: 2,
            ..Default::default()
        },
        ..Default::default()
    });
    world.bag.push(ItemInstance {
        definition_id: "food".into(),
        name: "先前药".into(),
        ..Default::default()
    });
    crate::reduce_with_world(
        &mut model,
        UiEvent::OpenWindow(crate::WindowId::Assistant),
        &world,
    );
    crate::reduce(&mut model, UiEvent::CloseWindow(crate::WindowId::Assistant));
    world.bag[0].name = "新药".into();
    // Act
    crate::reduce_with_world(
        &mut model,
        UiEvent::ToggleWindow(crate::WindowId::Assistant),
        &world,
    );
    // Assert
    assert_eq!(model.assistant.medicine_choices[0], vec!["先前药", "新药"]);
    assert_eq!(
        crate::project_assistant(&model.assistant).medicine_choices[0],
        vec!["先前药", "新药"]
    );
}

#[test]
fn medicine_intent_is_forwarded_without_mutating_world_or_sending_gameplay_command() {
    // Arrange
    let mut model = crate::UiModel::default();
    let edit = Edit::ItemName(Resource::Life, " 自定义符 ".into());
    // Act
    let actions = crate::reduce(&mut model, UiEvent::AssistantMedicine(edit.clone()));
    // Assert
    assert_eq!(actions, vec![ServerAction::AssistantMedicine(edit)]);
}

#[test]
fn legacy_use_fields_do_not_invent_source_medicine_options() {
    // Arrange
    let definitions = [ItemDef {
        definition_id: "legacy".into(),
        kind: ItemKind::Food,
        use_life: 999,
        use_thew: 999,
        use_mana: 999,
        ..Default::default()
    }];
    let bag = [ItemInstance {
        definition_id: "legacy".into(),
        name: "非原版字段".into(),
        ..Default::default()
    }];
    let mut choices = Default::default();
    // Act
    append_item_choices(&mut choices, &[], &bag, &definitions);
    // Assert
    assert!(choices.iter().all(Vec::is_empty));
}
