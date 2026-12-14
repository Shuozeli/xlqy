//! Source-accurate world rendering rules shared with the Web/Desktop (`game_render`)
//! client: `KmObj::DrawName` nameplates & 5-tier `MonsterGrade` / PK colors,
//! `KmMpc::DrawMenpai` guild titles, `overlay_frame_top` per-sprite head anchors,
//! `remote_action` + `OneShotClips` + `PoseClock` animation state machines,
//! `CorpseFadeTracker` (`尸体=0`), `KmMapDraw::InsertObj` (`KmQuad::Compare`)
//! painter ordering, `KmHurtEffect` bitmap hurt/EXP digits, `KmMpc::DrawChat`
//! overhead speech bubbles, and `SkillVisualDeclaration` parsing.

use std::collections::{HashMap, HashSet};

use glam::Vec2;
use godot::builtin::Color;
use serde_json::Value;
use xlqy_core::{
    select_frame, AscensionClass, EntityInteraction, FrameSelection, MapPresentationEvent,
    MapPresentationKind, MapSceneObject, MonsterGrade, Playback, SkillPresentation,
    SkillPresentationKind, SkillStageDeclaration, SkillVisualDeclaration, SkillVisualInstance,
    SkillVisualPlacement, SkillVisualStage,
};

use crate::ui;

#[inline]
pub const fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

// ── 1. Overhead Nameplates, WuXing, MonsterGrade & PK Colors (`KmObj::DrawName`) ──

/// `static char* WuXing[]` (`KmObj.cpp:19`); index 0 never prints.
const WU_XING: [&str; 6] = ["无", "金", "木", "水", "火", "土"];

/// Exact overhead label text from `KmObj::DrawName` (`blade2/src/KmObj.cpp:168-238`).
pub fn entity_label(entity: &ui::Entity) -> Option<String> {
    let name = entity.name.as_str();
    if name.is_empty() {
        return None;
    }
    match entity.kind.as_str() {
        "enemy" | "corpse" | "npc" | "task" => {
            let disp = xlqy_core::i18n::display_name(name);
            let name_ref: &str = disp.as_ref();
            if crate::corpse_peeling::is_dead_task_object(entity) {
                return None;
            }
            if crate::corpse_peeling::is_dead_enemy(entity) {
                return crate::corpse_peeling::is_peelable_corpse(entity)
                    .then(|| xlqy_core::tr!(fmt "{name_ref}[可剥取]"));
            }
            Some(match WU_XING.get(usize::from(entity.wu_xing)) {
                Some(element) if entity.wu_xing != 0 => {
                    format!("{name_ref}[{}]", xlqy_core::i18n::tr_ui(element))
                }
                _ => name_ref.to_owned(),
            })
        }
        "pet" | "summon" => Some(owned_label(name, &entity.owner_name)),
        "player" => Some(player_label(name, entity.pk)),
        _ => Some(name.to_owned()),
    }
}

fn owned_label(name: &str, owner: &str) -> String {
    if owner.is_empty() {
        name.to_owned()
    } else {
        format!("{name}[{owner}]")
    }
}

/// `TYPE_SPC` / `TYPE_MPC`: `[切磋]` for `m_Pk == 1` and `[仇杀]` for `m_Pk == 2`.
pub fn player_label(name: &str, pk: i64) -> String {
    match pk {
        1 => xlqy_core::tr!(fmt "{name}[切磋]"),
        2 => xlqy_core::tr!(fmt "{name}[仇杀]"),
        _ => name.to_owned(),
    }
}

/// `KmMpc::DrawMenpai` (`KmMpc.cpp:140`): `帮派名[称号]` when `guild_name` is non-empty.
pub fn guild_label(guild_name: &str, guild_title: &str) -> Option<String> {
    (!guild_name.is_empty()).then(|| format!("{guild_name}[{guild_title}]"))
}

/// Exact `KmObj::DrawName` color palette (`KmObj.cpp:232-238`).
pub fn name_color(entity: &ui::Entity) -> Color {
    if entity.kind == "npc" && entity.interaction == EntityInteraction::Talk {
        return rgb8(255, 255, 0);
    }
    match entity.kind.as_str() {
        "enemy" | "corpse" | "npc" | "task" | "pet" | "summon" => {
            class_color(entity.monster_grade)
        }
        "player" => player_color(entity.asc_class, entity.honor),
        _ => Color::from_rgb(0.75, 0.88, 0.72),
    }
}

