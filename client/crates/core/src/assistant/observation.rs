use crate::{MapCoord, SkillDef, SkillEntry, SkillPresentation};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssistantActionKind {
    #[default]
    Unspecified,
    BasicAttack,
    Skill,
    Pickup,
    UseItem,
    Death,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssistantActionResultKind {
    #[default]
    Unspecified,
    Accepted,
    Rejected,
    Hit,
    Miss,
    Killed,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssistantActionObservation {
    pub kind: AssistantActionKind,
    pub result: AssistantActionResultKind,
    pub actor_id: String,
    pub target_id: String,
    pub skill_id: String,
    pub ability: String,
    pub client_action_id: u64,
    pub target_x: u16,
    pub target_y: u16,
    pub target_life: i32,
    pub target_life_max: i32,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AssistantSkillLoadoutObservation {
    pub skills: Vec<SkillEntry>,
    pub quick_skill_ids: [String; 10],
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssistantNavigationObservation {
    pub navigation_id: u64,
    pub target_id: String,
    pub status: AssistantNavigationStatus,
    pub player_x: i32,
    pub player_y: i32,
    pub request_end: MapCoord,
    pub effective_end: MapCoord,
    pub target_was_blocked: bool,
    pub waypoints: Vec<MapCoord>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssistantNavigationStatus {
    #[default]
    Requested,
    PathAccepted,
    Progress,
    Reached,
    Rejected,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AssistantObservation {
    SkillCatalogue(Vec<SkillDef>),
    SkillLoadout(AssistantSkillLoadoutObservation),
    Action(AssistantActionObservation),
    SkillPresentation(SkillPresentation),
    Navigation(AssistantNavigationObservation),
}

/// Testable projection of the ordered observation stream. The full state
/// machine will consume the same observations; this snapshot keeps only the
/// latest event of each ephemeral kind, so the migration cannot leak memory
/// while auto combat is still disabled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AssistantInputState {
    pub observations_applied: u64,
    pub loadout: AssistantSkillLoadoutObservation,
    pub skill_defs: Vec<SkillDef>,
    pub last_action: Option<AssistantActionObservation>,
    pub last_skill_presentation: Option<SkillPresentation>,
    pub last_navigation: Option<AssistantNavigationObservation>,
}

impl AssistantInputState {
    pub fn apply(&mut self, observation: AssistantObservation) {
        self.observations_applied = self.observations_applied.saturating_add(1);
        match observation {
            AssistantObservation::SkillCatalogue(skill_defs) => self.skill_defs = skill_defs,
            AssistantObservation::SkillLoadout(loadout) => self.loadout = loadout,
            AssistantObservation::Action(action) => self.last_action = Some(action),
            AssistantObservation::SkillPresentation(event) => {
                self.last_skill_presentation = Some(event)
            }
            AssistantObservation::Navigation(navigation) => self.last_navigation = Some(navigation),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_state_keeps_typed_loadout_and_correlated_action() {
        let mut state = AssistantInputState::default();
        let mut quick_skill_ids: [String; 10] = Default::default();
        quick_skill_ids[0] = "儒家/火系/014".into();
        state.apply(AssistantObservation::SkillLoadout(
            AssistantSkillLoadoutObservation {
                skills: vec![SkillEntry {
                    skill_id: quick_skill_ids[0].clone(),
                    name: "三昧真火".into(),
                    level: 9,
                    cooldown: 0,
                    exp: 0,
                }],
                quick_skill_ids,
            },
        ));
        state.apply(AssistantObservation::SkillCatalogue(vec![SkillDef {
            skill_id: "儒家/火系/014".into(),
            automation: crate::SkillAutomation {
                function: crate::SkillFunction::Attack,
                ..Default::default()
            },
            ..Default::default()
        }]));
        state.apply(AssistantObservation::Action(AssistantActionObservation {
            kind: AssistantActionKind::Skill,
            result: AssistantActionResultKind::Accepted,
            skill_id: "儒家/火系/014".into(),
            client_action_id: 42,
            ..Default::default()
        }));
        state.apply(AssistantObservation::Navigation(
            AssistantNavigationObservation {
                navigation_id: 7,
                target_id: "npc-7".into(),
                status: AssistantNavigationStatus::PathAccepted,
                ..Default::default()
            },
        ));

        assert_eq!(state.observations_applied, 4);
        assert_eq!(state.loadout.quick_skill_ids[0], "儒家/火系/014");
        assert_eq!(state.last_action.unwrap().client_action_id, 42);
        assert_eq!(state.last_navigation.unwrap().navigation_id, 7);
        assert!(state.skill_defs[0].automation.function.is_offensive());
    }
}
