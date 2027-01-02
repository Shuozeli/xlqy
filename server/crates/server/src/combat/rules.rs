use super::*;

/// The actor an offensive player skill (or attack) is aimed at or sweeps over.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SkillDamageTarget<'a> {
    Npc(&'a NpcInstance),
    Player {
        victim: &'a PlayerState,
        relation: PvpRelation<'a>,
    },
}

/// The world facts `IsCanPk` reads beside the two players: the victim map's
/// PK mode (`KsMap::m_PkMode`), the shared-team check, and the configured
/// `GameServer.ini` switches.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PvpRelation<'a> {
    pub map_pk_mode: u8,
    pub same_party: bool,
    pub rules: &'a crate::social::PkRules,
}

impl World {
    /// The `IsCanPk` relation between two online players on `map_id`.
    pub(crate) fn pvp_relation(&self, map_id: &str, first: &str, second: &str) -> PvpRelation<'_> {
        PvpRelation {
            map_pk_mode: self.maps.get(map_id).map_or(1, |map| map.pk_mode),
            same_party: self.players_share_party(first, second),
            rules: &self.data.pk_rules,
        }
    }

    /// `combat::can_damage` for a player attacker against a player victim
    /// on the victim's map.
    pub(crate) fn player_can_damage_player(
        &self,
        attacker: &PlayerState,
        victim: &PlayerState,
    ) -> bool {
        can_damage(
            attacker,
            SkillDamageTarget::Player {
                victim,
                relation: self.pvp_relation(&victim.map, &victim.name, &attacker.name),
            },
        )
    }
}

/// The single decision of whether a player's offensive skill may damage
/// `target`.
///
/// The original lets a single-target skill be cast at any living actor:
/// `KmSpc::UseSkill` (blade2/src/KmSpc.cpp:287-338) only drops item, object
/// and resource targets (and NPC targets of non-attack functions) and then
/// issues `DoCommand(NPC_MAGIC)`; `RecvSpcMagic` (GameServer
/// GameMain.cpp:1859-1965) charges the cost, starts the cooldown and
/// broadcasts the cast without looking at the target's relation. Whether the
/// cast hurts anybody is decided per victim: only hostile monsters take
/// damage (`KmNpc::DoWithObject`, blade2/src/KmNpc.cpp:1209-1214 attacks
/// `ACT_PASS`/`ACT_INIT` only), a talk NPC never does, and another player only
/// under `IsCanPk` (`SpcPkMpc`, GameMain.cpp:20685-20698).
///
/// For a player victim this is the whole `SpcBeAttackByMpc` front gate
/// (GameMain.cpp:4957-4980), in source order: either side GM-hidden →
/// `IsCanPk` (team first, then mutual 切磋 anywhere, then the map rule with
/// 仇杀/red-name, level 30, guild and partner guards, and the arena rules) →
/// victim dead or attacker without life → 护身符. Basic attacks, skills,
/// summons, pets and rebounds all pass through here; a refused hit simply
/// does no damage, so a skill aimed at a friendly player still casts.
pub(crate) fn can_damage(attacker: &PlayerState, target: SkillDamageTarget<'_>) -> bool {
    match target {
        // `RecvNpcBeAttack`/`RecvNpcBeMagic` refuse an ACT_TALK NPC
        // (GameMain.cpp:4324-4326, 4421-4423) and `KmNpcList::OnAttack`/
        // `OnMagic` report only ACT_PASS/ACT_INIT (KmNpcList.cpp:94-120), so
        // a monster a script left talking, or a pickup/resource 行为, is never
        // damaged. (Unspecified is the remake's synthesized-monster default.)
        SkillDamageTarget::Npc(npc) => {
            use xlqy3_shared::models::EntityInteraction;
            npc.entity_kind == EntityKind::Enemy
                && !matches!(
                    npc.interaction,
                    EntityInteraction::Talk
                        | EntityInteraction::Item
                        | EntityInteraction::Dig
                        | EntityInteraction::Gather
                )
                && npc.is_alive()
                && npc.state != EntityState::Dead
        }
        SkillDamageTarget::Player { victim, relation } => {
            !crate::source_flags::active(attacker, crate::source_flags::HIDE)
                && !crate::source_flags::active(victim, crate::source_flags::HIDE)
                && crate::social::can_pk(
                    victim,
                    attacker,
                    relation.map_pk_mode,
                    relation.rules,
                    relation.same_party,
                )
                && !victim.dead
                && victim.life > 0
                && attacker.life > 0
                && !crate::social::protected_by_charm(
                    victim,
                    attacker,
                    relation.map_pk_mode,
                    relation.rules,
                )
        }
    }
}