pub fn class_color(grade: MonsterGrade) -> Color {
    match grade {
        MonsterGrade::Green => rgb8(50, 255, 50),
        MonsterGrade::Blue => rgb8(50, 200, 255),
        MonsterGrade::Purple => rgb8(250, 100, 255),
        MonsterGrade::Gold => rgb8(255, 200, 50),
        MonsterGrade::White | MonsterGrade::Unspecified => Color::WHITE,
    }
}

pub fn player_color(class: AscensionClass, honor: i64) -> Color {
    if honor >= 3 {
        return if honor < 10 {
            rgb8(255, 128, 128)
        } else if honor < 20 {
            rgb8(255, 64, 64)
        } else {
            rgb8(255, 0, 0)
        };
    }
    match class.source_level() {
        0 => Color::WHITE,
        1 => rgb8(50, 255, 50),
        2 => rgb8(50, 200, 255),
        3 => rgb8(250, 100, 255),
        _ => rgb8(255, 200, 50),
    }
}

pub fn source_life_color(current: i64, maximum: i64) -> Color {
    if current > maximum * 2 / 3 {
        rgb8(0, 255, 0)
    } else if current < maximum / 3 {
        rgb8(255, 0, 0)
    } else {
        rgb8(255, 255, 0)
    }
}

pub fn actor_name_visible(
    kind: &str,
    show_character_name: bool,
    show_item_name: bool,
    selected: bool,
) -> bool {
    match kind {
        "player" => show_character_name,
        "item" => show_item_name || selected,
        _ => true,
    }
}

pub fn actor_overlay_visibility(
    dead: bool,
    kind: &str,
    show_character_life: bool,
    show_guild_title: bool,
) -> (bool, bool) {
    if dead {
        return (false, false);
    }
    let show_life = matches!(kind, "enemy" | "player" | "pet" | "summon")
        && (kind != "player" || show_character_life);
    (show_life, show_guild_title)
}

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
    entered: HashMap<String, (String, u64)>,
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
    states: HashMap<String, (i64, u64)>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OneShotClip {
    action: &'static str,
    started_ms: u64,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CorpsePresentation {
    Opaque,
    Fading(f32),
    Removed,
}

#[derive(Default)]
pub struct CorpseFadeTracker {
    actors: HashMap<String, (i64, Option<u64>)>,
}

impl CorpseFadeTracker {
    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.actors.retain(|id, _| keep(id));
    }

    pub fn observe(
        &mut self,
        id: &str,
        state: i64,
        corpse_fades: bool,
        now_ms: u64,
    ) -> CorpsePresentation {
        let entry = self.actors.entry(id.to_owned()).or_insert((state, None));
        if entry.0 != state {
            entry.1 = (state == 8).then_some(now_ms);
            entry.0 = state;
        }
        match entry.1 {
            Some(started) if corpse_fades && state == 8 => {
                let ticks = now_ms.saturating_sub(started) / 40;
                if ticks >= 30 {
                    CorpsePresentation::Removed
                } else {
                    CorpsePresentation::Fading((31 - ticks) as f32 / 32.0)
                }
            }
            _ => CorpsePresentation::Opaque,
        }
    }
}

// ── 4. Exact `KmMapDraw::InsertObj` (`KmQuad::Compare`) Painter Order ────────

pub type SourceQuad = [[i32; 2]; 4];

pub fn source_quad_at(x: i32, y: i32) -> SourceQuad {
    [[x, y - 5], [x - 10, y], [x, y + 5], [x + 10, y]]
}

pub fn scene_object_quad(object: &MapSceneObject) -> Option<SourceQuad> {
    object
        .quad
        .iter()
        .any(|point| point.x != 0 || point.y != 0)
        .then(|| object.quad.map(|point| [point.x, point.y]))
}

