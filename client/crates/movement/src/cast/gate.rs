//! Local `KmSpc::UseSkill` checks for a quick-bar press, with typed reasons.
//!
//! The server refuses the same casts (`skill-not-in-quick-bar`, `cooldown`,
//! `insufficient-resources`, `out-of-range`, …), but a refused cast that
//! left the client already stood the hero and put a line in chat nobody
//! reads on a phone. The source client never sends them (`KmSpc::UseSkill`
//! returns first), so a press is checked here in the server's order and
//! refused with a reason the HUD can show.

use xlqy_core::{SkillActivation, SkillLevel, SkillTarget, WorldSnapshot};

use super::CastClock;

/// A skill resource pool (`KsSkillLevel` 法力/体力/生命/怒气 costs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastResource {
    Mana,
    Thew,
    Life,
    Dander,
}

/// Why a press does not cast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastRefusal {
    /// The quick-bar slot holds no skill.
    EmptySlot,
    /// The skill is not on the quick bar (`skill-not-in-quick-bar`).
    NotOnQuickBar,
    /// The character has not learned it (or it has no level).
    NotLearned,
    /// Passive and life skills are never cast.
    NotCastable,
    Dead,
    /// 眩晕/免疫 (`DoMagic` refuses while fainted or immune).
    Controlled,
    /// The previous cast has no answer yet, or a cast is preparing.
    Casting,
    CoolingDown {
        remaining_ms: u64,
    },
    ShortOf(CastResource),
    /// The target is beyond the source 400x300 magic window.
    OutOfRange,
    /// A skill that needs an aimed actor (`目标 1`) has none in the window.
    NoTarget,
}

impl CastRefusal {
    /// A stable machine-readable kind for the HUD and tests.
    pub fn kind(self) -> &'static str {
        match self {
            Self::EmptySlot => "empty-slot",
            Self::NotOnQuickBar => "not-on-quick-bar",
            Self::NotLearned => "not-learned",
            Self::NotCastable => "not-castable",
            Self::Dead => "dead",
            Self::Controlled => "controlled",
            Self::Casting => "casting",
            Self::CoolingDown { .. } => "cooldown",
            Self::ShortOf(_) => "insufficient-resources",
            Self::OutOfRange => "out-of-range",
            Self::NoTarget => "target-required",
        }
    }

    /// The player-facing line (source system-message wording where one exists).
    pub fn text(self) -> String {
        match self {
            Self::EmptySlot => xlqy_core::tr!("该快捷键没有技能").into(),
            Self::NotOnQuickBar => xlqy_core::tr!("请先把技能放到快捷栏").into(),
            Self::NotLearned => xlqy_core::tr!("还没有学会这个技能").into(),
            Self::NotCastable => xlqy_core::tr!("这个技能不能主动使用").into(),
            Self::Dead => xlqy_core::tr!("死亡状态无法施法").into(),
            Self::Controlled => xlqy_core::tr!("眩晕或免疫中，无法施法").into(),
            Self::Casting => xlqy_core::tr!("正在施法").into(),
            Self::CoolingDown { .. } => xlqy_core::tr!("重复使用该技能需要一定时间间隔").into(),
            Self::ShortOf(CastResource::Mana) => xlqy_core::tr!("法力不足，无法使用该技能").into(),
            Self::ShortOf(CastResource::Thew) => xlqy_core::tr!("体力不足，无法使用该技能").into(),
            Self::ShortOf(CastResource::Life) => xlqy_core::tr!("生命不足，无法使用该技能").into(),
            Self::ShortOf(CastResource::Dander) => {
                xlqy_core::tr!("怒气不足，无法使用该技能").into()
            }
            Self::OutOfRange => xlqy_core::tr!("目标太远").into(),
            Self::NoTarget => xlqy_core::tr!("需要施法目标").into(),
        }
    }
}

/// The learned level of `skill_id` (0 when not learned).
pub fn learned(world: &WorldSnapshot, skill_id: &str) -> i64 {
    world
        .skills
        .iter()
        .find(|entry| entry.skill_id == skill_id)
        .map_or(0, |entry| entry.level)
}

/// The learned level row of `skill_id` (`levels[level - 1]`), when the
/// login catalogue describes it. Without it the costs are unknown here and
/// only the server checks them (`insufficient-resources`).
pub fn learned_level<'a>(world: &'a WorldSnapshot, skill_id: &str) -> Option<&'a SkillLevel> {
    let index = usize::try_from(learned(world, skill_id).checked_sub(1)?).ok()?;
    world
        .skill_defs
        .iter()
        .find(|definition| definition.skill_id == skill_id)?
        .levels
        .get(index)
}

