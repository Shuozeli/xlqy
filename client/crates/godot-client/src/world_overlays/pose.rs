//! Which action and frame an actor shows.

use std::collections::HashMap;

use glam::Vec2;
use xlqy_core::{select_frame, FrameSelection, Playback};

use super::one_shot::OneShotClips;
use crate::ui;

// ── 2. Per-Sprite Frame Geometry & Head Overlay Anchor (`overlay_frame_top`) ──

pub fn clip_timing(descriptor: &ui::Sprite, action: &str) -> (usize, u64) {
    let clip = descriptor.actions.iter().find(|clip| clip.name == action);
    let frames = clip.map_or(descriptor.frames, |clip| clip.frames).max(1) as usize;
    let frame_ms = clip
        .map_or(descriptor.frame_ms, |clip| clip.frame_ms)
        .max(40) as u64;
    (frames, frame_ms)
}

pub fn loop_frame(phase_ms: u64, frames: usize, frame_ms: u64) -> usize {
    let frames = frames.max(1);
    let step = phase_ms / frame_ms.max(1);
    usize::try_from(step % frames as u64).unwrap_or(0)
}

pub fn first_frame_offset_y(
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
) -> f32 {
    let Some(descriptor) = descriptor else {
        return 0.0;
    };
    let act = action.and_then(|name| descriptor.actions.iter().find(|a| a.name == name));
    let dirs = act
        .filter(|a| a.dirs > 0)
        .map_or(descriptor.dirs, |a| a.dirs)
        .max(1);
    let dir_idx = direction.rem_euclid(dirs) as usize;
    act.and_then(|entry| entry.first_frame_offset_y_by_direction.get(dir_idx))
        .or_else(|| descriptor.first_frame_offset_y_by_direction.get(dir_idx))
        .copied()
        .unwrap_or_default()
}

pub fn overlay_frame_top(
    world_position: Vec2,
    descriptor: Option<&ui::Sprite>,
    direction: i64,
    action: Option<&str>,
) -> f32 {
    let actor_center_y = descriptor.map_or(80.0, |sprite| {
        let act = action.and_then(|name| sprite.actions.iter().find(|a| a.name == name));
        act.filter(|a| a.fh > 0.0).map_or(sprite.cy, |a| a.cy)
    });
    world_position.y - actor_center_y + first_frame_offset_y(descriptor, direction, action)
}

// ── 3. Actor Pose, One-Shot Swings, Death Hold & Corpse Fade ──────────────────

pub const MAGIC_ACTION: &str = "法术";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoseSource {
    Death,
    Sale,
    Locomotion,
    Preparation,
    Act,
}

#[derive(Clone, Copy, Debug)]
pub struct LocalPoseInput<'a> {
    pub dead: bool,
    pub on_sale: bool,
    pub mounted: bool,
    pub moving: bool,
    pub preparation_action: Option<&'a str>,
    pub act: &'a str,
}

pub fn local_action<'a>(input: LocalPoseInput<'a>) -> (&'a str, PoseSource) {
    if input.dead {
        ("死亡", PoseSource::Death)
    } else if input.on_sale {
        ("打坐", PoseSource::Sale)
    } else if input.moving {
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

pub fn is_looping_locomotion(action: &str) -> bool {
    matches!(action, "站立" | "跑步" | "骑站" | "骑行" | "跳跃")
}

/// Authoritative wire `Entity.state` -> clip name (`remote_action/projection.rs`).
pub fn remote_action_select(entity: &ui::Entity) -> Option<&'static str> {
    if entity.on_sale {
        Some("打坐")
    } else if entity.kind == "corpse"
        || entity.state == 8
        || crate::corpse_peeling::is_dead_enemy(entity)
    {
        Some("死亡")
    } else if entity.kind == "player" {
        ui::appearance_action_name(entity.appearance_action).or_else(|| remote_locomotion(entity))
    } else {
        remote_locomotion(entity)
    }
}

fn remote_locomotion(entity: &ui::Entity) -> Option<&'static str> {
    match entity.state {
        2 => Some("跑步"),
        3 if entity.kind == "player" => Some("打坐"),
        4 => Some("骑站"),
        5 => Some("骑行"),
        6 if entity.kind == "player" => Some(xlqy_core::jump::JUMP_ACTION),
        7 if matches!(entity.kind.as_str(), "enemy" | "pet" | "summon") => Some("攻击"),
        9 if entity.kind == "player" => Some("采矿"),
        10 if entity.kind == "player" => Some("采集"),
        13 if entity.kind == "player" => Some(MAGIC_ACTION),
        13 if matches!(entity.kind.as_str(), "enemy" | "summon") => Some("攻击"),
        _ => None,
    }
}

