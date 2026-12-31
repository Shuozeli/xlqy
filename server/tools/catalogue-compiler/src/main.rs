//! Offline-only JSON -> FlatBuffers compiler for production item/skill data.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

#[derive(Deserialize)]
struct ItemFile {
    schema_version: u8,
    source_contract: ItemContract,
    counts: ItemCounts,
    kind_names: Vec<String>,
    visual_assets: Vec<VisualAsset>,
    items: Vec<Item>,
}
#[derive(Deserialize)]
struct ItemContract {
    server_item_list: String,
    server_item_list_sha256: String,
    client_item_list: String,
    client_item_list_sha256: String,
    duplicate_policy: String,
}
#[derive(Deserialize)]
struct ItemCounts {
    source_sections: u32,
    effective_items: u32,
    duplicate_section_occurrences: u32,
    resolved_sound_files: u32,
}
#[derive(Deserialize)]
struct VisualAsset {
    id: String,
}
#[derive(Deserialize)]
struct Item {
    id: String,
    name: String,
    source_order: u64,
    source: ItemSource,
    kind: ItemKind,
    equip_id: i32,
    requirements: ItemRequirements,
    economy: ItemEconomy,
    stats: ItemStats,
    behavior: ItemBehavior,
    instance_defaults_in_source_file: ItemDefaults,
    visual_asset_id: String,
    image_base: String,
    sound_file: String,
    sound_source: Option<String>,
    sound_source_sha256: Option<String>,
    description: String,
    source_fields: HashMap<String, String>,
}
#[derive(Deserialize)]
struct ItemSource {
    server_line: u64,
    client_line: u64,
    occurrence_lines: Vec<u64>,
}
#[derive(Deserialize)]
struct ItemKind {
    source_id: u8,
    name: String,
    equipment: bool,
    equip_slot: Option<u8>,
}
#[derive(Deserialize)]
struct ItemRequirements {
    gender: i32,
    profession: i32,
    level: i32,
    numen: i32,
    strength: i32,
    celerity: i32,
    body: i32,
    soul: i32,
}
#[derive(Deserialize)]
struct ItemEconomy {
    base_price: i32,
    general_shop_can_sell: bool,
    player_sale_identified_divisor: u8,
    player_sale_unidentified_divisor: u8,
}
#[derive(Deserialize)]
struct ItemStats {
    attack: [i32; 6],
    defend: [i32; 6],
    accuracy: i32,
    dodge: i32,
    life: i32,
    thew: i32,
    mana: i32,
    luck: i32,
    restore: [i32; 4],
    fetch: [i32; 4],
    enhance: [i32; 4],
    durability_max: i32,
    gem_max: i32,
    speed: i32,
    suit: i32,
    hurt_max: i32,
    unit_hurt: i32,
}
#[derive(Deserialize)]
struct ItemStack {
    enabled: bool,
    limit: u16,
    merge_keys: Vec<String>,
}
#[derive(Deserialize)]
struct ItemBehavior {
    #[serde(rename = "use")]
    use_kind: String,
    script_file: Option<String>,
    #[serde(default)]
    client_use_mode: Option<i32>,
    duration_seconds: i32,
    stack: ItemStack,
    source_flags: u8,
    can_drop: bool,
    can_trade: bool,
    can_player_sell: bool,
}
#[derive(Deserialize)]
struct ItemDefaults {
    class: i32,
    quality: i32,
}

