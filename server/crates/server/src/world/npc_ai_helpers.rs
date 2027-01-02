use super::*;

/// `GmRandom(1, m_MagicNum)` selects key `法术文件N` (GameMain.cpp:19094).
/// `magic_files[N - 1]` holds that key; an absent/empty key yields the empty
/// file the source still casts (its hurt then carries no skill effect).
pub(crate) fn source_npc_magic_file(template: &NpcTemplate, rng: &mut impl Rng) -> String {
    let number = rng.gen_range(1..=usize::from(template.magic_count.max(1)));
    template
        .magic_files
        .get(number - 1)
        .cloned()
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
pub(super) struct NpcPlayerSnapshot {
    pub(super) name: String,
    pub(super) map: String,
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) direction: u8,
    pub(super) basic_attack_target: String,
    pub(super) life: i32,
    pub(super) life_max: i32,
    pub(super) dead: bool,
    pub(super) hidden: bool,
}

#[derive(Debug, Clone)]
pub(super) struct OwnedTargetSnapshot {
    pub(super) id: String,
    pub(super) entity_kind: EntityKind,
    pub(super) player_name: String,
    pub(super) source_action: u8,
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) hp: i32,
    pub(super) state: EntityState,
    pub(super) target_player: String,
    pub(super) target_kind: NpcTargetKind,
}

#[derive(Debug, Clone)]
pub(super) struct NpcAggroTargetSnapshot {
    pub(super) entity_id: String,
    pub(super) owner_name: String,
    pub(super) map: String,
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) life: i32,
    pub(super) life_max: i32,
    pub(super) target_kind: NpcTargetKind,
}

/// Advance one Windows one-second NPC movement slice (25 × 40 ms frames).
///
/// `flying` is the NPC `.chr` flag, not player mount state. Both select the
/// same alternate path grid: `LOW_OBST` becomes traversable while `MAP_OBST`
/// remains blocked. A source-spawned actor may leave its occupied blocked
/// origin toward the next passable path cell. Segment validation still rejects
/// every subsequent blocked cell; player movement has no origin exception.
#[cfg(test)]
pub(crate) fn advance_npc_navigation(
    actor: &mut NpcNavigationState,
    map_name: &str,
    destination_x: u16,
    destination_y: u16,
    passability: &PassabilityMap,
) {
    if !matches!(
        actor.entity_kind,
        EntityKind::Enemy | EntityKind::Pet | EntityKind::Summon
    ) || actor.speed == 0
    {
        actor.state = EntityState::Stand;
        return;
    }
    let Some(mut route) =
        NpcNavigationRoute::start(actor, map_name, (destination_x, destination_y), passability)
    else {
        return;
    };
    for _ in 0..25 {
        if route.advance_frame(actor, map_name, passability) != NavigationFrame::Moved {
            break;
        }
    }
}

pub(super) fn chase_npc_to_position(
    npc: &mut NpcInstance,
    map_name: &str,
    target_x: u16,
    target_y: u16,
    offset_x: i32,
    offset_y: i32,
    active_motion: Option<&mut npc_navigation::NpcMotion>,
) -> Option<RouteWish> {
    if npc.effects.timers[crate::effects::TIMER_FIXUP] > 0
        || npc.effects.timers[crate::effects::TIMER_FAINT] > 0
        || npc.template.speed == 0
    {
        npc.state = EntityState::Stand;
        return None;
    }
    let destination_x = (i32::from(target_x) + offset_x).clamp(0, i32::from(u16::MAX)) as u16;
    let destination_y = (i32::from(target_y) + offset_y).clamp(0, i32::from(u16::MAX)) as u16;
    if active_motion
        .is_some_and(|motion| motion.retarget(npc, map_name, (destination_x, destination_y)))
    {
        return Some(RouteWish::turn(&npc.id));
    }
    RouteWish::start(npc, (destination_x, destination_y))
}

pub(super) fn active_npc_chase_offset(npc: &NpcInstance, rng: &mut impl Rng) -> (i32, i32) {
    // The process-local preview still travels through ordinary source AI and
    // navigation, but its destination is fixed to the equipped pet. Random
    // source scatter can select an obstacle-backed fallback endpoint and make
    // a deterministic atlas E2E observe only the following Stand projection.
    if npc.spawn_id == "npc-spawn/debug-preview/actor" {
        (0, 0)
    } else {
        (rng.gen_range(-64_i32..=64), rng.gen_range(-32_i32..=32))
    }
}

