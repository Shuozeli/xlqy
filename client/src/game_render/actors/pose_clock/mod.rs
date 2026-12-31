//! Source actor pose selection and looping frame clock.
//!
//! `KmNpc::ChangeState` (`blade2/src/KmNpc.cpp:2096-2099`) resets `m_Frame`
//! to zero whenever the actor enters a new state, and selects
//! `NPC_STAND`/`NPC_MSTAND` or `NPC_RUN`/`NPC_MRUN` from the mount
//! (`KmNpc.cpp:2103-2114`). `KmNpc::OnStand` (`KmNpc.cpp:627-631`) and
//! `OnRun` then call `KmObj::NextFrame` (`blade2/src/KmObj.cpp:441-448`)
//! every tick, which wraps `m_Frame` back to zero after `m_DirFrm`: stand,
//! mounted stand, run and mounted run are endless loops, never held frames.
//! The mounted composite contains the rider and the mount in one source
//! frame, so both always advance together.
//!
//! `KmNpc::DoRun` (`KmNpc.cpp:242-289`) calls `ChangeState(NPC_RUN)` from
//! attack, preparing magic and every other interruptible state, so an actual
//! Run always replaces a held cast/attack pose.

use bevy::platform::collections::HashMap;

use crate::ui;

#[cfg(test)]
mod tests;

/// Which input decided the local hero's displayed source action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PoseSource {
    Death,
    Sale,
    Locomotion,
    Preparation,
    Act,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LocalPoseInput<'a> {
    pub dead: bool,
    pub on_sale: bool,
    pub mounted: bool,
    pub moving: bool,
    pub preparation_action: Option<&'a str>,
    pub act: &'a str,
}

/// Select the local hero's source action and the input that owns its frame.
pub(crate) fn local_action<'a>(input: LocalPoseInput<'a>) -> (&'a str, PoseSource) {
    if input.dead {
        ("死亡", PoseSource::Death)
    } else if input.on_sale {
        ("打坐", PoseSource::Sale)
    } else if input.moving {
        // Source DoRun -> ChangeState(NPC_RUN) cancels cast/attack poses.
        let run = if input.mounted { "骑行" } else { "跑步" };
        (run, PoseSource::Locomotion)
    } else if input.mounted {
        ("骑站", PoseSource::Locomotion)
    } else if let Some(action) = input.preparation_action {
        (action, PoseSource::Preparation)
    } else if !input.act.is_empty() {
        (input.act, PoseSource::Act)
    } else {
        ("站立", PoseSource::Locomotion)
    }
}

/// Source idle/locomotion states whose frames loop through `NextFrame`.
/// 跳跃 also restarts at frame 0 on entering NPC_JUMP and lasts one cycle.
pub(crate) fn is_looping_locomotion(action: &str) -> bool {
    matches!(action, "站立" | "跑步" | "骑站" | "骑行" | "跳跃")
}

/// The same frame count and cadence used by `sprite::frame_url_with_override`.
pub(crate) fn clip_timing(descriptor: &ui::Sprite, action: &str) -> (usize, u64) {
    let clip = descriptor.actions.iter().find(|clip| clip.name == action);
    let frames = clip.map_or(descriptor.frames, |clip| clip.frames).max(1) as usize;
    let frame_ms = clip
        .map_or(descriptor.frame_ms, |clip| clip.frame_ms)
        .max(40) as u64;
    (frames, frame_ms)
}

/// Frame `phase_ms` after entering a looping state.
pub(crate) fn loop_frame(phase_ms: u64, frames: usize, frame_ms: u64) -> usize {
    let frames = frames.max(1);
    let step = phase_ms / frame_ms.max(1);
    usize::try_from(step % frames as u64).unwrap_or(0)
}

/// Per-actor state-entry time for looping poses.
#[derive(Default)]
pub(crate) struct PoseClock {
    entered: HashMap<String, (String, u64)>,
}

impl PoseClock {
    /// Tracked actors (resource probe).
    pub(crate) fn len(&self) -> usize {
        self.entered.len()
    }

    /// Milliseconds since `actor` entered `pose`. A different pose restarts at
    /// zero exactly like `ChangeState`; a direction change does not.
    pub(crate) fn phase_ms(&mut self, actor: &str, pose: &str, now_ms: u64) -> u64 {
        let entry = self
            .entered
            .entry(actor.to_owned())
            .or_insert_with(|| (pose.to_owned(), now_ms));
        if entry.0 != pose {
            *entry = (pose.to_owned(), now_ms);
        }
        now_ms.saturating_sub(entry.1)
    }

    pub(crate) fn frame(
        &mut self,
        actor: &str,
        descriptor: &ui::Sprite,
        pose: &str,
        now_ms: u64,
    ) -> usize {
        let (frames, frame_ms) = clip_timing(descriptor, pose);
        loop_frame(self.phase_ms(actor, pose, now_ms), frames, frame_ms)
    }
}

/// Order a clip's compatible frames so the closest earlier frame is tried
/// first. A cold frame then keeps the previous pose visible instead of
/// snapping the animation back to frame zero every time it advances.
pub(crate) fn recent_first<T>(mut frames: Vec<T>, requested: usize) -> Vec<T> {
    if frames.is_empty() {
        return frames;
    }
    let requested = requested.min(frames.len() - 1);
    frames.rotate_left(requested);
    // [requested, requested+1, ..., requested-1] -> [requested-1, ..., requested+1]
    let current = frames.remove(0);
    frames.reverse();
    frames.push(current);
    frames
}
