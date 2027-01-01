//! Fights that do not get anywhere.
//!
//! [`super::combat_progress`] gives a monster up after 50 attacks without
//! progress. A character whose monster heals while he rests, because his pet
//! is dead or the monster is too strong, never got that far: each round some
//! blow left it with a little less life than ever before, and the count began
//! again. He fought the same monsters for hours (found by the play simulator,
//! 2026-12-30). So the highest life of a monster in a stretch of the fight,
//! rests and all, is compared with the stretch before. If it does not fall,
//! the monster is left alone for a while and the player is told.
//!
//! The player is told as well when his pet is dead: the assistant does not
//! revive it, and many characters kill little without it.
use super::reminder::{Pace, Reminder};
use super::{ActivityKind, PlayerObservation, Runtime, TargetObservation};

const STRETCH_MS: u64 = 80_000;
/// The highest life has to fall by this part of the whole life in a stretch.
/// The longest fight at this pace takes more than four hours.
const PART: i32 = 200;
/// So many times it may fail to. A monster that healed in the middle of a
/// long fight costs one or two: it may be whole at the end of one stretch and
/// at the beginning of the next.
const FAILURES: u8 = 3;
/// A longer break does not count as time in the fight.
const BREAK_MS: u64 = 60_000;
const LEFT_ALONE_MS: u64 = 600_000;
const LINES: Pace = Pace {
    after: 0,
    again: 600_000,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Fight {
    entity_id: String,
    /// Highest life in the stretch before; unknown in the first one.
    before: Option<i32>,
    /// Highest life in this stretch.
    highest: i32,
    fought_ms: u64,
    failures: u8,
    /// The failures are forgiven a tenth of the whole life below this.
    forgiven_at: i32,
    seen_at_ms: u64,
    left_alone_until_ms: u64,
}

impl Fight {
    fn new(target: &TargetObservation, now_ms: u64) -> Self {
        Self {
            entity_id: target.entity_id.clone(),
            before: None,
            highest: target.life,
            fought_ms: 0,
            failures: 0,
            forgiven_at: target.life,
            seen_at_ms: now_ms,
            left_alone_until_ms: 0,
        }
    }

    /// Returns whether it is time to give the monster up.
    fn look(&mut self, target: &TargetObservation, now_ms: u64) -> bool {
        let passed = now_ms.saturating_sub(self.seen_at_ms);
        self.seen_at_ms = now_ms;
        if passed <= BREAK_MS {
            self.fought_ms += passed;
        }
        self.highest = self.highest.max(target.life);
        if self.fought_ms < STRETCH_MS {
            return false;
        }
        let whole = target.life_max;
        if self
            .before
            .is_some_and(|before| self.highest > before - (whole / PART).max(1))
        {
            self.failures += 1;
        } else if self.highest <= self.forgiven_at - whole / 10 {
            self.forgiven_at = self.highest;
            self.failures = 0;
        }
        self.before = Some(self.highest);
        self.highest = target.life;
        self.fought_ms = 0;
        self.failures >= FAILURES
    }
}

/// What the player is told, each at most once in ten minutes.
#[derive(Debug, Clone, Default)]
pub(super) struct Told {
    dead_pet: Reminder,
    fight: Reminder,
}

impl Runtime {
    /// Once per decision that may choose a target.
    pub(super) fn watch_fight(
        &mut self,
        player: &PlayerObservation,
        targets: &[TargetObservation],
        now_ms: u64,
    ) {
        if !player.pet_is_dead {
            // The next death is news.
            self.told.dead_pet = Reminder::default();
        }
        let (run_id, dead) = (self.run_id, player.pet_is_dead);
        self.told.dead_pet.observe(run_id, now_ms, dead, LINES);

        // A monster that comes back to life may have the name it had.
        self.fights.retain(|fight| {
            let remembered =
                now_ms < fight.left_alone_until_ms || now_ms <= fight.seen_at_ms + LEFT_ALONE_MS;
            remembered
                && !targets
                    .iter()
                    .any(|target| target.source_dead && target.entity_id == fight.entity_id)
        });
        let lease = self
            .target
            .as_ref()
            .filter(|lease| lease.activity == ActivityKind::Combat);
        let Some(target) = lease.and_then(|lease| {
            let mut alive = targets.iter().filter(|target| !target.source_dead);
            alive.find(|target| target.entity_id == lease.entity_id)
        }) else {
            return;
        };
        let known = self
            .fights
            .iter()
            .position(|fight| fight.entity_id == target.entity_id);
        let place = known.unwrap_or_else(|| {
            self.fights.push(Fight::new(target, now_ms));
            self.fights.len() - 1
        });
        if self.fights[place].look(target, now_ms) {
            self.fights[place] = Fight {
                left_alone_until_ms: now_ms + LEFT_ALONE_MS,
                ..Fight::new(target, now_ms)
            };
            self.tell_fruitless(now_ms);
        }
    }

    /// A monster was given up.
    pub(super) fn tell_fruitless(&mut self, now_ms: u64) {
        self.told.fight.observe(self.run_id, now_ms, true, LINES);
    }

    pub(super) fn gets_nowhere_with(&self, entity_id: &str) -> bool {
        self.fights.iter().any(|fight| {
            fight.entity_id == entity_id && self.decision_at_ms < fight.left_alone_until_ms
        })
    }

    /// The lines for the player since the last call.
    pub(crate) fn take_notices(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.told.dead_pet.take() {
            lines.push(xlqy3_shared::tr!("仙侣助手：宠物死了，助手不会帮你复活它，没有它打怪会慢很多。请在工坊「宠骑养成」页点「复活宠物」。背包里带着「宠物自动复活卷轴」，宠物死了会马上复活。").to_owned());
        }
        if self.told.fight.take() {
            lines.push(xlqy3_shared::tr!("仙侣助手：这只怪打了很久，生命没有少下去，先去打别的怪。如果总是这样，请换一张怪物等级低一点的地图，或者看看攻击技能和宠物。").to_owned());
        }
        lines.extend(self.combat_notice.take());
        lines
    }
}