#[cfg(test)]
pub(super) fn player_attack_channels(player: &PlayerState) -> DamageChannels {
    DamageChannels {
        physical: player.phys_atk,
        magical: player.magic_atk,
        fire: player.fire_atk,
        lightning: player.lightning_atk,
        ice: player.ice_atk,
        poison: player.poison_atk,
    }
}

#[cfg(test)]
pub(super) fn npc_defence_channels(target: &NpcTemplate) -> DamageChannels {
    DamageChannels {
        physical: target.phys_def,
        magical: target.magic_def,
        fire: target.fire_def,
        lightning: target.lightning_def,
        ice: target.ice_def,
        poison: target.poison_def,
    }
}

pub(super) fn npc_attack_channels(npc: &NpcInstance) -> DamageChannels {
    DamageChannels {
        physical: npc.template.phys_atk + npc.effects.values[effects::VALUE_LOWER_ATTACK],
        magical: npc.template.magic_atk + npc.effects.values[effects::VALUE_MAGIC_ATTACK],
        fire: npc.template.fire_atk,
        lightning: npc.template.lightning_atk,
        ice: npc.template.ice_atk,
        poison: npc.template.poison_atk,
    }
}

pub(super) fn source_skill_id(file: &str) -> String {
    // `\skill\新增\...` and `\Skill\...` name one Windows directory.
    crate::world::npc_magic_presentation::npc_magic_skill_id(file)
}


pub(super) fn source_skill_primary(profession: Profession) -> PrimaryDamage {
    // Original m_Profession is 0=释家, 1=儒家, 2=道家. The web enum reserves
    // zero for an unset character, so compare semantic values, not raw bytes.
    match profession {
        Profession::Buddhist | Profession::None => PrimaryDamage::Physical,
        Profession::Scholar | Profession::Taoist => PrimaryDamage::Magical,
    }
}


pub(crate) fn apply_append_effects(player: &PlayerState, level: &mut crate::skills::SkillLevel) {
    for (name, slot) in [
        ("speed", effects::VALUE_APPEND_SPEED),
        ("fixup", effects::VALUE_APPEND_FIXUP),
        ("faint", effects::VALUE_APPEND_FAINT),
    ] {
        level
            .effects
            .insert(name.to_string(), player.effects.values[slot]);
    }
}


pub(super) fn source_applied_damage(calculated_damage: i32, target_life: i32) -> i32 {
    calculated_damage.min(target_life)
}

/// Source `NpcBeKilled` boss notice 「『NPC』被『玩家』杀死了」, sent only
/// for `m_Class > 1`.
pub(crate) fn boss_kill_notice(source_class: u8, npc_name: &str, owner: &str) -> Option<String> {
    (source_class > 1).then(|| xlqy3_shared::tr!("『{}』被『{}』杀死了", npc_name, owner).into())
}

/// Rebuild the selected `NpcBeKilled` reward immediately before its
/// per-recipient level-gap and party branches.
///
/// Generated templates retain the already-combined ordinary base plus
/// persistent boss bonus. Windows multiplies only the former, then adds the
/// boss portion, so split it with the retained source class/type fields.
pub(super) fn source_team_activity_exp(
    exp_reward: i64,
    source_class: u8,
    source_type: u8,
    contributor_count: usize,
    limit: i32,
) -> i64 {
    let boss_bonus = if source_class != 0 && source_type == 0 {
        i64::from(source_class) * 100
    } else {
        0
    };
    let ordinary_base = exp_reward.saturating_sub(boss_bonus);
    let multiplier = if limit > 1 {
        i64::try_from(contributor_count)
            .unwrap_or(i64::MAX)
            .min(i64::from(limit))
    } else {
        1
    };
    ordinary_base
        .saturating_mul(multiplier)
        .saturating_add(boss_bonus)
}


/// Reconstruct the original `任务记录` lookup used by `NpcDropTaskItem`.
///
/// Canonical task execution stores those records in `task_state.source_logs`.
/// Older durable rows used flattened `task_<id>` compatibility variables, so
/// retain them only when no canonical value exists.
pub(super) fn source_drop_task_vars(player: &PlayerState) -> HashMap<String, i32> {
    let mut values = player.task_vars.clone();
    for (task_id, progress) in &player.task_state.source_logs {
        values.insert(format!("task_{task_id}"), *progress);
    }
    values.into_inner()
}


