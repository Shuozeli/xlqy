//! 前往 / 停止: text navigation over the shared navigator.

use xlqy_core::navigation::{NavFailure, NavPhase, PendingAction};
use xlqy_core::world::{Entity, EntityInteraction};
use xlqy_core::clamp_source_speed;

use crate::WebClient;

/// How long a rejected step into a portal waits for the map change before
/// it is reported as 被打断 (the trap answers the reached checkpoint with a
/// rejection just before `S2cEnterMap`).
pub const PORTAL_ENTRY_GRACE_MS: u64 = 3_000;

/// One destination of the navigation lists.
#[derive(Clone, Debug, PartialEq)]
pub struct NavTarget {
    pub name: String,
    pub point: (f32, f32),
    /// The live NPC to talk to, when it is in sight.
    pub entity_id: Option<String>,
}

/// NPCs the text client can talk to (source `DoWithObject` → talk).
pub(crate) fn is_talk_target(entity: &Entity) -> bool {
    match entity.interaction {
        EntityInteraction::Talk => true,
        EntityInteraction::Unspecified => entity.kind == "npc",
        _ => false,
    }
}

impl WebClient {
    /// 地图NPC: the friendly placements of the current map (查找NPC order).
    pub fn map_npc_targets(&self) -> Vec<NavTarget> {
        self.game
            .map
            .as_ref()
            .map_or_else(Vec::new, super::routes::npc_targets)
    }

    /// 附近NPC: talkable NPCs the server shows around the character.
    pub fn nearby_npc_targets(&self) -> Vec<NavTarget> {
        let Some(world) = self.world() else {
            return Vec::new();
        };
        world
            .entities
            .iter()
            .filter(|entity| is_talk_target(entity) && !entity.name.is_empty())
            .map(|entity| NavTarget {
                name: entity.name.clone(),
                point: (entity.x as f32, entity.y as f32),
                entity_id: Some(entity.id.clone()),
            })
            .collect()
    }

    pub(crate) fn travel_to_map_npc(&mut self, index: u32, talk: bool) {
        let Some(target) = self.map_npc_targets().into_iter().nth(index as usize) else {
            return;
        };
        let visible = self
            .nearby_npc_targets()
            .into_iter()
            .find(|nearby| nearby.name == target.name);
        match visible {
            Some(nearby) if talk => self.travel(nearby, true),
            _ => {
                self.game.talk_on_arrival = talk.then(|| target.name.clone());
                self.travel(target, false);
            }
        }
    }

    pub(crate) fn travel_to_nearby(&mut self, index: u32) {
        if let Some(target) = self.nearby_npc_targets().into_iter().nth(index as usize) {
            self.travel(target, true);
        }
    }

    pub(crate) fn travel_to_portal(&mut self, index: u32) {
        if let Some(target) = self.portal_targets().into_iter().nth(index as usize) {
            self.game.route = None;
            self.walk_to(target, false, true);
        }
    }

    /// A new trip: any cross-map route ends.
    pub(crate) fn travel(&mut self, target: NavTarget, talk: bool) {
        self.game.route = None;
        self.walk_to(target, talk, false);
    }

    /// One leg of the active cross-map route (into the next portal).
    pub(crate) fn travel_leg(&mut self, target: NavTarget) {
        self.walk_to(target, false, true);
    }

