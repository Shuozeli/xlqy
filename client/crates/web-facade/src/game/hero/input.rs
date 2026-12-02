//! Touch movement: the stick and taps as source `DoRun` / `DoWithObject`.

use xlqy_movement::stick::{
    should_reaim, stick_destination, StickAim, STICK_DEADZONE, STICK_REACH,
};
use xlqy_movement::{Outbox, Vec2};

use super::world::run_context;
use super::NoticeKind;
use crate::WebClient;

/// A held stick repeats the 定身/眩晕 notice at most this often.
const LOCKED_NOTICE_MS: u64 = 2_000;

impl WebClient {
    /// Movement is the player's own only while no 挂机 owns the character.
    fn hero_can_move(&mut self) -> bool {
        let Some(world) = self.world() else {
            return false;
        };
        if world.char.dead {
            return false;
        }
        if self.assistant_running() {
            let text = xlqy_core::tr!("挂机中，请先停止挂机").to_owned();
            self.game
                .hero
                .notice(NoticeKind::State, "assistant-running", text);
            self.revision = self.revision.wrapping_add(1);
            return false;
        }
        true
    }

    /// Source KmNpc::DoRun returns while 定身/眩晕 (or a jump) is active:
    /// a stick or a ground tap says why instead of doing nothing (once per
    /// LOCKED_NOTICE_MS while held). Entity taps keep their own rules
    /// (a rooted hero may still attack in reach).
    fn run_refused(&mut self) -> bool {
        if !xlqy_movement::refuses_run(&self.game.hero.walker) {
            return false;
        }
        let now_ms = self.now_ms;
        let hero = &mut self.game.hero;
        let due = hero
            .locked_notice_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= LOCKED_NOTICE_MS);
        if hero.walker.control.movement_locked() && due {
            hero.locked_notice_ms = Some(now_ms);
            let text = xlqy_core::tr!("定身或眩晕中，无法移动").to_owned();
            hero.notice(NoticeKind::State, "movement-locked", text);
            self.revision = self.revision.wrapping_add(1);
        }
        true
    }

    /// Source `DoRun` to `destination`: a live Run is retargeted (a new Run
    /// packet, the path kept to its next point), never stood.
    fn hero_run_to(&mut self, destination: Vec2) {
        let context = run_context(self.store.world());
        let walker = &mut self.game.hero.walker;
        // A new destination supersedes a pending approach without a Stand.
        walker.pending = None;
        walker.pending_target = None;
        walker.pending_unrouted = false;
        let mut out = Outbox::new();
        xlqy_movement::request_walk_path(walker, destination, context, &mut out);
        self.send_motion(out);
    }

    /// A held stick (`dx`, `dy` in -1..1, screen axes = world axes): aim at
    /// the farthest walkable point along it and keep the Run going.
    pub fn stick(&mut self, dx: f32, dy: f32, now_ms: u64) {
        let direction = Vec2::new(dx, dy);
        if direction.length() < STICK_DEADZONE {
            self.stick_release();
            return;
        }
        // Walking away ends the auto attack (攻击 starts it again).
        self.game.hero.auto_attack = None;
        if !self.hero_can_move() || self.run_refused() {
            return;
        }
        // A queued cast (one press: stop, then cast) or the last cast's
        // swing: the held stick runs once both are over (the page keeps
        // calling `stick` while it is held). A re-aim here would drop the
        // queued cast or send a Run the server rejects.
        if self.game.hero.intent.is_some() || now_ms < self.game.hero.swing_until_ms {
            return;
        }
        self.claim_hero();
        let direction = direction.normalize();
        let hero = &self.game.hero;
        if !should_reaim(hero.stick.as_ref(), direction, hero.walker.pos, now_ms) {
            return;
        }
        let from = hero.walker.pos;
        let mounted = self.store.world().is_some_and(|world| world.char.mount);
        let obstacles = self
            .game
            .map
            .as_ref()
            .and_then(|map| map.obstacles.as_ref());
        let destination = match obstacles {
            Some(grid) => stick_destination(grid, from, direction, STICK_REACH, mounted),
            // No grid: the server's FindPath clamps the aim.
            None => Some(from + direction * STICK_REACH),
        };
        self.game.hero.stick = Some(StickAim {
            direction,
            destination: destination.unwrap_or(from),
            aimed_ms: now_ms,
        });
        self.game.hero.intent = None;
        // Nothing walkable along the push (a wall right ahead): the hero is
        // already at the wall; that is an answer, not a refused route.
        if let Some(destination) = destination {
            self.hero_run_to(destination);
        }
    }

    /// Where a stick pushed along (`dx`, `dy`) would aim from the hero now
    /// (the HUD's ground marker): the farthest walkable point of the ray.
    pub fn stick_aim_point(&self, dx: f32, dy: f32) -> Option<Vec2> {
        let direction = Vec2::new(dx, dy).try_normalize()?;
        let from = self.game.hero.walker.pos;
        let mounted = self.store.world().is_some_and(|world| world.char.mount);
        match self
            .game
            .map
            .as_ref()
            .and_then(|map| map.obstacles.as_ref())
        {
            Some(grid) => stick_destination(grid, from, direction, STICK_REACH, mounted),
            None => Some(from + direction * STICK_REACH),
        }
    }

    /// The stick was let go: the Run ends at its next path point.
    pub fn stick_release(&mut self) {
        if self.game.hero.stick.take().is_none() {
            return;
        }
        xlqy_movement::cast::stop_at_next_point(&mut self.game.hero.walker);
    }

    /// A tap on the ground walks there and clears the locked target.
    pub fn tap_world(&mut self, x: f32, y: f32) {
        if !self.hero_can_move() || self.run_refused() {
            return;
        }
        self.claim_hero();
        self.game.hero.locked_target = None;
        self.game.hero.auto_attack = None;
        self.game.hero.stick = None;
        self.game.hero.intent = None;
        let destination = Vec2::new(x.max(0.0), y.max(0.0));
        if self.now_ms < self.game.hero.swing_until_ms {
            // Walked when the cast's swing ends (`tick_hero`).
            self.game.hero.deferred_tap = Some(destination);
        } else {
            self.game.hero.deferred_tap = None;
            self.hero_run_to(destination);
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// A tap deferred by the cast swing, once the swing is over.
    pub(crate) fn run_deferred_tap(&mut self, now_ms: u64) {
        if now_ms < self.game.hero.swing_until_ms {
            return;
        }
        if let Some(destination) = self.game.hero.deferred_tap.take() {
            self.hero_run_to(destination);
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// A tap on an entity: approach and act per source `DoWithObject`
    /// (attack locks the target, talk opens the NPC, pickup takes the drop).
    pub fn tap_entity(&mut self, id: &str) {
        let Some(entity) = self.world().and_then(|world| {
            world
                .entities
                .iter()
                .find(|entity| entity.id == id)
                .cloned()
        }) else {
            return;
        };
        let Some(action) = super::tap_action(&entity) else {
            return;
        };
        if !self.hero_can_move() {
            return;
        }
        // A tap on anything but the auto attack's target ends it.
        if self
            .game
            .hero
            .auto_attack
            .as_ref()
            .is_some_and(|auto| auto.target != entity.id)
        {
            self.game.hero.auto_attack = None;
        }
        self.claim_hero();
        if action == "attack" {
            self.game.hero.locked_target = Some(entity.id.clone());
        }
        self.game.hero.stick = None;
        self.game.hero.intent = None;
        let context = run_context(self.store.world());
        let target = Vec2::new(entity.x as f32, entity.y as f32);
        let mut out = Outbox::new();
        xlqy_movement::interact_or_request_approach(
            &mut self.game.hero.walker,
            action,
            &entity.id,
            target,
            context,
            &mut out,
        );
        self.send_motion(out);
        self.revision = self.revision.wrapping_add(1);
    }
}