#[derive(Deserialize)]
struct SkillFile {
    #[serde(rename = "schema_version")]
    _schema_version: u32,
    source_file_count: u32,
    skills: Vec<Skill>,
}
#[derive(Default, Deserialize)]
struct AnimationTiming {
    #[serde(default)]
    cast_time: String,
    #[serde(default)]
    fly_time: String,
    #[serde(default)]
    explode_time: String,
}
#[derive(Deserialize)]
struct Skill {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    profession: String,
    #[serde(default)]
    school: String,
    #[serde(default)]
    func: String,
    #[serde(default)]
    func_name: String,
    #[serde(default)]
    kind: i32,
    #[serde(default)]
    target: String,
    #[serde(default)]
    target_code: String,
    #[serde(default)]
    wu_xing: String,
    #[serde(default)]
    req_profession: String,
    #[serde(default)]
    max_level: u8,
    #[serde(default)]
    damage_cap: i32,
    #[serde(default)]
    damage_hits: i32,
    #[serde(default)]
    attack_range: i32,
    #[serde(default)]
    move_code: i32,
    #[serde(default)]
    move_type: String,
    #[serde(default)]
    direction: i32,
    #[serde(default)]
    position: i32,
    #[serde(default)]
    follow: i32,
    #[serde(default)]
    cast_action: i32,
    #[serde(default)]
    appendable: i32,
    #[serde(default)]
    unlock: SkillUnlock,
    #[serde(default)]
    runtime_base: SkillLevel,
    #[serde(default)]
    levels: Vec<SkillLevel>,
    #[serde(default)]
    anim_timing: AnimationTiming,
}
#[derive(Default, Deserialize)]
struct SkillUnlock {
    #[serde(default)]
    req_level: u8,
    #[serde(default)]
    fight_point_cost: i32,
    #[serde(default)]
    req_numen: i32,
    #[serde(default)]
    req_skill: String,
    #[serde(default)]
    req_skill_level: u8,
    #[serde(default)]
    req_item: String,
}
#[derive(Default, Deserialize)]
struct SkillLevel {
    #[serde(default)]
    req_level: u8,
    #[serde(default)]
    fight_point_cost: i32,
    #[serde(default)]
    req_numen: i32,
    #[serde(default)]
    req_skill: String,
    #[serde(default)]
    req_skill_level: u8,
    #[serde(default)]
    req_item: String,
    #[serde(default)]
    percent: i32,
    #[serde(default)]
    wu_xing_code: i32,
    #[serde(default)]
    summon: u16,
    #[serde(default)]
    appendable: i32,
    #[serde(default)]
    costs: SkillCosts,
    #[serde(default)]
    attack: Option<SkillAttack>,
    #[serde(default)]
    defend: Option<SkillAttack>,
    #[serde(default)]
    stat_bonus: SkillStatBonus,
    #[serde(default)]
    timing: SkillTiming,
    #[serde(default)]
    effects: HashMap<String, i32>,
}
#[derive(Default, Deserialize)]
struct SkillCosts {
    #[serde(default)]
    mana: i32,
    #[serde(default)]
    thew: i32,
    #[serde(default)]
    life: i32,
    #[serde(default)]
    dander: i32,
    #[serde(default)]
    numen: i32,
}
#[derive(Default, Deserialize)]
struct SkillAttack {
    #[serde(default)]
    phys: i32,
    #[serde(default)]
    magic: i32,
    #[serde(default)]
    fire: i32,
    #[serde(default)]
    lightning: i32,
    #[serde(default)]
    ice: i32,
    #[serde(default)]
    poison: i32,
}
#[derive(Default, Deserialize)]
struct SkillStatBonus {
    #[serde(default)]
    bonus_life: i32,
    #[serde(default)]
    bonus_thew: i32,
    #[serde(default)]
    bonus_mana: i32,
    #[serde(default)]
    bonus_accuracy: i32,
    #[serde(default)]
    bonus_dodge: i32,
}
#[derive(Default, Deserialize)]
struct SkillTiming {
    #[serde(default)]
    cooldown: u16,
    #[serde(default)]
    duration: u16,
    #[serde(default)]
    cast_delay: u16,
    #[serde(default)]
    aoe_range: i32,
    #[serde(default)]
    max_distance: i32,
    #[serde(default)]
    projectile_speed: i32,
    #[serde(default)]
    is_ultimate: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SkillOutcomeSpec {
    kind: p::SkillOutcomeKindStorage,
    channel: p::SkillOutcomeChannelStorage,
    operation: p::SkillOutcomeOperationStorage,
    lifecycle: p::SkillOutcomeLifecycleStorage,
    value_source: p::SkillValueSourceStorage,
}

fn skill_function(value: &str) -> Result<p::SkillFunctionStorage> {
    Ok(match value {
        "BASIC" => p::SkillFunctionStorage::Basic,
        "ENHANCE" => p::SkillFunctionStorage::Enhance,
        "RECOVER" => p::SkillFunctionStorage::Recover,
        "ATTACK" => p::SkillFunctionStorage::Attack,
        "REBOUND" => p::SkillFunctionStorage::Rebound,
        "IMMUNITY" => p::SkillFunctionStorage::Immunity,
        "LOWER" => p::SkillFunctionStorage::Lower,
        "RELIVE" => p::SkillFunctionStorage::Relive,
        "TURN" => p::SkillFunctionStorage::Turn,
        "APPEND" => p::SkillFunctionStorage::Append,
        "SUMMON" => p::SkillFunctionStorage::Summon,
        "CATCH" => p::SkillFunctionStorage::Catch,
        "LIVE" => p::SkillFunctionStorage::Live,
        _ => bail!("unknown skill function {value}"),
    })
}

fn skill_target(value: &str) -> Result<p::SkillTargetStorage> {
    Ok(match value {
        "SELF_OR_CASTER_AREA" => p::SkillTargetStorage::SelfOrCasterArea,
        "ENTITY" => p::SkillTargetStorage::Entity,
        "POINT_OR_AREA" => p::SkillTargetStorage::PointOrArea,
        _ => bail!("unknown skill target {value}"),
    })
}

fn skill_delivery(value: &str) -> Result<p::SkillDeliveryStorage> {
    Ok(match value {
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
        _ => bail!("unknown skill delivery {value}"),
    })
}

fn push_outcome(outcomes: &mut Vec<SkillOutcomeSpec>, outcome: SkillOutcomeSpec) {
    if !outcomes.contains(&outcome) {
        outcomes.push(outcome);
    }
}

fn outcome(
    kind: p::SkillOutcomeKindStorage,
    channel: p::SkillOutcomeChannelStorage,
    operation: p::SkillOutcomeOperationStorage,
    lifecycle: p::SkillOutcomeLifecycleStorage,
    value_source: p::SkillValueSourceStorage,
) -> SkillOutcomeSpec {
    SkillOutcomeSpec {
        kind,
        channel,
        operation,
        lifecycle,
        value_source,
    }
}

fn semantic_outcomes(skill: &Skill) -> Vec<SkillOutcomeSpec> {
    use p::{
        SkillOutcomeChannelStorage as Channel, SkillOutcomeKindStorage as Kind,
        SkillOutcomeLifecycleStorage as Lifecycle, SkillOutcomeOperationStorage as Operation,
        SkillValueSourceStorage as Source,
    };

    let mut outcomes = Vec::new();
    let mut levels = Vec::with_capacity(skill.levels.len() + 1);
    levels.push(&skill.runtime_base);
    levels.extend(&skill.levels);
    let has_attack = |read: fn(&SkillAttack) -> i32| {
        levels
            .iter()
            .filter_map(|level| level.attack.as_ref())
            .any(|value| read(value) != 0)
    };
    let has_defend = |read: fn(&SkillAttack) -> i32| {
        levels
            .iter()
            .filter_map(|level| level.defend.as_ref())
            .any(|value| read(value) != 0)
    };
    let passive = skill.func_name == "BASIC";
    let lifecycle = if passive {
        Lifecycle::Passive
    } else {
        Lifecycle::Timed
    };

    for (channel, source, read) in [
        (
            Channel::Phys,
            Source::AttackPhys,
            (|x: &SkillAttack| x.phys) as fn(&SkillAttack) -> i32,
        ),
        (Channel::Magic, Source::AttackMagic, |x: &SkillAttack| {
            x.magic
        }),
        (Channel::Fire, Source::AttackFire, |x: &SkillAttack| x.fire),
        (
            Channel::Lightning,
            Source::AttackLightning,
            |x: &SkillAttack| x.lightning,
        ),
        (Channel::Ice, Source::AttackIce, |x: &SkillAttack| x.ice),
        (Channel::Poison, Source::AttackPoison, |x: &SkillAttack| {
            x.poison
        }),
    ] {
        if !has_attack(read) {
            continue;
        }
        let spec = match skill.func_name.as_str() {
            "ATTACK" => outcome(
                Kind::Damage,
                channel,
                Operation::Apply,
                Lifecycle::Impact,
                source,
            ),
            "LOWER" => outcome(
                Kind::AttackStat,
                channel,
                Operation::Decrease,
                Lifecycle::Timed,
                source,
            ),
            "REBOUND" => outcome(
                Kind::ReflectDamage,
                channel,
                Operation::Reflect,
                Lifecycle::Timed,
                source,
            ),
            "IMMUNITY" => outcome(
                Kind::DamageImmunity,
                channel,
                Operation::Immunize,
                Lifecycle::Timed,
                source,
            ),
            _ => outcome(
                Kind::AttackStat,
                channel,
                Operation::Increase,
                lifecycle,
                source,
            ),
        };
        push_outcome(&mut outcomes, spec);
    }

    for (channel, source, read) in [
        (
            Channel::Phys,
            Source::DefendPhys,
            (|x: &SkillAttack| x.phys) as fn(&SkillAttack) -> i32,
        ),
        (Channel::Magic, Source::DefendMagic, |x: &SkillAttack| {
            x.magic
        }),
        (Channel::Fire, Source::DefendFire, |x: &SkillAttack| x.fire),
        (
            Channel::Lightning,
            Source::DefendLightning,
            |x: &SkillAttack| x.lightning,
        ),
        (Channel::Ice, Source::DefendIce, |x: &SkillAttack| x.ice),
        (Channel::Poison, Source::DefendPoison, |x: &SkillAttack| {
            x.poison
        }),
    ] {
        if has_defend(read) {
            push_outcome(
                &mut outcomes,
                outcome(
                    Kind::DefenceStat,
                    channel,
                    if skill.func_name == "LOWER" {
                        Operation::Decrease
                    } else {
                        Operation::Increase
                    },
                    lifecycle,
                    source,
                ),
            );
        }
    }

    for (channel, source, read) in [
        (
            Channel::Life,
            Source::BonusLife,
            (|x: &SkillStatBonus| x.bonus_life) as fn(&SkillStatBonus) -> i32,
        ),
        (Channel::Thew, Source::BonusThew, |x: &SkillStatBonus| {
            x.bonus_thew
        }),
        (Channel::Mana, Source::BonusMana, |x: &SkillStatBonus| {
            x.bonus_mana
        }),
        (
            Channel::Accuracy,
            Source::BonusAccuracy,
            |x: &SkillStatBonus| x.bonus_accuracy,
        ),
        (Channel::Dodge, Source::BonusDodge, |x: &SkillStatBonus| {
            x.bonus_dodge
        }),
    ] {
        if !levels.iter().any(|level| read(&level.stat_bonus) != 0) {
            continue;
        }
        let spec = match skill.func_name.as_str() {
            "RECOVER" => outcome(
                Kind::RestoreResource,
                channel,
                Operation::Restore,
                Lifecycle::Immediate,
                source,
            ),
            "REBOUND" => outcome(
                Kind::ConvertDamageToResource,
                channel,
                Operation::Convert,
                Lifecycle::Timed,
                source,
            ),
            "LOWER" => outcome(
                if channel == Channel::Accuracy {
                    Kind::Accuracy
                } else if channel == Channel::Dodge {
                    Kind::Dodge
                } else {
                    Kind::MaximumStat
                },
                channel,
                Operation::Decrease,
                Lifecycle::Timed,
                source,
            ),
            _ => outcome(
                Kind::MaximumStat,
                channel,
                Operation::Increase,
                lifecycle,
                source,
            ),
        };
        push_outcome(&mut outcomes, spec);
    }

    let effect_specs = [
        (
            "speed",
            Kind::MoveSpeed,
            Channel::Movement,
            Source::EffectSpeed,
        ),
        ("fixup", Kind::Root, Channel::Root, Source::EffectFixup),
        ("faint", Kind::Stun, Channel::Stun, Source::EffectFaint),
        ("hide", Kind::Stealth, Channel::None, Source::EffectHide),
        ("move", Kind::Relocate, Channel::None, Source::EffectMove),
        (
            "random",
            Kind::Relocate,
            Channel::None,
            Source::EffectRandom,
        ),
        (
            "cool",
            Kind::ResetCooldown,
            Channel::None,
            Source::EffectCool,
        ),
        (
            "next_cool",
            Kind::ResetCooldown,
            Channel::None,
            Source::EffectNextCool,
        ),
        ("super", Kind::Critical, Channel::None, Source::EffectSuper),
        (
            "find_hide",
            Kind::DetectStealth,
            Channel::None,
            Source::EffectFindHide,
        ),
        (
            "attack_wu",
            Kind::TransformElement,
            Channel::AttackElement,
            Source::EffectAttackWu,
        ),
        (
            "defend_wu",
            Kind::TransformElement,
            Channel::DefenceElement,
            Source::EffectDefendWu,
        ),
        (
            "suck",
            Kind::DamageShield,
            Channel::AllDamage,
            Source::EffectSuck,
        ),
        (
            "no_expend",
            Kind::WaiveResourceCost,
            Channel::None,
            Source::EffectNoExpend,
        ),
        (
            "mana_life",
            Kind::ConvertDamageToResource,
            Channel::Mana,
            Source::EffectManaLife,
        ),
        (
            "thew_life",
            Kind::ConvertDamageToResource,
            Channel::Thew,
            Source::EffectThewLife,
        ),
        (
            "unchain",
            Kind::CleanseControl,
            Channel::None,
            Source::EffectUnchain,
        ),
        (
            "summon_life",
            Kind::SacrificeSummonForLife,
            Channel::Life,
            Source::EffectSummonLife,
        ),
        (
            "trans_life",
            Kind::TransferLife,
            Channel::Life,
            Source::EffectTransLife,
        ),
        (
            "accuracy",
            Kind::Accuracy,
            Channel::Accuracy,
            Source::EffectAccuracy,
        ),
        ("dodge", Kind::Dodge, Channel::Dodge, Source::EffectDodge),
    ];
    for (key, mut kind, channel, source) in effect_specs {
        let values: Vec<_> = levels
            .iter()
            .filter_map(|level| level.effects.get(key).copied())
            .filter(|value| *value != 0)
            .collect();
        if values.is_empty() {
            continue;
        }
        if skill.func_name == "IMMUNITY" && matches!(key, "speed" | "fixup" | "faint") {
            kind = Kind::CrowdControlImmunity;
        } else if key == "speed" && values.iter().any(|value| *value < 0) {
            kind = Kind::Slow;
        }
        let operation = if kind == Kind::CrowdControlImmunity {
            Operation::Immunize
        } else if kind == Kind::CleanseControl {
            Operation::Cleanse
        } else if matches!(
            kind,
            Kind::Relocate
                | Kind::ResetCooldown
                | Kind::WaiveResourceCost
                | Kind::Stealth
                | Kind::DetectStealth
                | Kind::DamageShield
                | Kind::TransformElement
                | Kind::EnchantWeapon
                | Kind::SacrificeSummonForLife
                | Kind::TransferLife
        ) {
            Operation::Apply
        } else if values.iter().any(|value| *value < 0) {
            Operation::Decrease
        } else {
            Operation::Increase
        };
        let effect_lifecycle = if matches!(
            kind,
            Kind::Relocate
                | Kind::ResetCooldown
                | Kind::CleanseControl
                | Kind::SacrificeSummonForLife
                | Kind::TransferLife
        ) {
            Lifecycle::Immediate
        } else if skill.func_name == "ATTACK" || skill.func_name == "LOWER" {
            Lifecycle::Impact
        } else if passive {
            Lifecycle::Passive
        } else {
            Lifecycle::Timed
        };
        push_outcome(
            &mut outcomes,
            outcome(kind, channel, operation, effect_lifecycle, source),
        );
    }

    let generic = match skill.func_name.as_str() {
        "BASIC" => Some((
            Kind::PassiveProjection,
            Operation::Apply,
            Lifecycle::Passive,
        )),
        "SUMMON" => Some((
            Kind::SummonCompanion,
            Operation::Spawn,
            Lifecycle::Immediate,
        )),
        "RELIVE" => Some((Kind::Revive, Operation::Revive, Lifecycle::Immediate)),
        "CATCH" => Some((Kind::CapturePet, Operation::Capture, Lifecycle::Operation)),
        "LIVE" => Some((
            Kind::LifeOperation,
            Operation::Execute,
            Lifecycle::Operation,
        )),
        "APPEND" => Some((Kind::EnchantWeapon, Operation::Apply, Lifecycle::Timed)),
        _ => None,
    };
    if let Some((kind, operation, lifecycle)) = generic {
        push_outcome(
            &mut outcomes,
            outcome(kind, Channel::None, operation, lifecycle, Source::None),
        );
    }
    outcomes
}

fn strings<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    values: &[String],
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>> {
    let offsets: Vec<_> = values.iter().map(|v| b.create_string(v)).collect();
    b.create_vector(&offsets)
}

fn item_definition<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    x: &Item,
) -> flatbuffers::WIPOffset<p::ItemDefinitionStorage<'a>> {
    let id = b.create_string(&x.id);
    let name = b.create_string(&x.name);
    let source_lines = b.create_vector(&x.source.occurrence_lines);
    let source = p::ItemSourceLocationStorage::create(
        b,
        &p::ItemSourceLocationStorageArgs {
            server_line: x.source.server_line,
            client_line: x.source.client_line,
            occurrence_lines: Some(source_lines),
        },
    );
    let kind_name = b.create_string(&x.kind.name);
    let kind = p::ItemKindStorage::create(
        b,
        &p::ItemKindStorageArgs {
            source_id: x.kind.source_id,
            name: Some(kind_name),
            equipment: x.kind.equipment,
            has_equip_slot: x.kind.equip_slot.is_some(),
            equip_slot: x.kind.equip_slot.unwrap_or_default(),
        },
    );
    let requirements = p::ItemRequirementsStorage::create(
        b,
        &p::ItemRequirementsStorageArgs {
            gender: x.requirements.gender,
            profession: x.requirements.profession,
            level: x.requirements.level,
            numen: x.requirements.numen,
            strength: x.requirements.strength,
            celerity: x.requirements.celerity,
            body: x.requirements.body,
            soul: x.requirements.soul,
        },
    );
    let economy = p::ItemEconomyStorage::create(
        b,
        &p::ItemEconomyStorageArgs {
            base_price: x.economy.base_price,
            general_shop_can_sell: x.economy.general_shop_can_sell,
            player_sale_identified_divisor: x.economy.player_sale_identified_divisor,
            player_sale_unidentified_divisor: x.economy.player_sale_unidentified_divisor,
        },
    );
    let attack = b.create_vector(&x.stats.attack);
    let defend = b.create_vector(&x.stats.defend);
    let restore = b.create_vector(&x.stats.restore);
    let fetch = b.create_vector(&x.stats.fetch);
    let enhance = b.create_vector(&x.stats.enhance);
    let stats = p::ItemStatsStorage::create(
        b,
        &p::ItemStatsStorageArgs {
            attack: Some(attack),
            defend: Some(defend),
            accuracy: x.stats.accuracy,
            dodge: x.stats.dodge,
            life: x.stats.life,
            thew: x.stats.thew,
            mana: x.stats.mana,
            luck: x.stats.luck,
            restore: Some(restore),
            fetch: Some(fetch),
            enhance: Some(enhance),
            durability_max: x.stats.durability_max,
            gem_max: x.stats.gem_max,
            speed: x.stats.speed,
            suit: x.stats.suit,
            hurt_max: x.stats.hurt_max,
            unit_hurt: x.stats.unit_hurt,
        },
    );
    let merge_keys = strings(b, &x.behavior.stack.merge_keys);
    let stack = p::ItemStackRulesStorage::create(
        b,
        &p::ItemStackRulesStorageArgs {
            enabled: x.behavior.stack.enabled,
            limit: x.behavior.stack.limit,
            merge_keys: Some(merge_keys),
        },
    );
    let use_kind = b.create_string(&x.behavior.use_kind);
    let script_file = b.create_string(x.behavior.script_file.as_deref().unwrap_or(""));
    let behavior = p::ItemBehaviorStorage::create(
        b,
        &p::ItemBehaviorStorageArgs {
            use_kind: Some(use_kind),
            script_file: Some(script_file),
            has_script_file: x.behavior.script_file.is_some(),
            client_use_mode: x.behavior.client_use_mode.unwrap_or_default(),
            has_client_use_mode: x.behavior.client_use_mode.is_some(),
            duration_seconds: x.behavior.duration_seconds,
            stack: Some(stack),
            source_flags: x.behavior.source_flags,
            can_drop: x.behavior.can_drop,
            can_trade: x.behavior.can_trade,
            can_player_sell: x.behavior.can_player_sell,
        },
    );
    let defaults = p::ItemInstanceDefaultsStorage::create(
        b,
        &p::ItemInstanceDefaultsStorageArgs {
            class: x.instance_defaults_in_source_file.class,
            quality: x.instance_defaults_in_source_file.quality,
        },
    );
    let visual_asset_id = b.create_string(&x.visual_asset_id);
    let image_base = b.create_string(&x.image_base);
    let sound_file = b.create_string(&x.sound_file);
    let sound_source = b.create_string(x.sound_source.as_deref().unwrap_or(""));
    let sound_hash = b.create_string(x.sound_source_sha256.as_deref().unwrap_or(""));
    let description = b.create_string(&x.description);
    let mut fields = x.source_fields.iter().collect::<Vec<_>>();
    fields.sort_by_key(|(k, _)| *k);
    let field_offsets: Vec<_> = fields
        .into_iter()
        .map(|(k, v)| {
            let key = b.create_string(k);
            let value = b.create_string(v);
            p::CatalogueStringPair::create(
                b,
                &p::CatalogueStringPairArgs {
                    key: Some(key),
                    value: Some(value),
                },
            )
        })
        .collect();
    let source_fields = b.create_vector(&field_offsets);
    p::ItemDefinitionStorage::create(
        b,
        &p::ItemDefinitionStorageArgs {
            id: Some(id),
            name: Some(name),
            source_order: x.source_order,
            source: Some(source),
            kind: Some(kind),
            equip_id: x.equip_id,
            requirements: Some(requirements),
            economy: Some(economy),
            stats: Some(stats),
            behavior: Some(behavior),
            instance_defaults: Some(defaults),
            visual_asset_id: Some(visual_asset_id),
            image_base: Some(image_base),
            sound_file: Some(sound_file),
            sound_source: Some(sound_source),
            has_sound_source: x.sound_source.is_some(),
            sound_source_sha256: Some(sound_hash),
            has_sound_source_sha256: x.sound_source_sha256.is_some(),
            description: Some(description),
            source_fields: Some(source_fields),
        },
    )
}

