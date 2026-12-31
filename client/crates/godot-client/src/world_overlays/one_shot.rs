//! Blows and other actions that play once.

use std::collections::{HashMap, HashSet};

use super::pose::clip_timing;
use crate::ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OneShotClip {
    pub(super) action: &'static str,
    pub(super) started_ms: u64,
}

#[derive(Default)]
pub struct OneShotClips {
    clips: HashMap<String, OneShotClip>,
    entries: HashMap<String, u64>,
    hits: HashMap<String, u64>,
    cast_ids: HashMap<String, String>,
}

pub fn attack_clip(ability: &str) -> Option<&'static str> {
    match ability {
        "攻01" => Some("攻01"),
        "攻02" => Some("攻02"),
        "攻击" => Some("攻击"),
        _ => None,
    }
}

impl OneShotClips {
    pub fn start(&mut self, actor: &str, action: &'static str, now_ms: u64) {
        self.clips.insert(
            actor.to_owned(),
            OneShotClip {
                action,
                started_ms: now_ms,
            },
        );
    }

    pub fn start_cast(&mut self, actor: &str, cast_id: &str, action: &'static str, now_ms: u64) {
        if !cast_id.is_empty() && self.cast_ids.get(actor).is_some_and(|id| id == cast_id) {
            return;
        }
        self.cast_ids.insert(actor.to_owned(), cast_id.to_owned());
        self.start(actor, action, now_ms);
    }

    pub fn enter_attack_state(&mut self, actor: &str, entered_ms: u64) {
        if self.entries.get(actor) != Some(&entered_ms) {
            self.entries.insert(actor.to_owned(), entered_ms);
            self.start(actor, "攻击", entered_ms);
        }
    }

    pub fn hit(&mut self, actor: &str, now_ms: u64) {
        self.hits.insert(actor.to_owned(), now_ms);
    }

    pub fn frame(
        &mut self,
        actor: &str,
        descriptor: &ui::Sprite,
        now_ms: u64,
    ) -> Option<(&'static str, usize)> {
        if let Some(hit_ms) = self.hits.remove(actor) {
            self.align_hit(actor, descriptor, hit_ms);
        }
        let clip = *self.clips.get(actor)?;
        if !descriptor
            .actions
            .iter()
            .any(|action| action.name == clip.action)
        {
            self.clips.remove(actor);
            return None;
        }
        let (frames, frame_ms) = clip_timing(descriptor, clip.action);
        let frame = now_ms.saturating_sub(clip.started_ms) / frame_ms.max(1);
        match usize::try_from(frame).ok().filter(|f| *f < frames) {
            Some(f) => Some((clip.action, f)),
            None => {
                self.clips.remove(actor);
                None
            }
        }
    }

    fn align_hit(&mut self, actor: &str, descriptor: &ui::Sprite, hit_ms: u64) {
        let (frames, frame_ms) = clip_timing(descriptor, "攻击");
        let length = frames as u64 * frame_ms;
        let hit_offset = frames.saturating_sub(3) as u64 * frame_ms;
        match self.clips.get_mut(actor) {
            Some(clip)
                if clip.action == "攻击" && hit_ms.saturating_sub(clip.started_ms) < length =>
            {
                clip.started_ms = hit_ms.saturating_sub(hit_offset);
            }
            _ => self.start(actor, "攻击", hit_ms),
        }
    }

    pub fn forget(&mut self, actor: &str) {
        self.clips.remove(actor);
        self.hits.remove(actor);
    }

    pub fn retain_visible(&mut self, visible: &HashSet<&str>) {
        self.clips.retain(|a, _| visible.contains(a.as_str()));
        self.entries.retain(|a, _| visible.contains(a.as_str()));
        self.hits.retain(|a, _| visible.contains(a.as_str()));
        self.cast_ids.retain(|a, _| visible.contains(a.as_str()));
    }

    pub fn apply_outcome(
        &mut self,
        local_actor_id: &str,
        outcome: &xlqy_wire::ActionOutcome,
        now_ms: u64,
    ) {
        if outcome.kind != 1 || outcome.actor_id == local_actor_id {
            return;
        }
        let peer = outcome.actor_id.starts_with("entity/player/");
        match (peer, outcome.result) {
            (true, 1) => {
                if let Some(action) = attack_clip(&outcome.ability).filter(|a| *a != "攻击") {
                    self.start(&outcome.actor_id, action, now_ms);
                }
            }
            (false, 3..=5) => self.hit(&outcome.actor_id, now_ms),
            _ => {}
        }
    }
}