/// The first pool that cannot pay `level`'s cost (source order: 法力, 体力,
/// 生命, 怒气; `source_cast_resources_available`).
pub fn short_resource(world: &WorldSnapshot, level: &SkillLevel) -> Option<CastResource> {
    let char = &world.char;
    [
        (CastResource::Mana, char.mana[0], level.mana),
        (CastResource::Thew, char.thew[0], level.thew),
        (CastResource::Life, char.life[0], level.life),
        (CastResource::Dander, char.dander[0], level.dander),
    ]
    .into_iter()
    .find(|(_, have, cost)| have < cost)
    .map(|(resource, _, _)| resource)
}

/// The skill bound to quick-bar `slot` (0 = F1).
pub fn quick_slot_skill(world: &WorldSnapshot, slot: usize) -> Result<&str, CastRefusal> {
    world
        .quick_skill_ids
        .get(slot)
        .map(String::as_str)
        .filter(|skill_id| !skill_id.is_empty())
        .ok_or(CastRefusal::EmptySlot)
}

/// What the gate needs beyond the world.
#[derive(Clone, Copy, Debug)]
pub struct GateInput<'a> {
    pub skill_id: &'a str,
    pub clock: &'a CastClock,
    pub now_ms: u64,
    /// 眩晕/免疫 lock combat actions now (`ControlClock::combat_actions_locked`).
    pub actions_locked: bool,
    /// The hero's position now (the walker's; the world's placement point
    /// lags behind accepted checkpoints).
    pub hero: (i64, i64),
    /// The aimed entity's position, when the cast names one.
    pub target: Option<(i64, i64)>,
}

/// Source `KmSpc::UseSkill` order. `Ok(())` means the cast may leave.
pub fn check_cast(world: &WorldSnapshot, input: GateInput<'_>) -> Result<(), CastRefusal> {
    let skill_id = input.skill_id;
    if world.char.dead {
        return Err(CastRefusal::Dead);
    }
    if input.actions_locked {
        return Err(CastRefusal::Controlled);
    }
    if !world.quick_skill_ids.iter().any(|id| id == skill_id) {
        return Err(CastRefusal::NotOnQuickBar);
    }
    if learned(world, skill_id) < 1 {
        return Err(CastRefusal::NotLearned);
    }
    let automation = world
        .skill_defs
        .iter()
        .find(|definition| definition.skill_id == skill_id)
        .map(|definition| &definition.automation);
    if automation.is_some_and(|automation| {
        matches!(
            automation.activation,
            SkillActivation::Passive | SkillActivation::LifeOperation
        )
    }) {
        return Err(CastRefusal::NotCastable);
    }
    if input.clock.in_flight(input.now_ms).is_some() {
        return Err(CastRefusal::Casting);
    }
    let remaining_ms = input.clock.remaining_ms(skill_id, input.now_ms);
    if remaining_ms > 0 {
        return Err(CastRefusal::CoolingDown { remaining_ms });
    }
    check_cost_and_target(world, skill_id, input.hero, input.target)
}

/// The end of [`check_cast`]: the pools can pay for the cast, and its target
/// is there and near enough.
pub fn check_cost_and_target(
    world: &WorldSnapshot,
    skill_id: &str,
    hero: (i64, i64),
    target: Option<(i64, i64)>,
) -> Result<(), CastRefusal> {
    let level = learned_level(world, skill_id);
    if let Some(resource) = level.and_then(|level| short_resource(world, level)) {
        return Err(CastRefusal::ShortOf(resource));
    }
    let needs_target = || {
        world.skill_defs.iter().any(|definition| {
            definition.skill_id == skill_id && definition.automation.target == SkillTarget::Entity
        })
    };
    match target {
        Some((x, y)) => {
            let (dx, dy) = ((x - hero.0).abs(), (y - hero.1).abs());
            if dx > i64::from(crate::MAGIC_RANGE_X) || dy > i64::from(crate::MAGIC_RANGE_Y) {
                return Err(CastRefusal::OutOfRange);
            }
        }
        // GameServer `target-required`: 目标 1 needs an aimed actor.
        None if needs_target() => return Err(CastRefusal::NoTarget),
        None => {}
    }
    Ok(())
}