pub(super) fn source_owned_warp_destination(
    map_name: &str,
    owner_x: u16,
    owner_y: u16,
    owner_direction: u8,
    passability: &PassabilityMap,
) -> Option<(u16, u16)> {
    let offsets = [
        (64, 0),
        (64, 32),
        (0, 32),
        (-64, 23),
        (-64, 0),
        (-64, 32),
        (0, -32),
        (-64, -32),
    ];
    let (offset_x, offset_y) = offsets[usize::from(owner_direction & 7)];
    let raw_x = i32::from(owner_x) + offset_x;
    let raw_y = i32::from(owner_y) + offset_y;
    let x = ((raw_x - raw_x % 64) + 32).clamp(0, i32::from(u16::MAX)) as u16;
    let y = ((raw_y - raw_y % 32) + 16).clamp(0, i32::from(u16::MAX)) as u16;
    if passability.is_passable(map_name, x, y, false) {
        return Some((x, y));
    }

    passability
        .nearest_passable_point(map_name, x, y, false)
        .filter(|(fallback_x, fallback_y)| {
            fallback_x.abs_diff(x) <= SOURCE_OWNED_WARP_FALLBACK_X
                && fallback_y.abs_diff(y) <= SOURCE_OWNED_WARP_FALLBACK_Y
        })
}

pub(super) fn npc_attack_action(
    npc: &NpcInstance,
    target: &NpcAggroTargetSnapshot,
    attack_kind: NpcAttackKind,
    ability: &str,
) -> S2cMsg {
    S2cMsg::ActionResult {
        kind: match attack_kind {
            NpcAttackKind::Physical => ActionKind::BasicAttack,
            NpcAttackKind::Magic => ActionKind::Skill,
        },
        result: ActionResultKind::Accepted,
        actor_id: npc.id.clone(),
        target_id: target.entity_id.clone(),
        ability: ability.to_string(),
        actor_x: npc.x,
        actor_y: npc.y,
        target_x: target.x,
        target_y: target.y,
        direction: npc.direction,
        damage: 0,
        target_life: target.life,
        target_life_max: target.life_max,
        critical: false,
        item_name: String::new(),
        quantity: 0,
        map_id: target.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    }
}

/// An NPC auto-attack hit from the aggro tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcAttackKind {
    Physical,
    Magic,
}

#[derive(Debug, Clone)]
pub struct NpcAggroHit {
    pub map_id: String,
    pub npc_id: String,
    pub npc_name: String,
    /// The source owner name retained in `KsNpc::m_SpcName`.
    pub target_player: String,
    /// `KsNpc::m_AppeAct`: player, pet, or summon slot under that owner.
    pub target_kind: NpcTargetKind,
    /// Stable runtime ID captured when the attack animation begins.
    pub target_entity_id: String,
    pub attack_kind: NpcAttackKind,
    pub ability: String,
    /// Target coordinates captured when the attack animation begins. The
    /// source delayed-hurt list tests displacement from this origin at impact.
    pub target_origin_x: u16,
    pub target_origin_y: u16,
}

#[derive(Debug, Clone)]
pub(crate) struct OwnedPetHitPlan {
    pub(super) hit: NpcAggroHit,
    pub(super) attacker: NpcInstance,
    pub(super) target_before: NpcInstance,
    pub(super) resolved: crate::combat::ResolvedNpcPlayerHit,
    pub(super) target_life_after: i32,
}

impl OwnedPetHitPlan {
    pub(crate) fn target_life_before(&self) -> i32 {
        self.target_before.hp
    }

    pub(crate) fn target_life_after(&self) -> i32 {
        self.target_life_after
    }
}

#[derive(Debug, Clone)]
pub(super) struct PendingNpcHit {
    pub(super) remaining_ticks: u8,
    pub(super) hit: NpcAggroHit,
}

