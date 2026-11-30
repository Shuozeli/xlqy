use xlqy_core::*;

fn instance(id: &str) -> ItemInstance {
    ItemInstance {
        i: 7,
        definition_id: id.into(),
        name: "同名物品".into(),
        icon: "untrusted-instance-icon".into(),
        qty: 1,
        ..Default::default()
    }
}

fn definition(id: &str, name: &str, icon: &str, note: &str) -> ItemDef {
    ItemDef {
        definition_id: id.into(),
        name: name.into(),
        visual_asset_id: icon.into(),
        description: note.into(),
        kind: ItemKind::Material,
        ..Default::default()
    }
}

fn misleading_definitions() -> Vec<ItemDef> {
    vec![
        definition("item/wrong", "同名物品", "visual/wrong", "错误说明"),
        definition("item/right", "真正定义", "visual/right", "正确说明"),
    ]
}

fn unresolved_cases() -> Vec<(&'static str, Vec<ItemDef>)> {
    vec![
        (
            "",
            vec![definition("", "同名物品", "visual/wrong", "错误说明")],
        ),
        ("item/missing", misleading_definitions()),
        (
            "item/duplicate",
            vec![
                definition("item/duplicate", "同名物品", "visual/first", "第一份"),
                definition("item/duplicate", "另一名称", "visual/second", "第二份"),
            ],
        ),
    ]
}

#[test]
fn grid_icon_uses_identity_even_when_an_earlier_definition_has_the_display_name() {
    // Arrange
    let item = instance("item/right");
    let definitions = misleading_definitions();
    // Act
    let view = ItemView::from_instance(&item, &definitions);
    // Assert
    assert_eq!(view.icon, "visual/right");
    assert_eq!(view.name, item.name);
}

#[test]
fn grid_icon_does_not_borrow_from_name_or_instance_when_identity_is_unresolved() {
    for (id, definitions) in unresolved_cases() {
        // Arrange
        let item = instance(id);
        // Act
        let view = ItemView::from_instance(&item, &definitions);
        // Assert
        assert!(view.icon.is_empty(), "identity {id:?}");
    }
}

#[test]
fn tooltip_uses_identity_for_properties_instead_of_same_name_definition() {
    // Arrange
    let item = instance("item/right");
    let world = WorldSnapshot {
        item_defs: misleading_definitions().into(),
        ..Default::default()
    };
    // Act
    let tooltip = item_instance_tooltip(&world, &item).unwrap();
    // Assert
    assert_eq!(tooltip.description, "正确说明");
    assert_eq!(tooltip.kind, ItemKind::Material);
}

#[test]
fn unresolved_tooltip_never_claims_properties_of_a_same_name_item() {
    for (id, definitions) in unresolved_cases() {
        // Arrange
        let item = instance(id);
        let world = WorldSnapshot {
            item_defs: definitions.into(),
            ..Default::default()
        };
        // Act
        let tooltip = item_instance_tooltip(&world, &item).unwrap();
        // Assert
        assert!(tooltip.description.is_empty(), "identity {id:?}");
        assert_eq!(tooltip.kind, ItemKind::Unknown);
        assert_eq!(tooltip.attack, [0; 6]);
    }
}

#[test]
fn both_trade_sides_resolve_their_tooltip_by_identity() {
    for mine in [true, false] {
        // Arrange
        let mut world = WorldSnapshot {
            item_defs: misleading_definitions().into(),
            ..Default::default()
        };
        let side = if mine {
            &mut world.trade.mine
        } else {
            &mut world.trade.theirs
        };
        side.items.push(instance("item/right"));
        // Act
        let tooltip = trade_item_tooltip(&world, mine, 7).unwrap();
        // Assert
        assert_eq!(tooltip.description, "正确说明");
    }
}
