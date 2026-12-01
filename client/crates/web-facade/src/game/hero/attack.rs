//! The touch HUD's single 攻击 button: the 挂机助手 attack-skill order run
//! against the server's quick bar, else a basic attack on the target.

use xlqy_core::WorldSnapshot;
use xlqy_movement::cast::quick_slot_skill;
use xlqy_movement::{auto_target, is_hostile};

use super::{NoticeKind, PressResult, QUICK_SLOTS};
use crate::WebClient;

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
    /// are enabled, else every slot F1..F10.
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
            (0..QUICK_SLOTS).collect()
        } else {
            configured
        }
    }

    /// 攻击: cast the first ready, affordable attack skill of the order at
    /// the target (locked, else nearest hostile in 400x300); with none, a
    /// basic attack on that target.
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
            self.revision = self.revision.wrapping_add(1);
            return PressResult::refused(None);
        };
        let castable = self.attack_order().into_iter().find_map(|slot| {
            let world = self.world()?;
            let skill_id = quick_slot_skill(world, slot).ok()?;
            (offensive(world, skill_id) && self.would_cast(skill_id)).then(|| skill_id.to_owned())
        });
        self.game.hero.locked_target = Some(target.clone());
        if let Some(skill_id) = castable {
            return self.press_skill_id(&skill_id);
        }
        self.tap_entity(&target);
        PressResult::sent()
    }
}
