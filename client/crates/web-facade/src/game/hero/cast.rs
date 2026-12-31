//! Skill presses (source `KmGame::UseQuickSkill` + `KmSpc::UseSkill`) with
//! the one-press stop/dismount-then-cast rule, and quick-bar binding.

use xlqy_app::ClientCommand;
use xlqy_movement::cast::{
    check_cast, decide, next_step, quick_slot_skill, stop_at_next_point, CastIntent, CastRefusal,
    GateInput, IntentStep, QuickSkillPress, QuickSkillState,
};
use xlqy_movement::{auto_target, source_point, Vec2};

use super::{NoticeKind, PressResult, QUICK_SLOTS};
use crate::WebClient;

/// Where a cast goes: the aimed actor (if any) and the point sent.
struct CastAim {
    target_id: String,
    point: (u16, u16),
    /// The aimed actor's position, for the range check.
    entity: Option<(i64, i64)>,
}

impl WebClient {
    /// The aim of `skill_id` now: `preferred` when still in the window,
    /// else the locked target, else the nearest hostile, else the hero.
    fn cast_aim(&self, skill_id: &str, preferred: Option<&str>) -> Option<CastAim> {
        let world = self.world()?;
        let hero = &self.game.hero;
        let lock = preferred.or(hero.locked_target.as_deref());
        let target = auto_target(world, lock, hero.walker.pos);
        let candidate = target.entity();
        let aim =
            xlqy_core::source_skill_aim(world, skill_id, candidate, source_point(hero.walker.pos));
        let entity = world
            .entities
            .iter()
            .find(|entity| !aim.target_id.is_empty() && entity.id == aim.target_id)
            .map(|entity| (entity.x, entity.y));
        Some(CastAim {
            target_id: aim.target_id,
            point: (aim.x, aim.y),
            entity,
        })
    }

    fn gate(&self, skill_id: &str, aim: &CastAim) -> Result<(), CastRefusal> {
        let Some(world) = self.world() else {
            return Err(CastRefusal::Dead);
        };
        let hero = &self.game.hero;
        check_cast(
            world,
            GateInput {
                skill_id,
                clock: &hero.clock,
                now_ms: self.now_ms,
                actions_locked: hero.walker.control.combat_actions_locked(),
                hero: (
                    hero.walker.pos.x.round() as i64,
                    hero.walker.pos.y.round() as i64,
                ),
                target: aim.entity,
            },
        )
    }

    /// What a press of `skill_id` would meet now (the HUD's verdict).
    pub(crate) fn press_verdict(&self, skill_id: &str) -> Result<(), CastRefusal> {
        let aim = self.cast_aim(skill_id, None).ok_or(CastRefusal::Dead)?;
        self.gate(skill_id, &aim)
    }

    /// Whether a press of `skill_id` would pass the local gate now.
    pub(crate) fn would_cast(&self, skill_id: &str) -> bool {
        self.press_verdict(skill_id).is_ok()
    }

    fn refuse(&mut self, refusal: CastRefusal) -> PressResult {
        self.game.hero.refusal(refusal);
        self.revision = self.revision.wrapping_add(1);
        PressResult::refused(Some(refusal))
    }

    /// F1..F10 (`slot` 0..9): cast the bound skill, stopping first when the
    /// hero runs and dismounting first when it rides (one press).
    pub fn press_skill(&mut self, slot: u8) -> PressResult {
        let Some(world) = self.world() else {
            return PressResult::refused(None);
        };
        let skill_id = match quick_slot_skill(world, usize::from(slot)) {
            Ok(skill_id) => skill_id.to_owned(),
            Err(refusal) => return self.refuse(refusal),
        };
        self.press_skill_id(&skill_id)
    }

    pub(crate) fn press_skill_id(&mut self, skill_id: &str) -> PressResult {
        self.press_skill_at(skill_id, None)
    }

    /// A press of `skill_id` aimed at `preferred` when it is still a valid
    /// target in the window (the v1 `use_skill` shim names its target).
    pub fn press_skill_at(&mut self, skill_id: &str, preferred: Option<&str>) -> PressResult {
        let Some(aim) = self.cast_aim(skill_id, preferred) else {
            return PressResult::refused(None);
        };
        if let Err(refusal) = self.gate(skill_id, &aim) {
            return self.refuse(refusal);
        }
        self.claim_hero();
        let mounted = self.world().is_some_and(|world| world.char.mount);
        let hero = &mut self.game.hero;
        let casting = hero.clock.in_flight(self.now_ms).is_some();
        let state = QuickSkillState::of(&hero.walker, mounted, false, casting);
        let target = (!aim.target_id.is_empty()).then(|| aim.target_id.clone());
        match decide(state) {
            QuickSkillPress::Ignored => PressResult::ignored(),
            QuickSkillPress::StopThenCast => {
                stop_at_next_point(&mut hero.walker);
                hero.stick = None;
                hero.intent = Some(CastIntent::new(skill_id, target, self.now_ms));
                self.revision = self.revision.wrapping_add(1);
                PressResult::queued()
            }
            QuickSkillPress::Cast { .. } if mounted => {
                hero.intent = Some(CastIntent::new(skill_id, target, self.now_ms));
                self.advance_cast_intent(self.now_ms);
                PressResult::queued()
            }
            QuickSkillPress::Cast { .. } => match self.fire(skill_id, target.as_deref()) {
                Ok(()) => PressResult::sent(),
                Err(refusal) => self.refuse(refusal),
            },
        }
    }

