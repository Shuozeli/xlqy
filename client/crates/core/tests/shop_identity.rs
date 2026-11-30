use xlqy_core::{project_shop, ItemDef, ItemKind, ShopEntry, ShopSnap, UiModel, WorldSnapshot};

fn definition(id: &str, name: &str, icon: &str) -> ItemDef {
    ItemDef {
        definition_id: id.into(),
        name: name.into(),
        visual_asset_id: icon.into(),
        kind: ItemKind::Weapon,
        ..Default::default()
    }
}

fn world(id: &str, definitions: Vec<ItemDef>) -> WorldSnapshot {
    WorldSnapshot {
        item_defs: definitions.into(),
        shop: Some(ShopSnap {
            items: vec![ShopEntry {
                item_id: id.into(),
                item_name: "同名物品".into(),
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn matching_display_name_cannot_override_the_shop_item_id() {
    // Arrange: misleading same-name row precedes the authoritative ID.
    let world = world(
        "item/right",
        vec![
            definition("item/wrong", "同名物品", "visual/wrong"),
            definition("item/right", "不同显示名", "visual/right"),
        ],
    );
    // Act
    let shop = project_shop(&UiModel::default(), &world).unwrap();
    // Assert
    assert_eq!(shop.items[0].item.icon, "visual/right");
}

#[test]
fn missing_or_ambiguous_shop_identity_never_borrows_an_icon_or_enables_purchase() {
    for (id, definitions) in [
        ("", vec![definition("", "同名物品", "visual/wrong")]),
        (
            "item/missing",
            vec![definition("item/wrong", "同名物品", "visual/wrong")],
        ),
        (
            "item/duplicate",
            vec![
                definition("item/duplicate", "同名物品", "visual/first"),
                definition("item/duplicate", "其他名字", "visual/second"),
            ],
        ),
    ] {
        // Arrange
        let world = world(id, definitions);
        // Act
        let shop = project_shop(&UiModel::default(), &world).unwrap();
        // Assert
        assert!(shop.items[0].item.icon.is_empty(), "identity {id:?}");
        assert_eq!(shop.items[0].item_kind, ItemKind::Unknown);
        assert!(!shop.items[0].available);
    }
}
