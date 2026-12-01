//! The touch HUD's single 攻击 button: an auto attack that fights the target
//! to the end, casting the 挂机助手 attack-skill order (else F1..F4) in turn
//! as each skill is ready and swinging while none is.

use xlqy_core::WorldSnapshot;
use xlqy_movement::cast::quick_slot_skill;
use xlqy_movement::{auto_target, is_hostile};

use super::model::AutoAttack;
use super::{NoticeKind, PressResult, QUICK_SLOTS};
use crate::WebClient;

/// Quick-bar slots the 攻击 button cycles when the 挂机助手 has no attack
/// order: F1..F4, the four the touch HUD shows.
pub const AUTO_ATTACK_SLOTS: usize = 4;
/// Least page time between two auto-attack steps.
const AUTO_ATTACK_STEP_MS: u64 = 200;

/// Whether the catalogue marks `skill_id` as an attack (攻击/降低/捕捉).
fn offensive(world: &WorldSnapshot, skill_id: &str) -> bool {
    world
        .skill_defs
        .iter()
        .find(|definition| definition.skill_id == skill_id)
        .is_some_and(|definition| definition.automation.function.is_offensive())
}

impl WebClient {
    /// Quick-bar slots in 攻击 order: the saved assistant attack slots that
    /// are enabled, else F1..F4.
    fn attack_order(&self) -> Vec<usize> {
        let configured: Vec<usize> = self
            .game
            .assistant_editor
            .saved
            .attack_skills
            .iter()
            .filter(|slot| !slot.disabled)
            .filter_map(|slot| slot.quick_slot.map(usize::from))
            .filter(|slot| *slot < QUICK_SLOTS)
            .collect();
        if configured.is_empty() {
            (0..AUTO_ATTACK_SLOTS).collect()
        } else {
            configured
        }
    }

    /// 攻击: start (or keep) the auto attack on the target (locked, else the
    /// nearest hostile in 400x300) and take its first step.
    pub fn press_attack(&mut self) -> PressResult {
        let Some(world) = self.world() else {
            return PressResult::refused(None);
        };
        let hero = &self.game.hero;
        let target = auto_target(world, hero.locked_target.as_deref(), hero.walker.pos)
            .entity()
            .filter(|entity| is_hostile(entity))
            .map(|entity| entity.id.clone());
        let Some(target) = target else {
            let text = xlqy_core::tr!("附近没有可攻击的目标").to_owned();
            self.game.hero.notice(NoticeKind::Attack, "no-target", text);
            self.game.hero.auto_attack = None;
            self.revision = self.revision.wrapping_add(1);
            return PressResult::refused(None);
        };
        let next = match &self.game.hero.auto_attack {
            Some(auto) if auto.target == target => auto.next,
            _ => 0,
        };
        self.game.hero.locked_target = Some(target.clone());
        self.game.hero.auto_attack = Some(AutoAttack {
            target,
            next,
            last_ms: self.now_ms,
            swinging: false,
        });
        self.revision = self.revision.wrapping_add(1);
        self.auto_attack_step()
    }

    /// One step of the auto attack: the next ready attack skill of the order
    /// (in turn, starting after the last one cast), else a basic attack.
    fn auto_attack_step(&mut self) -> PressResult {
        let Some(auto) = self.game.hero.auto_attack.clone() else {
            return PressResult::ignored();
        };
        let order = self.attack_order();
        let pick = (0..order.len()).find_map(|offset| {
            let index = (auto.next + offset) % order.len();
            let world = self.world()?;
            let skill_id = quick_slot_skill(world, order[index]).ok()?;
            (offensive(world, skill_id) && self.would_cast(skill_id))
                .then(|| (index, skill_id.to_owned()))
        });
        if let Some((index, skill_id)) = pick {
            if let Some(state) = self.game.hero.auto_attack.as_mut() {
                state.next = (index + 1) % order.len();
                state.swinging = false;
            }
            return self.press_skill_at(&skill_id, Some(&auto.target));
        }
        if auto.swinging {
            return PressResult::ignored();
        }
        if let Some(state) = self.game.hero.auto_attack.as_mut() {
            state.swinging = true;
        }
        self.tap_entity(&auto.target);
        PressResult::sent()
    }

    /// Run the auto attack between page ticks: end it with its target or the
    /// hero, else step once no cast is queued, in flight or swinging.
    pub(crate) fn advance_auto_attack(&mut self, now_ms: u64) {
        let Some(auto) = self.game.hero.auto_attack.as_ref() else {
            return;
        };
        let Some(world) = self.world() else {
            self.game.hero.auto_attack = None;
            return;
        };
        let target_alive = world
            .entities
            .iter()
            .any(|entity| entity.id == auto.target && entity.hp > 0 && entity.state != 8);
        if !target_alive || world.char.dead {
            self.game.hero.auto_attack = None;
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        let hero = &self.game.hero;
        let busy = hero.intent.is_some()
            || hero.clock.in_flight(now_ms).is_some()
            || now_ms < hero.swing_until_ms;
        if busy || now_ms.saturating_sub(auto.last_ms) < AUTO_ATTACK_STEP_MS {
            return;
        }
        if let Some(state) = self.game.hero.auto_attack.as_mut() {
            state.last_ms = now_ms;
        }
        self.auto_attack_step();
    }

    /// Whether 攻击 is fighting on its own (the HUD lights the button).
    pub fn auto_attacking(&self) -> bool {
        self.game.hero.auto_attack.is_some()
    }
}
