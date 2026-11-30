use xlqy_core::{
    active_shop_service, project_shop, reduce, ShopItemService, ShopSnap, UiEvent, UiModel,
    WindowId, WorldSnapshot,
};

#[test]
fn opening_before_any_catalogue_shows_an_empty_source_shop_without_fetching() {
    // Arrange
    let mut model = UiModel::default();
    let world = WorldSnapshot::default();
    // Act
    let effects = reduce(&mut model, UiEvent::OpenWindow(WindowId::Shop));
    // Assert
    assert!(effects.is_empty());
    assert!(!model.is_open(WindowId::Inventory));
    let shop = project_shop(&model, &world).expect("source empty shop must render");
    assert!(shop.items.is_empty());
    assert!(shop.shop_id.is_empty());
    assert!(
        world.shop.is_none(),
        "opening UI cannot fabricate authoritative catalogue state"
    );
}

#[test]
fn show_resets_service_cursor_and_preserves_the_last_catalogue() {
    // Arrange
    let mut model = UiModel::default();
    reduce(
        &mut model,
        UiEvent::SetShopService(Some(ShopItemService::Repair)),
    );
    let world = WorldSnapshot {
        shop: Some(ShopSnap {
            shop_id: "normal/杭州城/衣服".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    // Act
    let effects = reduce(&mut model, UiEvent::OpenWindow(WindowId::Shop));
    // Assert
    assert!(effects.is_empty());
    assert_eq!(project_shop(&model, &world).unwrap().service, None);
    assert_eq!(
        project_shop(&model, &world).unwrap().shop_id,
        "normal/杭州城/衣服"
    );
}

#[test]
fn empty_shop_service_uses_no_invented_npc_or_catalogue() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Shop));
    reduce(
        &mut model,
        UiEvent::SetShopService(Some(ShopItemService::Identify)),
    );
    // Act
    let service = active_shop_service(&model, &WorldSnapshot::default());
    // Assert
    let service = service.expect("source empty shop has service cursors");
    assert!(service.shop_id.is_empty() && service.npc_id.is_empty());
}

#[test]
fn assistant_selection_does_not_open_a_backpack_but_npc_shopfile_does() {
    for (kind, npc_id, expected) in [
        (xlqy_core::ShopKind::Normal, "", vec![WindowId::Shop]),
        (
            xlqy_core::ShopKind::Normal,
            "npc/merchant",
            vec![WindowId::Shop, WindowId::Inventory],
        ),
        (
            xlqy_core::ShopKind::Cash,
            "",
            vec![WindowId::Shop, WindowId::Inventory],
        ),
    ] {
        // Arrange
        let shop = ShopSnap {
            kind,
            npc_id: npc_id.into(),
            ..Default::default()
        };
        // Act
        let windows = xlqy_core::catalogue_windows(&shop);
        // Assert
        assert_eq!(windows, expected);
    }
}