/// A private, durable combat reward queued to the owning authenticated
/// session. Multi-player settlement never mutates another session's
/// connection-local player copy directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatReward {
    pub target_player: String,
    pub map_id: String,
    pub npc_name: String,
    /// 0 ordinary, 1 blue elite, 2 red elite, 3 and more a boss.
    pub npc_class: u8,
    /// Fight EXP of each source `AddSpcFightExp` call, before player
    /// double/triple flags. The source derives pet EXP per call from this
    /// local value before applying the owner's character EXP flags.
    pub pet_exp_calls: Vec<i64>,
    pub exp: i64,
    pub numen: i32,
    /// Source partner favor awarded inside the maximum-contributor block.
    pub favor: i32,
    pub honor: i32,
    pub kill_credit: bool,
    /// True only for a contributor tied at the source maximum-damage value.
    /// Equipment 摄取 applies to that owner after death-script operations.
    pub fetch_on_kill: bool,
    /// Typed effects produced by a source NPC death script. The recipient's
    /// authenticated session applies and persists these with the base reward.
    pub script_operations: Vec<crate::death_scripts::SourcePlayerOperation>,
    pub script_messages: Vec<crate::death_scripts::ScriptLine>,
    /// World Boss / Mount Boss `ItemSlot` drops delivered to a non-actor online winner.
    pub boss_items: Vec<xlqy3_shared::models::ItemSlot>,
    /// Empty for standard NPC reward text; populated by PvP settlement.
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct PvpHit {
    pub target_player: String,
    pub attacker_name: String,
    /// Runtime actor identity. Direct attacks use the player entity; an owned
    /// summon uses its stable owner-qualified transient ID while all PK,
    /// punishment, and reward accounting still belongs to `attacker_name`.
    pub attacker_entity_id: String,
    pub map_id: String,
    pub action_kind: ActionKind,
    pub ability: String,
    pub attacker_x: u16,
    pub attacker_y: u16,
    pub direction: u8,
    pub damage: i32,
    pub shield_remaining: i32,
    pub critical: bool,
    pub is_miss: bool,
    pub element: WuXing,
    pub source: PvpHitSource,
}

/// Which source path produced a player-on-player hit.
#[derive(Debug, Clone)]
pub enum PvpHitSource {
    /// The attacking player's own basic attack (`RecvSpcBeAttack` TYPE_MPC).
    Basic,
    /// The attacker's pet or summon physical hit (TYPE_PET / TYPE_SMN);
    /// `attacker_entity_id` names the owned actor.
    Owned,
    /// A queued `SpcPkMpc` hurt resolved like `DelSpcHurt`. The victim applies
    /// the skill's state effects (`SetSpcStateEffect`) with this level.
    Skill {
        skill_id: String,
        level: Box<crate::skills::SkillLevel>,
        learned_level: u8,
    },
    /// `EFFECT_REBOUND_ATTACK/MAGIC` damage sent back to the original
    /// attacker through `SpcBeAttackByMpc`. A rebound never rebounds again.
    Rebound,
}

/// Private owner-session request produced by the authoritative version of the
/// selected client's shared pet/summon AI. The session revalidates the owned
/// slot and target, settles rewards through the ordinary NPC death
/// transaction, and only then releases the public hit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedSummonAttack {
    pub owner_name: String,
    pub map_id: String,
    pub summon_id: String,
    pub target_id: String,
    pub target_kind: EntityKind,
    /// Populated for a player target so the world can route the source-owned
    /// attack to that character's authenticated victim session.
    pub target_player: String,
}

/// Post-caster-commit delivery for a non-offensive skill aimed at another
/// authenticated player. The recipient session owns its durable state and
/// revalidates the selected level and target state before applying it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSkillEffect {
    pub target_player: String,
    pub caster_name: String,
    pub map_id: String,
    pub skill_id: String,
    pub learned_level: u8,
}

#[derive(Debug, Clone)]
pub enum CombatSessionEvent {
    Reward(CombatReward),
    PlayerHit(PvpHit),
    OwnedSummonAttack(OwnedSummonAttack),
    PlayerSkillEffect(PlayerSkillEffect),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PvpKillCredit {
    pub killer: String,
    pub victim: String,
    pub map_id: String,
    /// Criminal points to add (source `AddSpcHonor(Mpc, 1)`).
    pub honor: i32,
}
