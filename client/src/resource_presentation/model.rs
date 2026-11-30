#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceFeedbackPhase {
    Preparing,
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceFeedback {
    pub phase: ResourceFeedbackPhase,
    pub actor_id: String,
    pub target_id: String,
    pub skill_id: String,
    pub direction: u8,
    pub treasure_delay_ms: Option<u32>,
}

pub fn source_actor_action(skill_id: &str) -> Option<&'static str> {
    match skill_id {
        "生活/挖矿" => Some("采矿"),
        "生活/采集" | "生活/剥取" => Some("采集"),
        _ => None,
    }
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn feedback_from_action(
    kind: u8,
    result: u8,
    reason: &str,
    actor_id: &str,
    target_id: &str,
    skill_id: &str,
    direction: u8,
    ability: &str,
    resource_delay_seconds: u8,
) -> Option<ResourceFeedback> {
    let treasure = ability == "打开宝箱" && skill_id.is_empty();
    if kind != 3 || (!treasure && source_actor_action(skill_id).is_none()) {
        return None;
    }
    let phase = match (result, reason) {
        (1, "preparing") => ResourceFeedbackPhase::Preparing,
        (2..=4, _) => ResourceFeedbackPhase::Finished,
        _ => return None,
    };
    Some(ResourceFeedback {
        phase,
        actor_id: actor_id.to_owned(),
        target_id: target_id.to_owned(),
        skill_id: skill_id.to_owned(),
        direction,
        treasure_delay_ms: treasure.then_some(u32::from(resource_delay_seconds) * 1_000),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_life_skills_select_the_original_actor_actions() {
        // Arrange
        let cases = [
            ("生活/挖矿", "采矿"),
            ("生活/采集", "采集"),
            ("生活/剥取", "采集"),
        ];

        // Act
        let actions = cases
            .iter()
            .map(|(skill_id, _)| source_actor_action(skill_id))
            .collect::<Vec<_>>();

        // Assert
        assert_eq!(actions, cases.map(|(_, action)| Some(action)).to_vec());
    }

    #[test]
    fn accepted_resource_preparation_and_completion_become_typed_feedback() {
        // Arrange
        let actor = "entity/player/矿工";
        let target = "entity/resource/ore";

        // Act
        let preparing =
            feedback_from_action(3, 1, "preparing", actor, target, "生活/挖矿", 5, "采矿", 0);
        let completed = feedback_from_action(3, 3, "", actor, target, "生活/挖矿", 5, "采矿", 0);
        let interrupted = feedback_from_action(
            3,
            2,
            "interrupted-by-movement",
            actor,
            target,
            "生活/剥取",
            5,
            "剥取",
            0,
        );

        // Assert
        assert_eq!(
            preparing.as_ref().map(|feedback| feedback.phase),
            Some(ResourceFeedbackPhase::Preparing)
        );
        assert_eq!(
            preparing.as_ref().map(|feedback| feedback.direction),
            Some(5)
        );
        assert_eq!(
            completed.as_ref().map(|feedback| feedback.phase),
            Some(ResourceFeedbackPhase::Finished)
        );
        assert_eq!(
            interrupted.as_ref().map(|feedback| feedback.phase),
            Some(ResourceFeedbackPhase::Finished)
        );
        assert!(feedback_from_action(1, 3, "", actor, target, "", 5, "", 0).is_none());
    }
}
