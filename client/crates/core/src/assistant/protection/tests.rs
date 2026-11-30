use super::{Color, Edit, Resource};

#[test]
fn protection_edits_remain_local_typed_intents() {
    for edit in [
        Edit::MeditationMaster(true),
        Edit::MeditationEnabled(Resource::PetLife, true),
        Edit::MeditationThreshold(Resource::Mana, -7),
        Edit::EscapeMaster(true),
        Edit::EscapeColor(Color::Gold, true),
        Edit::AutoMount(true),
        Edit::EfficiencyEnabled(true),
        Edit::EfficiencyInterval(-7),
    ] {
        // Arrange
        let mut model = crate::UiModel::default();
        // Act
        let actions = crate::reduce(&mut model, crate::UiEvent::AssistantProtection(edit));
        // Assert
        assert_eq!(
            actions,
            vec![crate::ServerAction::AssistantProtection(edit)]
        );
    }
}
