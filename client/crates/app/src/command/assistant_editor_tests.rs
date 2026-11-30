use super::{ClientCommand, CommandError};
use xlqy_core::{assistant::medicine::Edit, ServerAction};

#[test]
fn local_assistant_edits_cannot_be_sent_as_gameplay_commands() {
    for action in [
        ServerAction::AssistantMedicine(Edit::Master(true)),
        ServerAction::AssistantBasic(xlqy_core::assistant::basic::Edit::AutoTeam(true)),
        ServerAction::AssistantBasic(xlqy_core::assistant::basic::Edit::AutoRepair(true)),
        ServerAction::AssistantBasic(xlqy_core::assistant::basic::Edit::AutoIdentify(true)),
        ServerAction::AssistantBasic(xlqy_core::assistant::basic::Edit::AutoOpenPackage(true)),
        ServerAction::AssistantChat(xlqy_core::assistant::chat::Edit::Enabled(true)),
        ServerAction::AssistantFilters(xlqy_core::assistant::filters::Command::DiscardLegacy {
            activity: 4,
        }),
        ServerAction::AssistantProtection(xlqy_core::assistant::protection::Edit::AutoMount(true)),
        ServerAction::AssistantProtection(
            xlqy_core::assistant::protection::Edit::EfficiencyEnabled(true),
        ),
        ServerAction::AssistantSkill(xlqy_core::assistant::AssistantSkillEdit::Enabled {
            support: false,
            index: 0,
            enabled: true,
        }),
        ServerAction::AssistantActivityEnabled {
            kind: 4,
            enabled: true,
        },
    ] {
        // Arrange: no platform editor context is present at this boundary.
        // Act
        let result = ClientCommand::try_from(action);
        // Assert
        assert!(matches!(
            result,
            Err(CommandError::UnsupportedAction { .. })
        ));
    }
}

#[test]
fn learning_helper_is_a_closed_typed_gameplay_command() {
    // Arrange
    let discipline = xlqy_core::assistant::basic::LearningDiscipline::Life;

    // Act
    let command = ClientCommand::try_from(ServerAction::AssistantLearning(discipline));

    // Assert
    assert_eq!(command, Ok(ClientCommand::AssistantLearning(discipline)));
}

#[test]
fn exchange_helper_is_a_closed_typed_gameplay_command() {
    // Arrange
    let command = xlqy_core::assistant::basic::ExchangeCommand::Start(
        xlqy_core::assistant::basic::ExchangeKind::TrialStone,
    );

    // Act
    let encoded = ClientCommand::try_from(ServerAction::AssistantExchange(command));

    // Assert
    assert_eq!(encoded, Ok(ClientCommand::AssistantExchange(command)));
}