fn compile_items(path: &Path) -> Result<Vec<u8>> {
    let source: ItemFile = serde_json::from_slice(
        &std::fs::read(path).with_context(|| format!("read {}", path.display()))?,
    )
    .with_context(|| format!("decode {}", path.display()))?;
    if source.items.len() != source.counts.effective_items as usize {
        bail!("item count mismatch")
    }
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(12 * 1024 * 1024);
    let items: Vec<_> = source
        .items
        .iter()
        .map(|x| item_definition(&mut b, x))
        .collect();
    let items = b.create_vector(&items);
    let server_path = b.create_string(&source.source_contract.server_item_list);
    let server_hash = b.create_string(&source.source_contract.server_item_list_sha256);
    let client_path = b.create_string(&source.source_contract.client_item_list);
    let client_hash = b.create_string(&source.source_contract.client_item_list_sha256);
    let policy = b.create_string(&source.source_contract.duplicate_policy);
    let kind_names = strings(&mut b, &source.kind_names);
    let visual_ids = strings(
        &mut b,
        &source
            .visual_assets
            .iter()
            .map(|v| v.id.clone())
            .collect::<Vec<_>>(),
    );
    let root = p::ItemCatalogueStorage::create(
        &mut b,
        &p::ItemCatalogueStorageArgs {
            schema_version: source.schema_version,
            source_sections: source.counts.source_sections,
            effective_items: source.counts.effective_items,
            duplicate_section_occurrences: source.counts.duplicate_section_occurrences,
            resolved_sound_files: source.counts.resolved_sound_files,
            server_item_list: Some(server_path),
            server_item_list_sha256: Some(server_hash),
            client_item_list: Some(client_path),
            client_item_list_sha256: Some(client_hash),
            duplicate_policy: Some(policy),
            kind_names: Some(kind_names),
            visual_asset_ids: Some(visual_ids),
            items: Some(items),
        },
    );
    b.finish_size_prefixed(root, None);
    Ok(b.finished_data().to_vec())
}