/// `RecvNpcBeAttack` m_Check[9] gate (GameMain.cpp:4347-4356). Returns
/// whether this physical hit is accepted; a rejected early hit increments the
/// counter, which `SpcOnTimer` decrements once per second.
pub(crate) fn source_accept_physical_hit(player: &mut PlayerState) -> bool {
    if player.source_attack_check == 0 {
        player.source_attack_check = 1;
        true
    } else {
        player.source_attack_check = player.source_attack_check.saturating_add(1);
        false
    }
}

/// `NpcBeAttackBySpc` guild-arena gate (`m_PkMode == 3`, GameMain.cpp:4518).
pub(crate) fn source_guild_arena_level_gap_blocks(
    pk_mode: u8,
    player_level: u8,
    npc_level: u8,
) -> bool {
    pk_mode == 3 && player_level.abs_diff(npc_level) > 10
}

/// Minimum attacks per 1 point of weapon durability loss, preventing late-game
/// 5-digit crits from shattering a weapon in 1–2 minutes while keeping steady wear.
const V3_WEAPON_WEAR_HITS_MIN: i32 = 12;
/// Minimum hits taken per 1 point of armour durability loss per rotated piece.
const V3_ARMOUR_WEAR_HITS_MIN: i32 = 8;

/// Recalibrated per-hit durability wear contribution: caps single-hit wear at
/// `hurt_max / min_hits_per_point` so high damage never causes runaway wear.
pub(crate) fn calibrated_combat_wear_life(
    raw_life: i32,
    hurt_max: i32,
    min_hits_per_point: i32,
) -> i32 {
    if raw_life <= 0 {
        return 0;
    }
    let cap = (hurt_max.max(200) / min_hits_per_point.max(1)).max(1);
    raw_life.min(cap)
}

/// Apply `SubWeaponWear` with calibrated per-hit wear cap and, when the weapon
/// broke, rebuild player stats so a zero-durability weapon stops contributing.
pub(crate) fn apply_source_weapon_wear(
    player: &mut PlayerState,
    items: &crate::items::ItemCatalogue,
    life: i32,
) -> crate::equipment::WeaponWearOutcome {
    let hurt_max = player
        .inventory
        .equip
        .iter()
        .flatten()
        .find(|it| it.kind == 6)
        .and_then(|it| items.definition(&it.name))
        .map_or(2_000, |d| d.stats.hurt_max);
    let eff_life = calibrated_combat_wear_life(life, hurt_max, V3_WEAPON_WEAR_HITS_MIN);
    let outcome = crate::equipment::sub_weapon_wear(player, items, eff_life);
    if outcome.broke {
        crate::equipment::recalculate_player(player, items, crate::inventory::source_local_day());
    }
    outcome
}

/// Apply `SubEquipWear` with calibrated per-hit wear cap (combat hits only;
/// natural online wear keeps its gentle `unit_hurt` cadence) and rebuild stats on break.
pub(crate) fn apply_source_armour_wear(
    player: &mut PlayerState,
    items: &crate::items::ItemCatalogue,
    life: i32,
    natural: bool,
) -> crate::equipment::WeaponWearOutcome {
    let eff_life = if natural {
        life
    } else {
        let hurt_max = player
            .inventory
            .equip
            .iter()
            .flatten()
            .find(|it| it.kind < 6 && it.kind != 1 && it.kind != 2)
            .and_then(|it| items.definition(&it.name))
            .map_or(2_000, |d| d.stats.hurt_max);
        calibrated_combat_wear_life(life, hurt_max, V3_ARMOUR_WEAR_HITS_MIN)
    };
    let outcome = crate::equipment::sub_equip_wear(player, items, eff_life, natural);
    if outcome.broke {
        crate::equipment::recalculate_player(player, items, crate::inventory::source_local_day());
    }
    outcome
}

/// 吸血: a share of the damage done to a monster heals the attacker. Returns
/// whether it did.
pub(super) fn drain_life(player: &mut PlayerState, damage: i32, life_max: i32) -> bool {
    let share = player.perks.lifesteal_pct / 100.0;
    let healed = (f64::from(damage) * share).round() as i32;
    let missing = life_max.saturating_sub(player.life);
    if healed <= 0 || missing <= 0 || player.life <= 0 {
        return false;
    }
    player.life += healed.min(missing);
    true
}

pub(super) fn weapon_wear_events(
    player: &PlayerState,
    outcome: crate::equipment::WeaponWearOutcome,
) -> Vec<S2cMsg> {
    if !outcome.durability_changed {
        return Vec::new();
    }
    vec![S2cMsg::Inventory {
        inv: player.inventory.clone(),
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
        cloth_appearance: player.cloth_appearance,
        weapon_appearance: player.weapon_appearance,
    }]
}