    fn walk_to(&mut self, target: NavTarget, talk: bool, portal: bool) {
        self.game.held_interruption = None;
        self.game.portal_walk = portal;
        if self.assistant_running() {
            self.game.route = None;
            self.game.notice(xlqy_core::tr!("挂机中，请先停止挂机再前往"));
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        self.claim_navigator();
        let before = self.game.navigator.phase();
        let pending = talk
            .then(|| target.entity_id.clone())
            .flatten()
            .map(|target_id| PendingAction {
                action: "talk".into(),
                target_id,
                target: target.point,
            });
        if !talk {
            self.game.panel = Default::default();
        }
        let commands = self
            .game
            .navigator
            .travel(&target.name, target.point, pending);
        self.send_navigation(commands);
        self.after_navigation(before);
    }

    pub(crate) fn stop_travel(&mut self) {
        // 停止 also stands a touch-input Run.
        self.claim_navigator();
        let before = self.game.navigator.phase();
        self.game.talk_on_arrival = None;
        self.game.route = None;
        self.game.held_interruption = None;
        let commands = self.game.navigator.stop();
        self.send_navigation(commands);
        self.after_navigation(before);
    }

    /// Advance the Run on the page clock.
    pub(crate) fn tick_navigation(&mut self, now_ms: u64) {
        let last = self.game.last_tick_ms.replace(now_ms);
        let Some(world) = self.store.world() else {
            return;
        };
        let speed = clamp_source_speed(world.char.speed);
        let control = world.control;
        let frame_seconds = last.map_or(0.0, |last| now_ms.saturating_sub(last) as f32 / 1_000.0);
        self.game
            .navigator
            .observe_control(control, now_ms as f64 / 1_000.0);
        let before = self.game.navigator.phase();
        let commands = self.game.navigator.tick(frame_seconds, speed);
        self.send_navigation(commands);
        self.after_navigation(before);
        self.release_held_interruption(now_ms);
    }

    /// No map change followed the rejected portal step: it was a real
    /// interruption after all.
    fn release_held_interruption(&mut self, now_ms: u64) {
        if self
            .game
            .held_interruption
            .as_ref()
            .is_some_and(|(_, due)| now_ms >= *due)
        {
            if let Some((text, _)) = self.game.held_interruption.take() {
                self.game.notice(text);
                self.revision = self.revision.wrapping_add(1);
            }
        }
    }

    /// The navigation status line; a portal step awaiting its map change
    /// reads as entering, not as 被打断.
    pub fn navigation_status(&self) -> String {
        let navigator = &self.game.navigator;
        if self.game.held_interruption.is_some() {
            return xlqy_core::tr!("正在进入 {} …", navigator.label());
        }
        let map = self.world().map_or("", |world| world.char.map.as_str());
        navigation_text(navigator.phase(), navigator.label(), map)
    }

    /// Phase transitions become notices; arriving at a placement whose NPC is
    /// now in sight continues with the talk.
    pub(crate) fn after_navigation(&mut self, before: NavPhase) {
        let phase = self.game.navigator.phase();
        if phase == before {
            return;
        }
        self.revision = self.revision.wrapping_add(1);
        let text = navigation_text(
            phase,
            self.game.navigator.label(),
            self.game.navigator.map(),
        );
        if phase == NavPhase::Failed(NavFailure::Rejected) && self.game.portal_walk {
            // Expected: the trap rejects the checkpoint, then the map changes.
            self.game.held_interruption = Some((text, self.now_ms + PORTAL_ENTRY_GRACE_MS));
        } else {
            self.game.notice(text);
        }
        // A trap answers the reached checkpoint with a rejection before the
        // map change, so only a definite failure ends a cross-map route.
        if matches!(
            phase,
            NavPhase::Stopped
                | NavPhase::Failed(
                    NavFailure::NoPath | NavFailure::Controlled | NavFailure::NotPlaced
                )
        ) {
            self.game.route = None;
        }
        if phase == NavPhase::Arrived {
            if let Some(name) = self.game.talk_on_arrival.take() {
                let nearby = self
                    .nearby_npc_targets()
                    .into_iter()
                    .find(|t| t.name == name);
                match nearby {
                    Some(target) => self.travel(target, true),
                    None => self.game.notice(xlqy_core::tr!(fmt "附近没有看到{name}")),
                }
            }
        }
    }
}

/// The status line for a navigation phase.
pub fn navigation_text(phase: NavPhase, label: &str, map: &str) -> String {
    match phase {
        NavPhase::Idle => String::new(),
        NavPhase::Planning => xlqy_core::tr!(fmt "正在前往 {label}（寻路中）…"),
        NavPhase::Walking => xlqy_core::tr!(fmt "正在前往 {label} …"),
        NavPhase::Arrived => xlqy_core::tr!(fmt "已到达 {label}"),
        NavPhase::ChangedMap => xlqy_core::tr!(fmt "已进入 {map}"),
        NavPhase::Stopped => xlqy_core::tr!(fmt "已停止前往 {label}"),
        NavPhase::Failed(NavFailure::NoPath) => xlqy_core::tr!(fmt "无法到达 {label}"),
        NavPhase::Failed(NavFailure::Rejected) => xlqy_core::tr!(fmt "前往 {label} 被打断"),
        NavPhase::Failed(NavFailure::Controlled) => xlqy_core::tr!("定身或眩晕中，无法移动").into(),
        NavPhase::Failed(NavFailure::NotPlaced) => xlqy_core::tr!("尚未进入地图").into(),
    }
}
