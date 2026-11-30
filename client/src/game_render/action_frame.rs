//! Source action frame selection for actor sprites (Playback::Once).

pub(super) fn source_actor_action_frame(
    sprite: Option<&crate::ui::Sprite>,
    action_name: &str,
    phase_ms: u64,
) -> Option<usize> {
    let action = sprite?
        .actions
        .iter()
        .find(|action| action.name == action_name)?;
    match xlqy_core::select_frame(
        phase_ms,
        action.frames.max(1) as usize,
        action.frame_ms.max(40) as u64,
        xlqy_core::Playback::Once,
    ) {
        xlqy_core::FrameSelection::Active { frame, .. } => Some(frame),
        xlqy_core::FrameSelection::Finished => None,
    }
}

pub(super) fn source_actor_action_frame_held(
    sprite: Option<&crate::ui::Sprite>,
    action_name: &str,
    phase_ms: u64,
) -> Option<usize> {
    let action = sprite?
        .actions
        .iter()
        .find(|action| action.name == action_name)?;
    match xlqy_core::select_frame(
        phase_ms,
        action.frames.max(1) as usize,
        action.frame_ms.max(40) as u64,
        xlqy_core::Playback::Once,
    ) {
        xlqy_core::FrameSelection::Active { frame, .. } => Some(frame),
        xlqy_core::FrameSelection::Finished => Some(action.frames.max(1) as usize - 1),
    }
}

pub(super) fn active_actor_action_frame(
    sprite: Option<&crate::ui::Sprite>,
    walker: &crate::Walker,
    now_seconds: f64,
) -> Option<usize> {
    if walker.act.is_empty() {
        return None;
    }
    let phase_ms = ((now_seconds - walker.act_started_at).max(0.0) * 1_000.0).round() as u64;
    source_actor_action_frame(sprite, &walker.act, phase_ms)
}