pub fn source_actor_action_frame(
    sprite: Option<&ui::Sprite>,
    action_name: &str,
    phase_ms: u64,
) -> Option<usize> {
    let action = sprite?
        .actions
        .iter()
        .find(|action| action.name == action_name)?;
    match select_frame(
        phase_ms,
        action.frames.max(1) as usize,
        action.frame_ms.max(40) as u64,
        Playback::Once,
    ) {
        FrameSelection::Active { frame, .. } => Some(frame),
        FrameSelection::Finished => None,
    }
}

pub fn source_actor_action_frame_held(
    sprite: Option<&ui::Sprite>,
    action_name: &str,
    phase_ms: u64,
) -> Option<usize> {
    let action = sprite?
        .actions
        .iter()
        .find(|action| action.name == action_name)?;
    match select_frame(
        phase_ms,
        action.frames.max(1) as usize,
        action.frame_ms.max(40) as u64,
        Playback::Once,
    ) {
        FrameSelection::Active { frame, .. } => Some(frame),
        FrameSelection::Finished => Some(action.frames.max(1) as usize - 1),
    }
}

#[derive(Default)]
pub struct PoseClock {
    pub(super) entered: HashMap<String, (String, u64)>,
}

impl PoseClock {
    pub fn phase_ms(&mut self, actor: &str, pose: &str, now_ms: u64) -> u64 {
        let entry = self
            .entered
            .entry(actor.to_owned())
            .or_insert_with(|| (pose.to_owned(), now_ms));
        if entry.0 != pose {
            *entry = (pose.to_owned(), now_ms);
        }
        now_ms.saturating_sub(entry.1)
    }

    pub fn frame(
        &mut self,
        actor: &str,
        descriptor: &ui::Sprite,
        pose: &str,
        now_ms: u64,
    ) -> usize {
        let (frames, frame_ms) = clip_timing(descriptor, pose);
        loop_frame(self.phase_ms(actor, pose, now_ms), frames, frame_ms)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.entered.retain(|id, _| keep(id));
    }
}

#[derive(Default)]
pub struct ActorStateClock {
    pub(super) states: HashMap<String, (i64, u64)>,
}

impl ActorStateClock {
    pub fn phase_ms(&mut self, actor_id: &str, state: i64, now_ms: u64) -> u64 {
        let entry = self
            .states
            .entry(actor_id.to_owned())
            .or_insert((state, now_ms));
        if entry.0 != state {
            *entry = (state, now_ms);
        }
        now_ms.saturating_sub(entry.1)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.states.retain(|id, _| keep(id));
    }
}

pub fn remote_pose(
    entity: &ui::Entity,
    state_phase_ms: u64,
    clips: &mut OneShotClips,
    now_ms: u64,
) -> (Option<&'static str>, Option<usize>) {
    let selected = remote_action_select(entity);
    if selected == Some("死亡") {
        clips.forget(&entity.id);
        let frame = source_actor_action_frame_held(entity.sprite.as_ref(), "死亡", state_phase_ms);
        return (selected, frame);
    }
    if entity.on_sale || matches!(entity.state, 2 | 5 | 6) {
        clips.forget(&entity.id);
    } else if let Some(descriptor) = entity.sprite.as_ref() {
        if selected == Some("攻击") {
            clips.enter_attack_state(&entity.id, now_ms.saturating_sub(state_phase_ms));
        }
        if let Some((action, frame)) = clips.frame(&entity.id, descriptor, now_ms) {
            return (Some(action), Some(frame));
        }
    }
    let selected = selected.filter(|action| *action != "攻击");
    let pose = selected.unwrap_or("站立");
    let frame = if pose == MAGIC_ACTION {
        source_actor_action_frame_held(entity.sprite.as_ref(), MAGIC_ACTION, state_phase_ms)
    } else {
        entity
            .sprite
            .as_ref()
            .filter(|_| is_looping_locomotion(pose))
            .map(|descriptor| {
                let (frames, frame_ms) = clip_timing(descriptor, pose);
                loop_frame(state_phase_ms, frames, frame_ms)
            })
    };
    (selected, frame)
}