pub fn source_quad_compare(existing: &SourceQuad, incoming: &SourceQuad) -> u8 {
    let x01 = incoming[0][1] + (incoming[0][0] >> 1);
    let x02 = existing[0][1] + (existing[0][0] >> 1);
    let y11 = incoming[1][1] - (incoming[1][0] >> 1);
    let x22 = existing[2][1] + (existing[2][0] >> 1);
    let y31 = incoming[3][1] - (incoming[3][0] >> 1);
    let y32 = existing[3][1] - (existing[3][0] >> 1);

    if y11 < y32 && x01 < x22 {
        return 2;
    }
    if y31 > y32 && x01 > x02 {
        return 0;
    }

    let y12 = existing[1][1] - (existing[1][0] >> 1);
    let x21 = incoming[2][1] + (incoming[2][0] >> 1);
    if x21 < x02 && y31 < y12 {
        return 2;
    }
    if x01 > x02 && y31 > y32 {
        return 0;
    }
    1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrawableKind {
    SceneObj(usize),
    RemoteActor(usize),
    Portal(usize),
    LocalPlayer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldDrawable {
    pub quad: SourceQuad,
    pub kind: DrawableKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectOwnerLayer {
    pub owner: DrawableKind,
    pub behind: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderedItem {
    World(DrawableKind),
    Vfx(usize),
}

pub fn source_painter_order(
    drawables: impl IntoIterator<Item = WorldDrawable>,
) -> Vec<WorldDrawable> {
    let mut ordered: Vec<WorldDrawable> = Vec::new();
    for incoming in drawables {
        let position = ordered
            .iter()
            .position(|existing| source_quad_compare(&existing.quad, &incoming.quad) == 2)
            .unwrap_or(ordered.len());
        ordered.insert(position, incoming);
    }
    ordered
}

pub fn layer_effects_into_order(
    ordered: Vec<WorldDrawable>,
    effects: impl IntoIterator<Item = (SourceQuad, Option<EffectOwnerLayer>)>,
) -> Vec<OrderedItem> {
    let mut painted: Vec<(
        SourceQuad,
        Option<DrawableKind>,
        Option<EffectOwnerLayer>,
        usize,
    )> = ordered
        .into_iter()
        .map(|d| (d.quad, Some(d.kind), None, 0))
        .collect();
    for (index, (quad, owner_layer)) in effects.into_iter().enumerate() {
        let position = owner_layer
            .and_then(|layer| {
                let owner_pos = painted
                    .iter()
                    .position(|(_, kind, _, _)| *kind == Some(layer.owner))?;
                if layer.behind {
                    Some(owner_pos)
                } else {
                    let mut after = owner_pos + 1;
                    while after < painted.len()
                        && painted[after]
                            .2
                            .is_some_and(|existing| existing.owner == layer.owner && !existing.behind)
                    {
                        after += 1;
                    }
                    Some(after)
                }
            })
            .unwrap_or_else(|| {
                painted
                    .iter()
                    .position(|(existing, _, _, _)| source_quad_compare(existing, &quad) == 2)
                    .unwrap_or(painted.len())
            });
        painted.insert(position, (quad, None, owner_layer, index));
    }
    painted
        .into_iter()
        .map(|(_, kind, _, vfx_idx)| match kind {
            Some(k) => OrderedItem::World(k),
            None => OrderedItem::Vfx(vfx_idx),
        })
        .collect()
}

// ── 5. `KmHurtEffect` Bitmap Hurt & Experience Digits (`hurt_numbers`) ──────

pub const LOCAL_DAMAGE: u8 = 1;
pub const ONE_POINT: u8 = 2;
pub const EXPERIENCE: u8 = 3;
pub const ACTOR_DAMAGE: u8 = 4;
pub const ABOVE_FRAME_TOP: f32 = 30.0;
pub const DIGIT_SPACING: f32 = 10.0;
/// The source floats gains of 10 and more; the phone shows every kill's.
pub const MIN_EXPERIENCE: i64 = 1;
pub const DIGIT_SIZE: Vec2 = Vec2::new(9.0, 13.0);
pub const EXP_LABEL_SIZE: Vec2 = Vec2::new(36.0, 17.0);
/// The 9x13 source digits come out at 2 mm on a phone: experience and damage
/// are drawn larger, growing from the floater's own point.
pub const EXP_MAGNIFY: f32 = 1.8;
pub const DAMAGE_MAGNIFY: f32 = 1.35;

/// Screen magnification of one floater and the point it grows from.
pub fn magnify(floater: &HurtFloater, rise: f32) -> (f32, Vec2) {
    let (factor, drop) = if floater.label { (EXP_MAGNIFY, 80.0) } else { (DAMAGE_MAGNIFY, 0.0) };
    (factor, Vec2::new(floater.origin.x, floater.origin.y - rise + drop))
}
const HURT_TICK_SECONDS: f32 = 0.04;
const HURT_START_ALPHA: i32 = 32;
pub const HURT_LIFETIME_SECONDS: f32 = 49.0 * HURT_TICK_SECONDS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HurtOwner {
    Local,
    Actor,
    Monster,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HurtFloater {
    pub value: i64,
    pub kind: u8,
    pub label: bool,
    pub origin: Vec2,
    pub age: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HurtGlyph {
    pub kind: u8,
    pub frame: Option<u8>,
    pub top_left: Vec2,
}

pub fn glyph_path(glyph: &HurtGlyph) -> String {
    match glyph.frame {
        Some(digit) => format!("assets/ui/hurt-numbers/digits-{}_f{digit:03}.png", glyph.kind),
        None => "assets/ui/hurt-numbers/exp-label_f000.png".into(),
    }
}

pub fn all_hurt_digit_paths() -> Vec<String> {
    (1..=4u8)
        .flat_map(|kind| {
            (0..10u8).map(move |digit| {
                glyph_path(&HurtGlyph {
                    kind,
                    frame: Some(digit),
                    top_left: Vec2::ZERO,
                })
            })
        })
        .chain(["assets/ui/hurt-numbers/exp-label_f000.png".to_owned()])
        .collect()
}

pub fn damage_kind(owner: HurtOwner, lost: i64, killed: bool) -> u8 {
    match owner {
        HurtOwner::Monster if killed => ACTOR_DAMAGE,
        _ if lost == 1 => ONE_POINT,
        HurtOwner::Local => LOCAL_DAMAGE,
        HurtOwner::Actor | HurtOwner::Monster => ACTOR_DAMAGE,
    }
}

pub fn hurt_motion(age: f32) -> (f32, f32) {
    let ticks = (age.max(0.0) / HURT_TICK_SECONDS) as u32;
    let (mut rise, mut speed, mut alpha) = (0i32, 1i32, HURT_START_ALPHA);
    for _ in 0..ticks {
        rise += speed;
        if alpha < 10 {
            speed += 1;
        }
        if rise > 15 {
            alpha -= 1;
            if alpha < 0 {
                return (rise as f32, 0.0);
            }
        }
    }
    (rise as f32, alpha as f32 / HURT_START_ALPHA as f32)
}

pub fn hurt_layout(floater: &HurtFloater, rise: f32) -> Vec<HurtGlyph> {
    let digits = floater.value.max(0).to_string();
    let width = digits.len() as i64 * DIGIT_SPACING as i64;
    let mut x = floater.origin.x - (width >> 1) as f32 - 7.0;
    let mut y = floater.origin.y - rise;
    if floater.label {
        x -= 10.0;
        y += 80.0;
    }
    let mut glyphs: Vec<HurtGlyph> = digits
        .bytes()
        .enumerate()
        .map(|(index, digit)| HurtGlyph {
            kind: floater.kind,
            frame: Some(digit - b'0'),
            top_left: Vec2::new(x + index as f32 * DIGIT_SPACING, y),
        })
        .collect();
    if floater.label {
        glyphs.push(HurtGlyph {
            kind: floater.kind,
            frame: None,
            top_left: Vec2::new(x + width as f32, y - 2.0),
        });
    }
    glyphs
}

#[derive(Default)]
pub struct HurtState {
    pub floaters: Vec<HurtFloater>,
    last_life: HashMap<String, i64>,
    last_exp: Option<i64>,
    seed: u32,
}

impl HurtState {
    fn jitter(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((self.seed >> 16) % 16) as f32
    }

    fn push(&mut self, value: i64, kind: u8, label: bool, anchor: Vec2) {
        let origin = Vec2::new(anchor.x + self.jitter(), anchor.y);
        self.floaters.push(HurtFloater {
            value,
            kind,
            label,
            origin,
            age: 0.0,
        });
        if self.floaters.len() > 48 {
            let excess = self.floaters.len() - 48;
            self.floaters.drain(0..excess);
        }
    }

    pub fn observe_life(
        &mut self,
        id: &str,
        life: i64,
        owner: HurtOwner,
        anchor: Vec2,
        killing_blow: Option<i64>,
    ) {
        let Some(previous) = self.last_life.insert(id.to_owned(), life) else {
            return;
        };
        if previous <= 0 || life >= previous {
            return;
        }
        let killed = life <= 0;
        let lost = killing_blow
            .filter(|_| killed)
            .unwrap_or(previous - life.max(0));
        self.push(lost, damage_kind(owner, lost, killed), false, anchor);
    }

    pub fn observe_exp(&mut self, exp: i64, anchor: Vec2) {
        let Some(previous) = self.last_exp.replace(exp) else {
            return;
        };
        if exp - previous >= MIN_EXPERIENCE {
            self.push(exp - previous, EXPERIENCE, true, anchor);
        }
    }

    pub fn retain_actors(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.last_life.retain(|id, _| keep(id));
    }

    pub fn advance(&mut self, dt_seconds: f32) {
        for floater in &mut self.floaters {
            floater.age += dt_seconds;
        }
        self.floaters
            .retain(|floater| floater.age < HURT_LIFETIME_SECONDS);
    }
}

// ── 6. Overhead Chat Bubbles (`KmMpc::DrawChat`) ────────────────────────────

pub const BUBBLE_DURATION_SECONDS: f64 = 10.0;

#[derive(Clone, Debug)]
struct ChatBubble {
    text: String,
    started_at: f64,
}

#[derive(Default)]
pub struct OverheadChatState {
    seen_len: usize,
    bubbles: HashMap<String, ChatBubble>,
}

impl OverheadChatState {
    pub fn observe(&mut self, chat_log: &[ui::ChatLine], now_sec: f64) {
        if chat_log.len() < self.seen_len {
            self.seen_len = 0;
            self.bubbles.clear();
        }
        for line in &chat_log[self.seen_len..] {
            if line.channel <= ui::chat_channel::GUILD
                && !line.from.is_empty()
                && !line.text.trim().is_empty()
            {
                self.bubbles.insert(
                    line.from.clone(),
                    ChatBubble {
                        text: line.text.clone(),
                        started_at: now_sec,
                    },
                );
            }
        }
        self.seen_len = chat_log.len();
        self.bubbles.retain(|_, b| {
            now_sec >= b.started_at && now_sec - b.started_at < BUBBLE_DURATION_SECONDS
        });
    }

    pub fn active_text(&self, speaker: &str, now_sec: f64) -> Option<&str> {
        let b = self.bubbles.get(speaker)?;
        (now_sec >= b.started_at && now_sec - b.started_at < BUBBLE_DURATION_SECONDS)
            .then_some(b.text.as_str())
    }
}

pub fn bubble_world_y(overlay_top: f32, has_guild: bool, on_sale: bool) -> f32 {
    let mut y = overlay_top - 32.0;
    if has_guild {
        y -= 12.0;
    }
    if on_sale {
        y -= 20.0;
    }
    y
}

// ── 7. Skill VFX Declarations & Geometry (`ui_skills.json`) ─────────────────

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StageGeometry {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub center_x: Option<f64>,
    pub center_y: Option<f64>,
    pub directions: Option<u64>,
    pub frames_per_direction: Option<u64>,
    pub quad_offsets: Option<[[i64; 2]; 4]>,
}

pub fn skill_stage_name(stage: SkillVisualStage) -> &'static str {
    match stage {
        SkillVisualStage::Cast => "cast",
        SkillVisualStage::Fly => "fly",
        SkillVisualStage::Explode => "explode",
    }
}

fn parse_stage_decl(value: &Value, stage: &str) -> Option<SkillStageDeclaration> {
    let st = &value["stages"][stage];
    let total_frames = st["frames"].as_array()?.len();
    let frame_count = st["frames_per_direction"]
        .as_u64()
        .and_then(|c| usize::try_from(c).ok())
        .filter(|c| *c > 0 && *c <= total_frames)
        .unwrap_or(total_frames);
    (frame_count > 0).then(|| SkillStageDeclaration {
        frame_count,
        frame_ms: st["frame_ms"].as_u64().unwrap_or(120).max(1),
    })
}

pub fn skill_visual_declaration(
    manifest: &Value,
    skill_id: &str,
) -> Option<SkillVisualDeclaration> {
    let value = manifest.get("presentations")?.get(skill_id)?;
    let function = value["func_name"].as_str().unwrap_or("");
    let move_code = value["move_code"].as_i64().unwrap_or(0);
    let explode = &value["stages"]["explode"];
    Some(SkillVisualDeclaration {
        skill_id: skill_id.to_string(),
        offensive: matches!(function, "ATTACK" | "LOWER"),
        projectile: matches!(move_code, 1..=5 | 8 | 10 | 11 | 14 | 15 | 20 | 21),
        owner_attached: value["move_type"].as_str() == Some("OWNER"),
        follow_owner: value["follow"].as_i64().unwrap_or(1) == 1,
        attached_effect_id: value["attached"].as_str().map(str::to_owned),
        status_bound: matches!(
            function,
            "ENHANCE" | "REBOUND" | "IMMUNITY" | "TURN" | "APPEND"
        ),
        duration_seconds: value["duration"]
            .as_u64()
            .and_then(|d| u32::try_from(d).ok())
            .unwrap_or(0),
        projectile_speed: value["projectile_speed"]
            .as_u64()
            .and_then(|s| u16::try_from(s).ok())
            .unwrap_or(0),
        max_distance: value["max_distance"]
            .as_u64()
            .and_then(|d| u32::try_from(d).ok())
            .unwrap_or(0),
        move_code: i32::try_from(move_code).unwrap_or(-1),
        ground_offset: value["position"]
            .as_i64()
            .and_then(|p| i32::try_from(p.saturating_mul(16)).ok())
            .unwrap_or(0),
        source_directions: value["direction"]
            .as_u64()
            .and_then(|d| u8::try_from(d).ok())
            .unwrap_or(1),
        send_frame_ms: value["send_frame_ms"].as_u64().unwrap_or(120),
        cast: parse_stage_decl(value, "cast"),
        fly: parse_stage_decl(value, "fly"),
        explode: parse_stage_decl(value, "explode"),
        explode_all_frames: explode["frames"]
            .as_array()
            .filter(|f| !f.is_empty())
            .map(|frames| SkillStageDeclaration {
                frame_count: frames.len(),
                frame_ms: explode["frame_ms"].as_u64().unwrap_or(120).max(1),
            }),
    })
}

pub fn skill_stage_geometry(stage: &Value) -> StageGeometry {
    let quad_offsets = stage["quad_offsets"]
        .as_array()
        .filter(|offsets| offsets.len() == 4)
        .and_then(|offsets| {
            let mut out = [[0i64; 2]; 4];
            for (slot, offset) in out.iter_mut().zip(offsets) {
                *slot = [offset[0].as_i64()?, offset[1].as_i64()?];
            }
            Some(out)
        });
    StageGeometry {
        width: stage["w"].as_f64(),
        height: stage["h"].as_f64(),
        center_x: stage["cx"].as_f64(),
        center_y: stage["cy"].as_f64(),
        directions: stage["directions"].as_u64(),
        frames_per_direction: stage["frames_per_direction"].as_u64(),
        quad_offsets,
    }
}

pub fn effect_quad(placement: SkillVisualPlacement, stage: &StageGeometry) -> SourceQuad {
    let mut quad = source_quad_at(placement.x, placement.y);
    if let Some(offsets) = stage.quad_offsets {
        for (vertex, [dx, dy]) in quad.iter_mut().zip(offsets) {
            *vertex = [placement.x + dx as i32, placement.y + dy as i32];
        }
    }
    quad
}

pub fn stage_rows_with_direction(
    visual: &SkillVisualInstance,
    stage: &StageGeometry,
    frame_total: usize,
    direction_dx: i32,
    direction_dy: i32,
) -> (usize, usize) {
    if visual.single_direction {
        return (0, frame_total);
    }
    let per_direction = stage
        .frames_per_direction
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0 && *n <= frame_total)
        .unwrap_or(frame_total);
    let directions = stage
        .directions
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(1)
        .max(1);
    let direction = if directions >= 16 {
        xlqy_core::source_magic_direction(direction_dx, direction_dy, directions)
    } else if directions >= 8 {
        usize::from(visual.direction).min(directions - 1)
    } else {
        0
    };
    (direction, per_direction)
}

pub fn cast_gather_effect(event: &SkillPresentation) -> Option<SkillPresentation> {
    if event.kind != SkillPresentationKind::Preparing
        || event.duration_ms == 0
        || !event.actor_id.starts_with("entity/player/")
    {
        return None;
    }
    const VARIANTS: [&str; 3] = ["效果/聚气/001", "效果/聚气/002", "效果/聚气/003"];
    let hash = event
        .cast_id
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(usize::from(b)));
    Some(SkillPresentation {
        kind: SkillPresentationKind::ActorEffect,
        skill_id: VARIANTS[hash % VARIANTS.len()].to_owned(),
        geometry_phase: 0,
        ..event.clone()
    })
}

pub fn attached_effect(
    event: &SkillPresentation,
    declaration: &SkillVisualDeclaration,
) -> Option<SkillPresentation> {
    if event.kind != SkillPresentationKind::ActorEffect {
        return None;
    }
    let skill_id = declaration.attached_effect_id.clone()?;
    Some(SkillPresentation {
        cast_id: format!("{}/附加", event.cast_id),
        geometry_seed: format!("{}/附加", event.geometry_seed),
        skill_id,
        ..event.clone()
    })
}

pub fn source_stage_sound<'a>(
    stage: SkillVisualStage,
    move_code: i32,
    has_fly: bool,
    cast_snd: Option<&'a str>,
    explode_snd: Option<&'a str>,
) -> Option<&'a str> {
    match stage {
        SkillVisualStage::Cast => cast_snd,
        SkillVisualStage::Fly => {
            if move_code == 0 {
                None
            } else {
                cast_snd
            }
        }
        SkillVisualStage::Explode => explode_snd.or(if !has_fly { cast_snd } else { None }),
    }
}

pub enum MapPresentationPlan {
    AttachedEffect(SkillPresentation),
    LevelUpTip(u8),
}

pub fn plan_map_presentation(
    event: MapPresentationEvent,
    local_actor_id: &str,
    local_map: &str,
    local_x: u16,
    local_y: u16,
    local_dir: u8,
) -> Option<MapPresentationPlan> {
    let presentation = match event {
        MapPresentationEvent::LevelUp { level, .. } => {
            return Some(MapPresentationPlan::LevelUpTip(level));
        }
        MapPresentationEvent::Presentation(p) => p,
    };
    if presentation.map_id != local_map {
        return None;
    }
    match presentation.kind {
        MapPresentationKind::SelfAttachedEffect => {
            Some(MapPresentationPlan::AttachedEffect(SkillPresentation {
                kind: SkillPresentationKind::ActorEffect,
                cast_id: presentation.event_id.clone(),
                geometry_seed: presentation.event_id,
                actor_id: local_actor_id.to_owned(),
                target_id: String::new(),
                skill_id: presentation.definition_id,
                level: 1,
                actor_x: local_x,
                actor_y: local_y,
                target_x: local_x,
                target_y: local_y,
                direction: local_dir,
                geometry_phase: 0,
                retire_x: 0,
                retire_y: 0,
                explode: false,
                map_id: presentation.map_id,
                timer_carry: 0,
                duration_ms: 0,
            }))
        }
        MapPresentationKind::WeatherLayer => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monster_label_includes_wuxing_and_grade_colors_match_web() {
        let mut ent = ui::Entity::default();
        ent.id = "npc/1".into();
        ent.name = "赤血蝶".into();
        ent.kind = "enemy".into();
        ent.hp = 100;
        ent.hp_max = 100;
        ent.wu_xing = 4; // 火
        ent.monster_grade = MonsterGrade::White;
        assert_eq!(entity_label(&ent).as_deref(), Some("赤血蝶[火]"));
        assert_eq!(name_color(&ent), Color::WHITE);

        ent.monster_grade = MonsterGrade::Green;
        assert_eq!(name_color(&ent), rgb8(50, 255, 50));
        ent.monster_grade = MonsterGrade::Blue;
        assert_eq!(name_color(&ent), rgb8(50, 200, 255));
        ent.monster_grade = MonsterGrade::Purple;
        assert_eq!(name_color(&ent), rgb8(250, 100, 255));
        ent.monster_grade = MonsterGrade::Gold;
        assert_eq!(name_color(&ent), rgb8(255, 200, 50));
    }

    #[test]
    fn talk_npc_is_yellow_pet_shows_owner_and_player_shows_pk_suffix() {
        let mut npc = ui::Entity::default();
        npc.name = "欧冶子".into();
        npc.kind = "npc".into();
        npc.interaction = EntityInteraction::Talk;
        assert_eq!(entity_label(&npc).as_deref(), Some("欧冶子"));
        assert_eq!(name_color(&npc), rgb8(255, 255, 0));

        let mut pet = ui::Entity::default();
        pet.name = "雪刃虎".into();
        pet.kind = "pet".into();
        pet.owner_name = "少侠".into();
        pet.monster_grade = MonsterGrade::Gold;
        assert_eq!(entity_label(&pet).as_deref(), Some("雪刃虎[少侠]"));
        assert_eq!(name_color(&pet), rgb8(255, 200, 50));

        let mut p = ui::Entity::default();
        p.name = "狂刀客".into();
        p.kind = "player".into();
        p.pk = 2;
        p.honor = 25;
        assert_eq!(entity_label(&p).as_deref(), Some("狂刀客[仇杀]"));
        assert_eq!(name_color(&p), rgb8(255, 0, 0));
    }

    #[test]
    fn remote_state_machine_maps_walk_mount_and_one_shot_attack() {
        let mut m = ui::Entity::default();
        m.id = "npc/wolf".into();
        m.kind = "enemy".into();
        m.hp = 80;
        m.hp_max = 100;
        m.state = 2; // 跑步 (was previously mis-mapped to 攻01!)
        assert_eq!(remote_action_select(&m), Some("跑步"));

        m.state = 7; // 攻击
        assert_eq!(remote_action_select(&m), Some("攻击"));

        let mut rider = ui::Entity::default();
        rider.kind = "player".into();
        rider.state = 4;
        assert_eq!(remote_action_select(&rider), Some("骑站"));
        rider.state = 5;
        assert_eq!(remote_action_select(&rider), Some("骑行"));

        let (loc_act, _) = local_action(LocalPoseInput {
            dead: false,
            on_sale: false,
            mounted: true,
            moving: true,
            preparation_action: None,
            act: "",
        });
        assert_eq!(loc_act, "骑行");
    }

    #[test]
    fn hurt_state_emits_killing_blow_and_exp_bitmap_glyphs() {
        let mut hs = HurtState::default();
        hs.observe_life("npc/1", 100, HurtOwner::Monster, Vec2::new(200.0, 300.0), None);
        hs.observe_life("npc/1", 0, HurtOwner::Monster, Vec2::new(200.0, 300.0), Some(135));
        assert_eq!(hs.floaters.len(), 1);
        assert_eq!(hs.floaters[0].value, 135);
        assert_eq!(hs.floaters[0].kind, ACTOR_DAMAGE);
        let glyphs = hurt_layout(&hs.floaters[0], 0.0);
        assert_eq!(glyphs.len(), 3);
        assert_eq!(glyph_path(&glyphs[0]), "assets/ui/hurt-numbers/digits-4_f001.png");

        hs.observe_exp(1000, Vec2::new(200.0, 300.0));
        hs.observe_exp(1050, Vec2::new(200.0, 300.0));
        assert_eq!(hs.floaters.len(), 2);
        let exp_glyphs = hurt_layout(&hs.floaters[1], 0.0);
        assert_eq!(exp_glyphs.len(), 3); // '5', '0', exp-label
        assert_eq!(
            glyph_path(exp_glyphs.last().unwrap()),
            "assets/ui/hurt-numbers/exp-label_f000.png"
        );
    }

    #[test]
    fn overlay_frame_top_uses_per_direction_first_frame_offset_and_corpse_fade_expires() {
        let mut sp = ui::Sprite::default();
        sp.cy = 72.0;
        sp.dirs = 8;
        sp.first_frame_offset_y_by_direction = vec![14.0, 12.0, 10.0, 8.0, 6.0, 8.0, 10.0, 12.0];
        let top_south = overlay_frame_top(Vec2::new(400.0, 500.0), Some(&sp), 0, Some("站立"));
        let top_north = overlay_frame_top(Vec2::new(400.0, 500.0), Some(&sp), 4, Some("站立"));
        assert_eq!(top_south, 500.0 - 72.0 + 14.0);
        assert_eq!(top_north, 500.0 - 72.0 + 6.0);

        let mut cf = CorpseFadeTracker::default();
        assert_eq!(cf.observe("npc/1", 1, true, 1000), CorpsePresentation::Opaque);
        assert_eq!(
            cf.observe("npc/1", 8, true, 1200),
            CorpsePresentation::Fading(31.0 / 32.0)
        );
        assert_eq!(
            cf.observe("npc/1", 8, true, 1200 + 30 * 40),
            CorpsePresentation::Removed
        );
    }

    #[test]
    fn one_shot_attack_expires_cleanly_back_to_stand_and_painter_order_layers_effects() {
        let mut sp = ui::Sprite::default();
        sp.frames = 6;
        sp.frame_ms = 80;
        sp.actions.push(ui::SpriteAction {
            name: "攻击".into(),
            frames: 6,
            frame_ms: 80,
            ..Default::default()
        });
        sp.actions.push(ui::SpriteAction {
            name: "站立".into(),
            frames: 4,
            frame_ms: 120,
            ..Default::default()
        });
        let mut m = ui::Entity::default();
        m.id = "npc/wolf".into();
        m.kind = "enemy".into();
        m.hp = 80;
        m.hp_max = 100;
        m.state = 7;
        m.sprite = Some(sp);

        let mut clips = OneShotClips::default();
        let (act0, f0) = remote_pose(&m, 0, &mut clips, 1_000);
        assert_eq!((act0, f0), (Some("攻击"), Some(0)));
        // After 6 * 80 = 480ms, the one-shot attack finishes and returns to idle 站立!
        let (act_after, f_after) = remote_pose(&m, 520, &mut clips, 1_520);
        assert_eq!(act_after, None);
        assert!(f_after.is_some());

        let ordered = source_painter_order([
            WorldDrawable {
                quad: source_quad_at(300, 420),
                kind: DrawableKind::LocalPlayer,
            },
            WorldDrawable {
                quad: source_quad_at(300, 380),
                kind: DrawableKind::RemoteActor(0),
            },
        ]);
        assert_eq!(ordered[0].kind, DrawableKind::RemoteActor(0));
        assert_eq!(ordered[1].kind, DrawableKind::LocalPlayer);

        let layered = layer_effects_into_order(
            ordered,
            [
                (
                    source_quad_at(300, 420),
                    Some(EffectOwnerLayer {
                        owner: DrawableKind::LocalPlayer,
                        behind: true,
                    }),
                ),
                (
                    source_quad_at(300, 420),
                    Some(EffectOwnerLayer {
                        owner: DrawableKind::LocalPlayer,
                        behind: false,
                    }),
                ),
            ],
        );
        assert_eq!(
            layered,
            vec![
                OrderedItem::World(DrawableKind::RemoteActor(0)),
                OrderedItem::Vfx(0),
                OrderedItem::World(DrawableKind::LocalPlayer),
                OrderedItem::Vfx(1),
            ]
        );
    }
}
