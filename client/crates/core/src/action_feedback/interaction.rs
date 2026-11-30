use crate::WorldSnapshot;

/// Resource preparation cancellation is a normal transition, not a user error.
/// Original Assistant.cpp Run/GetDownMount invokes DoStand; KmNpc::DoStand
/// changes state and sends standing without adding a resource-error chat line.
/// Preserve the protocol event for cast retirement; only its chat projection
/// is quiet, and only for these known resource skills and cancellation reasons.
pub fn record_interaction_rejection(
    world: &mut WorldSnapshot,
    actor_id: &str,
    skill_id: &str,
    ability: &str,
    reason: &str,
) -> bool {
    let deliberate_resource_cancellation =
        matches!(skill_id, "生活/采集" | "生活/挖矿" | "生活/剥取")
            || (skill_id.is_empty() && ability == "打开宝箱");
    if deliberate_resource_cancellation
        && matches!(reason, "interrupted-by-action" | "interrupted-by-movement")
    {
        return false;
    }
    // GameServer SendSpcExploreItem: "在这里采集挖矿需要角色达到%d级".
    if let Some(level) = reason.strip_prefix("player-level-too-low:") {
        if level.parse::<u32>().is_ok() {
            let message = crate::tr!(fmt "在这里采集挖矿需要角色达到{level}级");
            return super::record_rejection(world, actor_id, &message);
        }
    }
    let source_message = match (skill_id, reason) {
        ("生活/采集", "life-skill-level-too-low") => crate::tr!("摘取需要更高的技能等级"),
        ("生活/挖矿", "life-skill-level-too-low") => crate::tr!("采矿需要更高的技能等级"),
        ("生活/剥取", "life-skill-level-too-low") => crate::tr!("剥取这个动物需要更高的技能等级"),
        ("生活/采集", "life-skill-not-learned") => crate::tr!("无法摘取，请找生活技能指导员学习摘取技能"),
        ("生活/挖矿", "life-skill-not-learned") => crate::tr!("无法采矿，请找生活技能指导员学习采矿技能"),
        ("生活/剥取", "life-skill-not-learned") => crate::tr!("无法剥取，请找生活技能指导员学习剥取技能"),
        _ => reason,
    };
    super::record_rejection(world, actor_id, source_message)
}