fn attack<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    x: &SkillAttack,
) -> flatbuffers::WIPOffset<p::SkillAttackStorage<'a>> {
    p::SkillAttackStorage::create(
        b,
        &p::SkillAttackStorageArgs {
            phys: x.phys,
            magic: x.magic,
            fire: x.fire,
            lightning: x.lightning,
            ice: x.ice,
            poison: x.poison,
        },
    )
}
fn level<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    x: &SkillLevel,
) -> flatbuffers::WIPOffset<p::SkillLevelStorage<'a>> {
    let req_skill = b.create_string(&x.req_skill);
    let req_item = b.create_string(&x.req_item);
    let costs = p::SkillCostsStorage::create(
        b,
        &p::SkillCostsStorageArgs {
            mana: x.costs.mana,
            thew: x.costs.thew,
            life: x.costs.life,
            dander: x.costs.dander,
            numen: x.costs.numen,
        },
    );
    let atk = x.attack.as_ref().map(|v| attack(b, v));
    let def = x.defend.as_ref().map(|v| attack(b, v));
    let bonus = p::SkillStatBonusStorage::create(
        b,
        &p::SkillStatBonusStorageArgs {
            bonus_life: x.stat_bonus.bonus_life,
            bonus_thew: x.stat_bonus.bonus_thew,
            bonus_mana: x.stat_bonus.bonus_mana,
            bonus_accuracy: x.stat_bonus.bonus_accuracy,
            bonus_dodge: x.stat_bonus.bonus_dodge,
        },
    );
    let timing = p::SkillTimingStorage::create(
        b,
        &p::SkillTimingStorageArgs {
            cooldown: x.timing.cooldown,
            duration: x.timing.duration,
            cast_delay: x.timing.cast_delay,
            aoe_range: x.timing.aoe_range,
            max_distance: x.timing.max_distance,
            projectile_speed: x.timing.projectile_speed,
            is_ultimate: x.timing.is_ultimate,
        },
    );
    let mut effects = x.effects.iter().collect::<Vec<_>>();
    effects.sort_by_key(|(k, _)| *k);
    let offsets: Vec<_> = effects
        .into_iter()
        .map(|(k, v)| {
            let key = b.create_string(k);
            p::SkillEffectStorage::create(
                b,
                &p::SkillEffectStorageArgs {
                    key: Some(key),
                    value: *v,
                },
            )
        })
        .collect();
    let effects = b.create_vector(&offsets);
    p::SkillLevelStorage::create(
        b,
        &p::SkillLevelStorageArgs {
            req_level: x.req_level,
            fight_point_cost: x.fight_point_cost,
            req_numen: x.req_numen,
            req_skill: Some(req_skill),
            req_skill_level: x.req_skill_level,
            req_item: Some(req_item),
            percent: x.percent,
            wu_xing_code: x.wu_xing_code,
            summon: x.summon,
            appendable: x.appendable,
            costs: Some(costs),
            attack: atk,
            defend: def,
            stat_bonus: Some(bonus),
            timing: Some(timing),
            effects: Some(effects),
        },
    )
}
fn skill<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    x: &Skill,
) -> Result<flatbuffers::WIPOffset<p::SkillTemplateStorage<'a>>> {
    let id = b.create_string(&x.id);
    let name = b.create_string(&x.name);
    let description = b.create_string(&x.description);
    let profession = b.create_string(&x.profession);
    let school = b.create_string(&x.school);
    let func = b.create_string(&x.func);
    let func_name = b.create_string(&x.func_name);
    let target = b.create_string(&x.target);
    let target_code = b.create_string(&x.target_code);
    let wu_xing = b.create_string(&x.wu_xing);
    let req_profession = b.create_string(&x.req_profession);
    let move_type = b.create_string(&x.move_type);
    let unlock_skill = b.create_string(&x.unlock.req_skill);
    let unlock_item = b.create_string(&x.unlock.req_item);
    let unlock = p::SkillUnlockStorage::create(
        b,
        &p::SkillUnlockStorageArgs {
            req_level: x.unlock.req_level,
            fight_point_cost: x.unlock.fight_point_cost,
            req_numen: x.unlock.req_numen,
            req_skill: Some(unlock_skill),
            req_skill_level: x.unlock.req_skill_level,
            req_item: Some(unlock_item),
        },
    );
    let runtime_base = level(b, &x.runtime_base);
    let levels: Vec<_> = x.levels.iter().map(|v| level(b, v)).collect();
    let levels = b.create_vector(&levels);
    let cast_time = b.create_string(&x.anim_timing.cast_time);
    let fly_time = b.create_string(&x.anim_timing.fly_time);
    let explode_time = b.create_string(&x.anim_timing.explode_time);
    let anim = p::SkillAnimationTimingStorage::create(
        b,
        &p::SkillAnimationTimingStorageArgs {
            cast_time: Some(cast_time),
            fly_time: Some(fly_time),
            explode_time: Some(explode_time),
        },
    );
    let player_skill = matches!(x.profession.as_str(), "释家" | "道家" | "儒家" | "生活");
    let function = match skill_function(&x.func_name) {
        Ok(function) => function,
        Err(_) if !player_skill => p::SkillFunctionStorage::Unspecified,
        Err(error) => return Err(error).with_context(|| format!("classify player skill {}", x.id)),
    };
    let activation = match function {
        p::SkillFunctionStorage::Basic => p::SkillActivationStorage::Passive,
        p::SkillFunctionStorage::Live => p::SkillActivationStorage::LifeOperation,
        _ => p::SkillActivationStorage::Active,
    };
    let semantic_outcomes = semantic_outcomes(x)
        .into_iter()
        .map(|outcome| {
            p::SkillOutcomeStorage::create(
                b,
                &p::SkillOutcomeStorageArgs {
                    kind: outcome.kind,
                    channel: outcome.channel,
                    operation: outcome.operation,
                    lifecycle: outcome.lifecycle,
                    value_source: outcome.value_source,
                },
            )
        })
        .collect::<Vec<_>>();
    let semantic_outcomes = b.create_vector(&semantic_outcomes);
    let semantic = p::SkillSemanticStorage::create(
        b,
        &p::SkillSemanticStorageArgs {
            activation,
            function,
            target: match skill_target(&x.target) {
                Ok(target) => target,
                Err(_) if !player_skill => p::SkillTargetStorage::Unspecified,
                Err(error) => {
                    return Err(error).with_context(|| format!("classify player skill {}", x.id));
                }
            },
            delivery: match skill_delivery(&x.move_type) {
                Ok(delivery) => delivery,
                Err(_) if !player_skill => p::SkillDeliveryStorage::Unspecified,
                Err(error) => {
                    return Err(error).with_context(|| format!("classify player skill {}", x.id));
                }
            },
            outcomes: Some(semantic_outcomes),
        },
    );
    Ok(p::SkillTemplateStorage::create(
        b,
        &p::SkillTemplateStorageArgs {
            id: Some(id),
            name: Some(name),
            description: Some(description),
            profession: Some(profession),
            school: Some(school),
            func: Some(func),
            func_name: Some(func_name),
            kind: x.kind,
            target: Some(target),
            target_code: Some(target_code),
            wu_xing: Some(wu_xing),
            req_profession: Some(req_profession),
            max_level: x.max_level,
            damage_cap: x.damage_cap,
            damage_hits: x.damage_hits,
            attack_range: x.attack_range,
            move_code: x.move_code,
            move_type: Some(move_type),
            direction: x.direction,
            position: x.position,
            follow_: x.follow,
            cast_action: x.cast_action,
            appendable: x.appendable,
            unlock: Some(unlock),
            runtime_base: Some(runtime_base),
            levels: Some(levels),
            anim_timing: Some(anim),
            semantic: Some(semantic),
        },
    ))
}
fn compile_skills(source: SkillFile) -> Result<Vec<u8>> {
    if source.skills.len() != source.source_file_count as usize {
        bail!("skill count mismatch")
    }
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(4 * 1024 * 1024);
    let skills: Vec<_> = source
        .skills
        .iter()
        .map(|x| skill(&mut b, x))
        .collect::<Result<Vec<_>>>()?;
    let skills = b.create_vector(&skills);
    let root = p::SkillCatalogueStorage::create(
        &mut b,
        &p::SkillCatalogueStorageArgs {
            schema_version: 2,
            source_file_count: source.source_file_count,
            skills: Some(skills),
        },
    );
    b.finish_size_prefixed(root, None);
    Ok(b.finished_data().to_vec())
}

