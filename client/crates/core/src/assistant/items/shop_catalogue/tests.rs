use super::AssistantShop;
use crate::{assistant::items::*, ServerAction, WorldSnapshot};

#[test]
fn every_source_category_selects_its_typed_catalogue_without_fabricating_an_npc() {
    for (shop, title) in AssistantShop::ALL.into_iter().zip([
        "布料", "菜店", "宠物", "当铺", "符纸", "护腕", "酒楼", "客栈", "粮店", "帽子", "佩戴",
        "肉铺", "丝线", "武器", "鞋子", "药铺", "衣服", "杂货", "坐骑",
    ]) {
        // Arrange
        let world = WorldSnapshot::default();
        let mut model = ItemListModel {
            container: ItemContainer::Bag,
            ..Default::default()
        };
        // Act
        let actions = update_items(&mut model, &world, ItemListEvent::SelectShop(shop));
        // Assert
        assert_eq!(shop.title(), title);
        assert_eq!(shop.catalogue_id(), format!("normal/杭州城/{title}"));
        assert_eq!(actions, vec![ServerAction::OpenAssistantShop(shop)]);
        assert_eq!(model.selected_shop, shop);
        assert_eq!(model.container, ItemContainer::Bag);
        assert_eq!(project_items(&model, &world).selected_shop, shop);
        assert!(
            world.shop.is_none(),
            "catalogue must come from server, not the fake backend"
        );
    }
}

#[test]
fn original_initial_cloth_selection_does_not_invent_a_loaded_catalogue() {
    // Arrange
    let model = ItemListModel::default();
    let world = WorldSnapshot::default();
    // Act
    let view = project_items(&model, &world);
    // Assert
    assert_eq!(view.selected_shop, AssistantShop::Cloth);
    assert!(world.shop.is_none());
}
