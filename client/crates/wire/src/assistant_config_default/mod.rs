use crate::AssistantConfigState;

/// Matches the schema: `AssistantConfig.show_life:bool = true`, so a default
/// state and a decoded table without the field agree.
impl Default for AssistantConfigState {
    fn default() -> Self {
        Self {
            activities: Vec::new(),
            attack_skills: Vec::new(),
            support_skills: Vec::new(),
            medicine: Default::default(),
            meditation: Default::default(),
            escape: Default::default(),
            auto_mount: false,
            chat: Default::default(),
            auto_team: false,
            auto_repair: false,
            auto_open_package: false,
            efficiency: Default::default(),
            show_life: true,
            auto_capture: false,
            auto_open_treasure: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_shows_life_like_the_schema_default() {
        // Arrange / Act
        let state = AssistantConfigState::default();

        // Assert
        assert!(state.show_life);
    }
}