fn load_skill_source(skills_dir: &Path) -> Result<SkillFile> {
    let catalogue = skills_dir.join("catalogue.json");
    if catalogue.is_file() {
        return serde_json::from_slice(
            &std::fs::read(&catalogue).with_context(|| format!("read {}", catalogue.display()))?,
        )
        .with_context(|| format!("decode {}", catalogue.display()));
    }

    let mut paths = Vec::new();
    for profession in std::fs::read_dir(skills_dir)
        .with_context(|| format!("read skill directory {}", skills_dir.display()))?
    {
        let profession = profession?.path();
        if !profession.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(&profession)
            .with_context(|| format!("read skill directory {}", profession.display()))?
        {
            let path = entry?.path();
            if path.extension().and_then(|value| value.to_str()) == Some("json") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let skills = paths
        .iter()
        .map(|path| {
            serde_json::from_slice(
                &std::fs::read(path).with_context(|| format!("read {}", path.display()))?,
            )
            .with_context(|| format!("decode {}", path.display()))
        })
        .collect::<Result<Vec<Skill>>>()?;
    if skills.is_empty() {
        bail!("no skill declarations in {}", skills_dir.display());
    }
    Ok(SkillFile {
        _schema_version: 2,
        source_file_count: u32::try_from(skills.len()).context("too many skill declarations")?,
        skills,
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("fbs.tmp");
    std::fs::write(&tmp, bytes).with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("install {}", path.display()))
}
fn main() -> Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let first = arguments
        .next()
        .context("usage: xlqy-catalogue-compiler [--skills-only] <data-directory>")?;
    let (skills_only, root) = if first == "--skills-only" {
        (
            true,
            arguments
                .next()
                .map(PathBuf::from)
                .context("--skills-only requires a data directory")?,
        )
    } else {
        (false, PathBuf::from(first))
    };
    if arguments.next().is_some() {
        bail!("unexpected extra catalogue compiler argument");
    }
    let item_path = root.join("items/catalogue.json");
    let items = if skills_only {
        None
    } else {
        let bytes = compile_items(&item_path)?;
        flatbuffers::size_prefixed_root::<p::ItemCatalogueStorage>(&bytes)
            .context("verify item catalogue")?;
        write_atomic(&root.join("items/catalogue.fbs"), &bytes)?;
        Some(bytes)
    };
    let skills = compile_skills(load_skill_source(&root.join("skills"))?)?;
    flatbuffers::size_prefixed_root::<p::SkillCatalogueStorage>(&skills)
        .context("verify skill catalogue")?;
    write_atomic(&root.join("skills/catalogue.fbs"), &skills)?;
    if let Some(items) = items {
        println!(
            "compiled {} item bytes and {} skill bytes",
            items.len(),
            skills.len()
        );
    } else {
        println!("compiled {} skill bytes", skills.len());
    }
    Ok(())
}
