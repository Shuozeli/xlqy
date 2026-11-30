use super::ClientCommand;
use xlqy_core::{assistant::items::AssistantShop, ServerAction};

#[test]
fn source_assistant_catalogues_use_existing_binary_shop_command_without_npc() {
    for shop in AssistantShop::ALL {
        // Arrange
        let action = ServerAction::OpenAssistantShop(shop);
        // Act
        let command = ClientCommand::try_from(action);
        // Assert
        assert_eq!(
            command.unwrap(),
            ClientCommand::OpenShop {
                shop_id: shop.catalogue_id(),
                npc_id: String::new(),
            }
        );
    }
}
#[test]
fn ranking_categories_use_typed_commands_without_legacy_verbs() {
    for category in xlqy_core::ranking::RankingCategory::ALL {
        // Arrange
        let action = xlqy_core::ServerAction::RequestRanking(category);
        // Act
        let command = crate::ClientCommand::try_from(action).unwrap();
        // Assert
        assert!(
            matches!(command, crate::ClientCommand::RequestRanking(actual) if actual == category)
        );
    }
}
