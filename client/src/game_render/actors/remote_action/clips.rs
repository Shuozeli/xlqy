//! Per-actor one-shot attack clips.
//!
//! `KmNpc::ChangeState(NPC_ATTACK)` restarts the attack clip at frame 0 and
//! `KmNpc::OnAttack` (blade2/src/KmNpc.cpp:766-810) plays it once, then
//! changes back to NPC_STAND when the frame wraps. Peers replay a broadcast
//! Accepted basic attack the same way (`KmMpc` NPC_ATTACK command).

use bevy::platform::collections::{HashMap, HashSet};

use crate::game_render::actors::pose_clock;
use crate::ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Clip {
    action: &'static str,
    started_ms: u64,
}

#[derive(Default)]
pub(crate) struct OneShotClips {
    clips: HashMap<String, Clip>,
    /// The NPC_ATTACK state entry already started for each actor.
    entries: HashMap<String, u64>,
    /// Server hit times not yet aligned to a clip.
    hits: HashMap<String, u64>,
    /// Last remote ultimate cast_id started per actor so multi-target Released
    /// presentations for one cast do not restart the animation.
    cast_ids: HashMap<String, String>,
}

/// The source clip name of a basic attack ability.
pub(crate) fn attack_clip(ability: &str) -> Option<&'static str> {
    match ability {
        "攻01" => Some("攻01"),
        "攻02" => Some("攻02"),
        "攻击" => Some("攻击"),
        _ => None,
    }
}

impl OneShotClips {
    /// Tracked actors over all three maps (resource probe).
    pub(crate) fn len(&self) -> usize {
        self.clips.len() + self.entries.len() + self.hits.len()
    }

    /// Play `action` once from frame 0 at `now_ms`.
    pub(crate) fn start(&mut self, actor: &str, action: &'static str, now_ms: u64) {
        self.clips.insert(
            actor.to_owned(),
            Clip {
                action,
                started_ms: now_ms,
            },
        );
    }

    /// Start a remote warrior ultimate clip once per `cast_id`.
    pub(crate) fn start_cast(
        &mut self,
        actor: &str,
        cast_id: &str,
        action: &'static str,
        now_ms: u64,
    ) {
        if !cast_id.is_empty() && self.cast_ids.get(actor).is_some_and(|id| id == cast_id) {
            return;
        }
        self.cast_ids.insert(actor.to_owned(), cast_id.to_owned());
        self.start(actor, action, now_ms);
    }

    /// The actor entered NPC_ATTACK at `entered_ms`; each entry plays once.
    pub(crate) fn enter_attack_state(&mut self, actor: &str, entered_ms: u64) {
        if self.entries.get(actor) != Some(&entered_ms) {
            self.entries.insert(actor.to_owned(), entered_ms);
            self.start(actor, "攻击", entered_ms);
        }
    }

    /// A server hit by this actor at `now_ms`, aligned on the next frame.
    pub(crate) fn hit(&mut self, actor: &str, now_ms: u64) {
        self.hits.insert(actor.to_owned(), now_ms);
    }

    /// The running clip and its frame; a finished clip is dropped.
    pub(crate) fn frame(
        &mut self,
        actor: &str,
        descriptor: &ui::Sprite,
        now_ms: u64,
    ) -> Option<(&'static str, usize)> {
        if let Some(hit_ms) = self.hits.remove(actor) {
            self.align_hit(actor, descriptor, hit_ms);
        }
        let clip = *self.clips.get(actor)?;
        if !descriptor.actions.iter().any(|action| action.name == clip.action) {
            self.clips.remove(actor);
            return None;
        }
        let (frames, frame_ms) = pose_clock::clip_timing(descriptor, clip.action);
        let frame = now_ms.saturating_sub(clip.started_ms) / frame_ms;
        match usize::try_from(frame).ok().filter(|frame| *frame < frames) {
            Some(frame) => Some((clip.action, frame)),
            None => {
                self.clips.remove(actor);
                None
            }
        }
    }

    /// A running attack is shifted so its `m_DirFrm - 3` hit frame shows at
    /// the server hit; with none running a new swing starts there.
    fn align_hit(&mut self, actor: &str, descriptor: &ui::Sprite, hit_ms: u64) {
        let (frames, frame_ms) = pose_clock::clip_timing(descriptor, "攻击");
        let length = frames as u64 * frame_ms;
        let hit_offset = crate::game_render::local_swing::hit_frame(frames) as u64 * frame_ms;
        match self.clips.get_mut(actor) {
            Some(clip)
                if clip.action == "攻击" && hit_ms.saturating_sub(clip.started_ms) < length =>
            {
                clip.started_ms = hit_ms.saturating_sub(hit_offset);
            }
            _ => self.start(actor, "攻击", hit_ms),
        }
    }

    /// Run, death and sale replace any attack (`DoRun`/`DoDie` ChangeState).
    pub(crate) fn forget(&mut self, actor: &str) {
        self.clips.remove(actor);
        self.hits.remove(actor);
    }

    /// Drop every actor that is no longer visible.
    pub(crate) fn retain_visible(&mut self, visible: &HashSet<&str>) {
        self.clips
            .retain(|actor, _| visible.contains(actor.as_str()));
        self.entries
            .retain(|actor, _| visible.contains(actor.as_str()));
        self.hits
            .retain(|actor, _| visible.contains(actor.as_str()));
        self.cast_ids
            .retain(|actor, _| visible.contains(actor.as_str()));
    }
}
