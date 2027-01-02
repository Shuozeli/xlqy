use super::*;

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillAnimationTiming {
    #[serde(default)]
    pub cast_time: String,
    #[serde(default)]
    pub fly_time: String,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub explode_time: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SkillOutcomeSemantic {
    pub kind: p::SkillOutcomeKindStorage,
    pub channel: p::SkillOutcomeChannelStorage,
    pub operation: p::SkillOutcomeOperationStorage,
    pub lifecycle: p::SkillOutcomeLifecycleStorage,
    pub value_source: p::SkillValueSourceStorage,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillSemantic {
    pub activation: p::SkillActivationStorage,
    pub function: p::SkillFunctionStorage,
    pub target: p::SkillTargetStorage,
    pub delivery: p::SkillDeliveryStorage,
    pub outcomes: Vec<SkillOutcomeSemantic>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct SkillTemplate {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub profession: String,
    #[serde(default)]
    pub school: String,
    #[serde(default)]
    pub func: String, // exact source function id; 1=enhance, 2=recover, 3=attack
    #[serde(default)]
    pub func_name: String, // "ATTACK", "HEAL", "DEBUFF", "PASSIVE_BUFF", etc.
    #[serde(default)]
    pub kind: i32, // exact source `m_Kind` from Init/法术系别
    #[serde(default)]
    pub target: String, // source semantic label derived from `m_ObjKind`
    #[serde(default)]
    pub target_code: String, // exact source `m_ObjKind`; blank and 0 differ
    #[serde(default)]
    pub wu_xing: String, // "NONE","METAL","WOOD","WATER","FIRE","EARTH"
    #[serde(default)]
    pub req_profession: String,
    #[serde(default)]
    pub max_level: u8,
    #[serde(default)]
    pub damage_cap: i32,
    #[serde(default)]
    pub damage_hits: i32,
    #[serde(default)]
    pub attack_range: i32,
    #[serde(default)]
    pub move_code: i32,
    #[serde(default)]
    pub move_type: String,
    #[serde(default)]
    pub direction: i32,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub follow: i32,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub cast_action: i32,
    #[serde(default)]
    pub appendable: i32, // exact source `m_CanAppend`
    #[serde(default)]
    pub unlock: SkillUnlock,
    /// Exact `[Init]` runtime row. Life and catch skills deliberately keep
    /// loading this row at every level in the selected client/server.
    #[serde(default)]
    pub runtime_base: SkillLevel,
    #[serde(default)]
    pub levels: Vec<SkillLevel>,
    #[serde(default)]
    pub anim_timing: SkillAnimationTiming,
    /// Offline-compiled typed plan. Legacy strings stay temporarily for
    /// parity diagnostics, but new execution layers must consume this plan.
    #[serde(skip)]
    pub semantic: SkillSemantic,
}

/// Authoritative runtime route for the selected client's `m_Function` value.
///
/// Keep this mapping centralized: catalogue rows that do not classify here
/// must never fall through the cast path and consume resources as a no-op.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SourceSkillFunction {
    Passive,
    Enhance,
    Recover,
    Attack,
    Rebound,
    Immunity,
    Lower,
    Relive,
    Turn,
    Append,
    Summon,
    Catch,
    Life,
}

impl SourceSkillFunction {
    pub(crate) fn is_offensive(self) -> bool {
        matches!(self, Self::Attack | Self::Lower | Self::Catch)
    }

    pub(crate) fn active_cast_rejection(self) -> Option<&'static str> {
        match self {
            Self::Passive => Some("passive-skill-not-castable"),
            Self::Life => Some("life-skill-requires-operation"),
            _ => None,
        }
    }
}

pub(crate) fn source_skill_function(template: &SkillTemplate) -> Option<SourceSkillFunction> {
    Some(match template.func.as_str() {
        "0" => SourceSkillFunction::Passive,
        "1" => SourceSkillFunction::Enhance,
        "2" => SourceSkillFunction::Recover,
        "3" => SourceSkillFunction::Attack,
        "4" => SourceSkillFunction::Rebound,
        "5" => SourceSkillFunction::Immunity,
        "6" => SourceSkillFunction::Lower,
        "7" => SourceSkillFunction::Relive,
        "8" => SourceSkillFunction::Turn,
        "9" => SourceSkillFunction::Append,
        "18" => SourceSkillFunction::Summon,
        "19" => SourceSkillFunction::Catch,
        "20" => SourceSkillFunction::Life,
        _ => return None,
    })
}

pub(super) fn semantic_function(function: SourceSkillFunction) -> p::SkillFunctionStorage {
    match function {
        SourceSkillFunction::Passive => p::SkillFunctionStorage::Basic,
        SourceSkillFunction::Enhance => p::SkillFunctionStorage::Enhance,
        SourceSkillFunction::Recover => p::SkillFunctionStorage::Recover,
        SourceSkillFunction::Attack => p::SkillFunctionStorage::Attack,
        SourceSkillFunction::Rebound => p::SkillFunctionStorage::Rebound,
        SourceSkillFunction::Immunity => p::SkillFunctionStorage::Immunity,
        SourceSkillFunction::Lower => p::SkillFunctionStorage::Lower,
        SourceSkillFunction::Relive => p::SkillFunctionStorage::Relive,
        SourceSkillFunction::Turn => p::SkillFunctionStorage::Turn,
        SourceSkillFunction::Append => p::SkillFunctionStorage::Append,
        SourceSkillFunction::Summon => p::SkillFunctionStorage::Summon,
        SourceSkillFunction::Catch => p::SkillFunctionStorage::Catch,
        SourceSkillFunction::Life => p::SkillFunctionStorage::Live,
    }
}

pub(super) fn validate_player_semantic(template: &SkillTemplate) -> anyhow::Result<()> {
    let function = source_skill_function(template)
        .with_context(|| format!("player skill {} has no source function", template.id))?;
    let expected_activation = match function {
        SourceSkillFunction::Passive => p::SkillActivationStorage::Passive,
        SourceSkillFunction::Life => p::SkillActivationStorage::LifeOperation,
        _ => p::SkillActivationStorage::Active,
    };
    let expected_target = match template.target.as_str() {
        "SELF_OR_CASTER_AREA" => p::SkillTargetStorage::SelfOrCasterArea,
        "ENTITY" => p::SkillTargetStorage::Entity,
        "POINT_OR_AREA" => p::SkillTargetStorage::PointOrArea,
        value => bail!("player skill {} has unknown target {value}", template.id),
    };
    let expected_delivery = match template.move_type.as_str() {
        "OWNER" => p::SkillDeliveryStorage::Owner,
        "SINGLE_TRACE" => p::SkillDeliveryStorage::SingleTrace,
        "MULTI_TRACE" => p::SkillDeliveryStorage::MultiTrace,
        "SINGLE_LOCK" => p::SkillDeliveryStorage::SingleLock,
        "MELEE_LOCK_REGION" => p::SkillDeliveryStorage::MeleeLockRegion,
        "FIXED_REGION" => p::SkillDeliveryStorage::FixedRegion,
        "OWNER_REGION_EIGHT_DIRECTION" => p::SkillDeliveryStorage::OwnerRegionEightDirection,
        "SINGLE_SECTOR_REGION_EIGHT_DIRECTION" => {
            p::SkillDeliveryStorage::SingleSectorRegionEightDirection
        }
        "RANDOM_MULTI_VERTICAL_FALL_REGION" => {
            p::SkillDeliveryStorage::RandomMultiVerticalFallRegion
        }
        "RANDOM_MULTI_SLOPE_FALL_REGION" => p::SkillDeliveryStorage::RandomMultiSlopeFallRegion,
        "DELAYED_RANDOM_MULTI_REGION" => p::SkillDeliveryStorage::DelayedRandomMultiRegion,
        "DELAYED_MULTI_LINE_REGION" => p::SkillDeliveryStorage::DelayedMultiLineRegion,
        "DELAYED_MULTI_SECTOR_REGION" => p::SkillDeliveryStorage::DelayedMultiSectorRegion,
        "DELAYED_PERSISTENT_WALL_REGION" => p::SkillDeliveryStorage::DelayedPersistentWallRegion,
        "LOCK_VERTICAL_FALL" => p::SkillDeliveryStorage::LockVerticalFall,
        "CIRCLE_FLY" => p::SkillDeliveryStorage::CircleFly,
        value => bail!("player skill {} has unknown delivery {value}", template.id),
    };
    if template.semantic.activation != expected_activation
        || template.semantic.function != semantic_function(function)
        || template.semantic.target != expected_target
        || template.semantic.delivery != expected_delivery
    {
        bail!(
            "player skill {} typed semantic header disagrees with its source declaration",
            template.id
        );
    }
    if template.semantic.outcomes.is_empty() {
        bail!("player skill {} has no typed outcomes", template.id);
    }
    if template
        .semantic
        .outcomes
        .iter()
        .any(|outcome| outcome.kind == p::SkillOutcomeKindStorage::Unspecified)
    {
        bail!(
            "player skill {} has an unspecified typed outcome",
            template.id
        );
    }
    Ok(())
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillUnlock {
    #[serde(default)]
    pub req_level: u8,
    /// Source `需要点数`: minimum points already invested in this school.
    /// The selected game spends exactly one point per successful upgrade.
    #[serde(default)]
    pub fight_point_cost: i32,
    #[serde(default)]
    pub req_numen: i32,
    #[serde(default)]
    pub req_skill: String,
    #[serde(default)]
    pub req_skill_level: u8,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub req_item: String,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillLevel {
    #[serde(default)]
    pub req_level: u8,
    /// Source `需要点数`: a school-total prerequisite, not an upgrade cost.
    #[serde(default)]
    pub fight_point_cost: i32,
    #[serde(default)]
    pub req_numen: i32,
    #[serde(default)]
    pub req_skill: String,
    #[serde(default)]
    pub req_skill_level: u8,
    /// Source cast-item prerequisite. It is retained here but the Windows
    /// AddPoint/AddLivePoint path does not consume or require it.
    #[serde(default)]
    pub req_item: String,
    /// Exact per-level `KsSkill::m_Percent` mode switch.
    #[serde(default)]
    pub percent: i32,
    /// Exact per-level `KsSkill::m_WuXing` value. A zero value is retained;
    /// unlike map NPC templates, player summons do not randomize it.
    #[serde(default)]
    pub wu_xing_code: i32,
    /// Exact per-level `KsSkill::m_Summon` character-table index.
    #[serde(default)]
    pub summon: u16,
    /// Exact per-level `KsSkill::m_CanAppend` value. The template field is
    /// retained for catalogue diagnostics; runtime combat uses this row.
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub appendable: i32,
    #[serde(default)]
    pub costs: SkillCosts,
    #[serde(default)]
    pub attack: Option<SkillAttack>,
    #[serde(default)]
    pub defend: Option<SkillAttack>,
    #[serde(default)]
    pub stat_bonus: SkillStatBonus,
    #[serde(default)]
    pub timing: SkillTiming,
    #[serde(default)]
    pub effects: HashMap<String, i32>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillCosts {
    #[serde(default)]
    pub mana: i32,
    #[serde(default)]
    pub thew: i32,
    #[serde(default)]
    pub life: i32,
    #[serde(default)]
    pub dander: i32,
    #[serde(default)]
    pub numen: i32,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillAttack {
    #[serde(default)]
    pub phys: i32,
    #[serde(default)]
    pub magic: i32,
    #[serde(default)]
    pub fire: i32,
    #[serde(default)]
    pub lightning: i32,
    #[serde(default)]
    pub ice: i32,
    #[serde(default)]
    pub poison: i32,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillStatBonus {
    #[serde(default)]
    pub bonus_life: i32,
    #[serde(default)]
    pub bonus_thew: i32,
    #[serde(default)]
    pub bonus_mana: i32,
    #[serde(default)]
    pub bonus_accuracy: i32,
    #[serde(default)]
    pub bonus_dodge: i32,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillTiming {
    #[serde(default)]
    pub cooldown: u16,
    #[serde(default)]
    pub duration: u16,
    #[serde(default)]
    pub cast_delay: u16,
    #[serde(default)]
    pub aoe_range: i32,
    #[serde(default)]
    pub max_distance: i32,
    #[serde(default)]
    pub projectile_speed: i32,
    #[serde(default)]
    pub is_ultimate: i32,
}

pub(crate) fn runtime_level_for_entry(
    template: &SkillTemplate,
    entry: &SkillEntry,
) -> Option<SkillLevel> {
    if matches!(template.func.as_str(), "19" | "20") {
        // `KmSkill::LoadFile` deliberately keeps the section name at Init
        // for catch and life skills, regardless of their learned level.
        Some(template.runtime_base.clone())
    } else if entry.level == 0 {
        None
    } else {
        template.levels.get(usize::from(entry.level - 1)).cloned()
    }
}

/// `KsSkill::LoadFile` as used by `DelSpcHurt` for monster magic
/// (GameMain.cpp:19231-19232, KsSkill.cpp:64-68): `m_Level` is the NPC's
/// 法术等级; section `[m_Level]` is read only when `0 <= m_Level <= 等级上限`,
/// otherwise every level field comes from `[Init]`. Level 0 is the `[0]`
/// section (no attack values), not `[1]`.
pub(crate) fn npc_magic_runtime_level(template: &SkillTemplate, magic_level: u8) -> SkillLevel {
    if matches!(template.func.as_str(), "19" | "20") || magic_level > template.max_level {
        template.runtime_base.clone()
    } else if magic_level == 0 {
        SkillLevel::default()
    } else {
        template
            .levels
            .get(usize::from(magic_level - 1))
            .cloned()
            .unwrap_or_default()
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CastShortage {
    Mana,
    Thew,
    Life,
    Dander,
    Item,
}

/// Preserve the selected server's pre-cast resource gate.
///
/// `RecvSpcMagic` checks all four pools before target dispatch even while
/// `EFFECT_NO_EXPEND` is active. Numen is a learning/progression field in the
/// selected skill rows and is not part of this cast gate.
pub(crate) fn source_cast_resources_available(player: &PlayerState, level: &SkillLevel) -> bool {
    source_cast_shortage(player, level).is_none()
}

pub(crate) fn source_cast_shortage(player: &PlayerState, level: &SkillLevel) -> Option<CastShortage> {
    if player.mana < level.costs.mana {
        Some(CastShortage::Mana)
    } else if player.thew < level.costs.thew {
        Some(CastShortage::Thew)
    } else if player.life < level.costs.life {
        Some(CastShortage::Life)
    } else if player.dander < level.costs.dander {
        Some(CastShortage::Dander)
    } else {
        None
    }
}

/// Apply the immediate no-ready-time cost branch after a cast is accepted.
///
/// The source still validates the pools when no-expenditure is active, but
/// skips every subtraction. Resource helpers retain the original clamp rules;
/// an exact life-cost match may leave zero life without inventing a death
/// transition.
pub(crate) fn consume_source_cast_resources_with_maxima(
    player: &mut PlayerState,
    level: &SkillLevel,
    maxima: [i32; 4],
) {
    if player.effects.timers[crate::effects::TIMER_NO_EXPEND] > 0 {
        return;
    }
    player.thew = crate::effects::source_add_resource(player.thew, -level.costs.thew, maxima[1]);
    player.mana = crate::effects::source_add_resource(player.mana, -level.costs.mana, maxima[2]);
    player.life = crate::effects::source_add_resource(player.life, -level.costs.life, maxima[0]);
    player.dander =
        crate::effects::source_add_resource(player.dander, -level.costs.dander, maxima[3]);
}

#[cfg(test)]
pub(crate) fn consume_source_cast_resources(player: &mut PlayerState, level: &SkillLevel) {
    consume_source_cast_resources_with_maxima(
        player,
        level,
        [
            player.life_max,
            player.thew_max,
            player.mana_max,
            player.dander_max,
        ],
    );
}

// ── Tests ────────────────────────────────────────────────────────────────────