    /// Send the cast now (`KmNpc::DoMagic` faces the aim point).
    fn fire(&mut self, skill_id: &str, preferred: Option<&str>) -> Result<(), CastRefusal> {
        let aim = self
            .cast_aim(skill_id, preferred)
            .ok_or(CastRefusal::Dead)?;
        self.gate(skill_id, &aim)?;
        let hero = &mut self.game.hero;
        let delta = Vec2::new(f32::from(aim.point.0), f32::from(aim.point.1)) - hero.walker.pos;
        if delta.length() > 0.5 {
            let direction = xlqy_core::source_direction_from_vector(delta.x, delta.y);
            hero.walker.facing = xlqy_movement::source_direction_vector(direction);
        }
        let client_action_id = hero.next_action_id();
        hero.clock.begin(skill_id, client_action_id, self.now_ms);
        hero.swing_until_ms = self.now_ms + super::CAST_SWING_HOLD_MS;
        self.send_command(&ClientCommand::UseSkill {
            skill_id: skill_id.to_owned(),
            target_id: aim.target_id,
            target_x: aim.point.0,
            target_y: aim.point.1,
            client_action_id,
        });
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    /// Fire a queued cast once the hero stands on foot.
    pub(crate) fn advance_cast_intent(&mut self, now_ms: u64) {
        let mounted = self.world().is_some_and(|world| world.char.mount);
        let hero = &mut self.game.hero;
        let Some(intent) = hero.intent.as_mut() else {
            return;
        };
        match next_step(intent, &hero.walker, mounted, now_ms) {
            IntentStep::Wait => {}
            IntentStep::Dismount => {
                self.send_command(&ClientCommand::SetMount { mounted: false });
            }
            IntentStep::Expired => {
                hero.intent = None;
                self.revision = self.revision.wrapping_add(1);
            }
            IntentStep::Fire => {
                let Some(intent) = hero.intent.take() else {
                    return;
                };
                if let Err(refusal) = self.fire(&intent.skill_id, intent.target_id.as_deref()) {
                    self.refuse(refusal);
                }
            }
        }
    }

    /// A plain in-world command of the touch HUD (skill upgrade, quick-bar
    /// clear, revive): sent only while in the world.
    pub fn send_hero_command(&mut self, command: ClientCommand) {
        if self.world().is_some() && self.socket_open {
            self.send_command(&command);
        }
    }

    /// 上坐骑 / 下坐骑 (`C2sSetMount`); a queued cast dismounts by itself.
    pub fn set_mount(&mut self, mounted: bool) {
        if self.world().is_some() {
            self.send_command(&ClientCommand::SetMount { mounted });
        }
    }

    /// Bind `skill_id` to quick-bar `slot` (0 = F1) on the server. A skill
    /// the source skill window would not let the player pick up
    /// (`quick_bar_refusal`) is refused here with that window's notice; the
    /// server would drop it without an answer.
    pub fn quick_bar_assign(&mut self, skill_id: &str, slot: u8) -> bool {
        let Some(world) = self.world() else {
            return false;
        };
        if let Some(text) = quick_bar_refusal(world, skill_id) {
            self.game
                .hero
                .notice(NoticeKind::Other, QUICK_BAR_PICK_REFUSED, text.to_owned());
            self.revision = self.revision.wrapping_add(1);
            return false;
        }
        let learned = xlqy_movement::cast::learned(world, skill_id) > 0;
        if !learned || usize::from(slot) >= QUICK_SLOTS {
            return false;
        }
        self.send_command(&ClientCommand::AssignQuickSkill {
            skill_id: skill_id.to_owned(),
            slot,
        });
        true
    }

    /// The first unbound quick-bar slot (0 = F1), if any.
    pub fn free_quick_slot(&self) -> Option<u8> {
        let world = self.world()?;
        world
            .quick_skill_ids
            .iter()
            .position(String::is_empty)
            .and_then(|slot| u8::try_from(slot).ok())
    }
}

/// The machine-readable reason of a refused quick-bar pick.
pub(crate) const QUICK_BAR_PICK_REFUSED: &str = "quick-bar-pick-refused";

/// Why `skill_id` cannot go onto the quick bar, in the order the source
/// skill window checks it (`xlqy_core::skill_view::pick_refusal`: unlearned,
/// a life skill, level zero, passive); `None` when it can, or when its
/// definition is unknown (the server decides).
pub(crate) fn quick_bar_refusal(
    world: &xlqy_core::world::WorldSnapshot,
    skill_id: &str,
) -> Option<&'static str> {
    xlqy_core::skill_view::skill_view_for(world, skill_id)
        .and_then(|view| xlqy_core::skill_view::pick_refusal(&view))
}
