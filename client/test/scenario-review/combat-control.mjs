export function latestTypedCombatTarget(tracked, observed) {
  if (!observed || observed.id !== tracked?.id) return tracked;
  return observed;
}

export function exactTargetChaseDeadline(deadlineMs, graceGranted, graceMs = 30_000) {
  return graceGranted ? deadlineMs : deadlineMs + graceMs;
}

export function combatRouteTargetReady({
  primaryBasicReady,
  partnerBasicReady,
  primaryRangedReady,
  partnerRangedReady,
  sharedRangedTarget,
}) {
  return (primaryBasicReady && partnerBasicReady)
    || (primaryRangedReady && partnerRangedReady && sharedRangedTarget);
}

export function recoveryItemQuantity(render, itemName) {
  const bag = render?.inventory_state?.bag ?? render?.inventoryState?.bag ?? [];
  return bag
    .filter((item) => item.name === itemName)
    .reduce((total, item) => total + (item.quantity ?? 0), 0);
}

export function inventoryItemObjectiveReached(render, objective) {
  return objective?.kind === 'item'
    && typeof objective.target === 'string'
    && Number.isFinite(objective.progress)
    && recoveryItemQuantity(render, objective.target) >= objective.progress;
}

export function rangedSkillMayRepeat({ previousTargetId, previousTargetHp, target }) {
  return previousTargetId !== target?.id
    || !Number.isFinite(previousTargetHp)
    || !Number.isFinite(target?.hp)
    || target.hp < previousTargetHp;
}

// The original RecvSpcMagic (GameServer GameMain.cpp) drops every cast whose
// skill is not in the caster's m_QuickSkill bar, so a player first drags the
// skill onto F1–F10. Returns the slot to place `skillId` in (the first empty
// one, else F1), or null when the bar already holds it.
export function quickBarSlotForSkill(quickSkillIds, skillId) {
  const slots = Array.isArray(quickSkillIds) ? quickSkillIds : [];
  if (slots.includes(skillId)) return null;
  const empty = slots.findIndex((id) => !id);
  return empty >= 0 ? empty : 0;
}

// A typed cooldown always falls back. An optional opening (no
// requireCombatSkillCast) also falls back when the caster lacks the mana: a
// long run arrives with what its earlier fights left, and a player swings.
export function rangedSkillOpeningMayFallbackToBasicAttack(render, target, { required = false } = {}) {
  const outcome = render?.last_action;
  return actionKindCode(outcome) === 2
    && actionResultCode(outcome) === 2
    && (outcome?.reason === 'cooldown'
      || (!required && outcome?.reason === 'insufficient-resources'))
    && outcome?.target_id === target?.id;
}

// A fight that must open with a skill cast first sits (打坐, 2% of the
// maximum per second) when under half its mana, as a player would after a
// run of skill fights: the target mana to wait for, or null.
export function manaRestTarget(render, { fraction = 0.5 } = {}) {
  const mana = Number(render?.hud?.mana);
  const manaMax = Number(render?.hud?.mana_max);
  if (!Number.isFinite(mana) || !Number.isFinite(manaMax) || manaMax <= 0) return null;
  return mana < manaMax * fraction ? manaMax : null;
}

// The mana a combat skill waits for after a cast outcome: one above the
// mana it was refused at (insufficient-resources), 0 once a cast is
// accepted, unchanged for any other outcome.
export function skillManaFloorAfterCast(render, floor) {
  const outcome = render?.last_action;
  if (actionKindCode(outcome) !== 2) return floor;
  if (actionResultCode(outcome) === 1) return 0;
  if (actionResultCode(outcome) === 2 && outcome?.reason === 'insufficient-resources') {
    const mana = Number(render?.hud?.mana);
    return Number.isFinite(mana) ? mana + 1 : floor;
  }
  return floor;
}

export function canAttemptCombatRecovery(render, itemName) {
  return recoveryItemQuantity(render, itemName) > 0;
}

export function returnCityRecoveryRetryableReason(outcome) {
  // The original RecvUseItem owns one shared one-second timer and
  // SpcGotoReturnMap does not clear it. A medicine submitted immediately
  // after return-city revival can therefore be rejected until the next
  // source timer boundary. Do not hide any other typed rejection here.
  return actionKindCode(outcome) === 10
    && actionResultCode(outcome) === 2
    && outcome?.reason === 'item-cooldown';
}

export function returnCityReviveAcknowledged(render, beforeSeq) {
  return Number(render?.last_action_seq ?? 0) > beforeSeq
    && actionKindCode(render?.last_action) === 7
    && actionResultCode(render?.last_action) === 1
    && render?.player?.action !== '死亡';
}

export function navigationRecoveryStopIsUnsafe(lifeAfterEscape, lifeAfterStop) {
  return Number.isFinite(lifeAfterEscape)
    && Number.isFinite(lifeAfterStop)
    && lifeAfterStop < lifeAfterEscape;
}

/// Whether the last chat lines refuse 上坐骑/下坐骑 for a reason that passes
/// by itself: a speed effect in force, or less than a second since the last
/// time, which includes being knocked off by a hit.
export function mountToggleRefusedForNow(chat) {
  return (Array.isArray(chat) ? chat : []).slice(-3).some((line) =>
    /[加减]速时不能上|上下坐骑过于频繁|刚被打下坐骑/.test(String(line?.text ?? '')));
}

export function navigationDismountBlockedReason(beforeChat, afterChat) {
  const before = Array.isArray(beforeChat) ? beforeChat : [];
  const after = Array.isArray(afterChat) ? afterChat : [];
  const previousCount = before.filter((line) => line?.text === '不能在这里下坐骑').length;
  const currentCount = after.filter((line) => line?.text === '不能在这里下坐骑').length;
  return currentCount > previousCount ? '不能在这里下坐骑' : null;
}

export function observedDismountRetreatDeadline(
  from,
  destination,
  {
    minimumMs = 180_000,
    maximumMs = 600_000,
    conservativeUnitsPerSecond = 48,
    routeBufferMs = 60_000,
  } = {},
) {
  if (!Array.isArray(from) || from.length !== 2
    || !Array.isArray(destination) || destination.length !== 2
    || !from.every(Number.isFinite) || !destination.every(Number.isFinite)) {
    return minimumMs;
  }
  // Mounted source navigation can cross LOW_OBST cells, so a rejected
  // dismount may need to return to the last position where an authoritative
  // on-foot snapshot was observed.  That point can be on the far side of the
  // current map.  Size the deadline from the conservative Manhattan route
  // length instead of treating every verified retreat as a fixed 180s trip.
  const routeUnits = Math.abs(destination[0] - from[0])
    + Math.abs(destination[1] - from[1]);
  const travelMs = Math.ceil(
    (routeUnits / conservativeUnitsPerSecond) * 1_000 / 1_000,
  ) * 1_000;
  return Math.min(maximumMs, Math.max(minimumMs, travelMs + routeBufferMs));
}

export function dismountRetreatSegmentDecision({
  confirmed,
  safe,
  destination,
  stationary,
  previousProbeKey = null,
}) {
  const validPoint = Array.isArray(confirmed)
    && confirmed.length === 2
    && confirmed.every(Number.isFinite);
  const validSafe = Array.isArray(safe)
    && safe.length === 2
    && safe.every(Number.isFinite);
  const validDestination = Array.isArray(destination)
    && destination.length === 2
    && destination.every(Number.isFinite);
  if (!validPoint || !validSafe) {
    return { atSafe: false, shouldProbe: false, probeKey: null };
  }
  const atSafe = Math.abs(confirmed[0] - safe[0]) < 64
    && Math.abs(confirmed[1] - safe[1]) < 32;
  const probeKey = `${confirmed[0]}:${confirmed[1]}`;
  return {
    atSafe,
    shouldProbe: stationary === true
      && !atSafe
      && validDestination
      && probeKey !== previousProbeKey,
    probeKey,
  };
}

export function partnerShouldDisengageAtStopHp({
  partnerAvailable,
  partnerDisengaged,
  partnerReturnDeferred,
  targetHp,
  partnerStopHp = 45,
}) {
  return partnerAvailable === true
    && partnerDisengaged === false
    && partnerReturnDeferred === false
    && Number.isFinite(targetHp)
    && targetHp > 0
    && targetHp <= partnerStopHp;
}

export function rejectedAttackNeedsChase(render, target) {
  const outcome = render?.last_action;
  return actionKindCode(outcome) === 1
    && outcome?.target_id === target?.id
    && actionResultCode(outcome) === 2
    && outcome?.reason === 'out-of-range';
}

export function rejectedAttackNeedsObstacleRoute(render, target) {
  const outcome = render?.last_action;
  return actionKindCode(outcome) === 1
    && outcome?.target_id === target?.id
    && actionResultCode(outcome) === 2
    && outcome?.reason === 'blocked-path';
}

export function typedAttackTargetsEntity(render, target) {
  return actionKindCode(render?.last_action) === 1
    && render.last_action.target_id === target?.id;
}

export function combatResumeAcknowledged(render, target, beforeSeq, commandValue) {
  const attackAcknowledged = Number(render?.last_action_seq ?? 0) > beforeSeq
    && actionKindCode(render?.last_action) === 1
    && render.last_action.target_id === target?.id;
  if (attackAcknowledged) return true;
  const destination = render?.player?.last_navigation_request
    ?? render?.player?.route_destination;
  const routeStarted = render?.player?.moving === true
    || render?.player?.run_active === true
    || render?.player?.path_waiting === true
    || Number(render?.player?.waypoints_remaining ?? 0) > 0
    || render?.player?.server_motion != null;
  const walk = /^walk\s+(\d+)\s+(\d+)$/.exec(String(commandValue));
  if (walk) {
    const expected = [Number(walk[1]), Number(walk[2])];
    const targetsRequestedPosition = Array.isArray(destination)
      && destination.length === 2
      && destination[0] === expected[0]
      && destination[1] === expected[1];
    const confirmed = render?.player?.confirmed;
    const alreadyArrived = Array.isArray(confirmed)
      && confirmed.length === 2
      && Math.abs(confirmed[0] - expected[0]) < 64
      && Math.abs(confirmed[1] - expected[1]) < 32;
    return targetsRequestedPosition && (routeStarted || alreadyArrived);
  }
  if (!String(commandValue).startsWith('clickid ')) return false;

  // The production entity-click adapter does not emit AttackNow while the
  // actor is outside the source action rectangle.  Its authoritative result
  // is a run whose requested destination is the selected entity's current
  // typed position; the attack acknowledgement follows only after arrival.
  const observedTarget = (render?.entities ?? [])
    .find((entity) => entity.id === target?.id);
  // Population actors can move between the selected click and the resulting
  // authoritative chase route. The typed id is the correlation authority;
  // accept the server route only when it follows that same actor's latest
  // visible coordinates, never an unrelated destination.
  const chaseTarget = observedTarget ?? target;
  const targetsCurrentPosition = Array.isArray(destination)
    && destination.length === 2
    && destination[0] === chaseTarget?.world_x
    && destination[1] === chaseTarget?.world_y;
  return targetsCurrentPosition && routeStarted;
}

export function combatActorIsStationary(render) {
  return render?.player?.server_motion == null
    && render?.player?.moving === false
    && render?.player?.run_active === false
    && render?.player?.path_waiting === false
    && Number(render?.player?.waypoints_remaining ?? 0) === 0;
}

export function inSourceBasicAttackApproachRange(render, target) {
  const confirmed = render?.player?.confirmed;
  return Array.isArray(confirmed)
    && confirmed.length === 2
    && Number.isFinite(target?.world_x)
    && Number.isFinite(target?.world_y)
    && Math.abs(target.world_x - confirmed[0]) < 64
    && Math.abs(target.world_y - confirmed[1]) < 32;
}

// Selected client KmMagic target acquisition uses an inclusive 400x300
// source-coordinate rectangle.  A learned ranged skill can therefore open an
// encounter safely before click-to-attack enters the much smaller 64x32 basic
// attack rectangle.
export function inSourceMagicTargetRange(render, target) {
  const [confirmedX, confirmedY] = render?.player?.confirmed ?? [];
  const playerX = render?.camera?.player_x ?? confirmedX;
  const playerY = render?.camera?.player_y ?? confirmedY;
  return Number.isFinite(playerX)
    && Number.isFinite(playerY)
    && Number.isFinite(target?.world_x)
    && Number.isFinite(target?.world_y)
    && Math.abs(target.world_x - playerX) <= 400
    && Math.abs(target.world_y - playerY) <= 300;
}

export function rangedOpeningApproachDestination(render, target) {
  if (inSourceMagicTargetRange(render, target)
    || !Number.isFinite(target?.world_x)
    || !Number.isFinite(target?.world_y)) return null;
  // Route to the centre of the target's authoritative source cell. This
  // keeps a ranged opening free of an accidental click-to-basic-attack while
  // production pathfinding chooses a legal on-foot route after a mounted
  // LOW_OBST crossing had to retreat to a dismountable segment.
  return {
    x: Math.floor(target.world_x / 64) * 64 + 32,
    y: Math.floor(target.world_y / 32) * 32 + 16,
  };
}

export function inSourceEntityClickRange(render, target) {
  const [confirmedX, confirmedY] = render?.player?.confirmed ?? [];
  const playerX = render?.camera?.player_x ?? confirmedX;
  const playerY = render?.camera?.player_y ?? confirmedY;
  return Number.isFinite(playerX)
    && Number.isFinite(playerY)
    && Number.isFinite(target?.world_x)
    && Number.isFinite(target?.world_y)
    && Math.abs(target.world_x - playerX) <= 400
    && Math.abs(target.world_y - playerY) <= 300;
}

export function sourceAttackBoundaryApproachDestination(render, target) {
  const confirmed = render?.player?.confirmed;
  if (!Array.isArray(confirmed)
    || confirmed.length !== 2
    || !Number.isFinite(target?.world_x)
    || !Number.isFinite(target?.world_y)) return null;
  const deltaX = target.world_x - confirmed[0];
  const deltaY = target.world_y - confirmed[1];
  // The source attack box is strict (<64, <32), while entity-click approach
  // can settle on its inclusive edge.  Only repair that exact fringe; a
  // genuinely distant target must continue through production click-to-chase.
  if ((Math.abs(deltaX) >= 64 || Math.abs(deltaY) >= 32)
    && Math.abs(deltaX) <= 64
    && Math.abs(deltaY) <= 32) {
    return {
      x: Math.round((confirmed[0] + target.world_x) / 2),
      y: Math.round((confirmed[1] + target.world_y) / 2),
    };
  }
  return null;
}

export function combatResumeCommand(render, target) {
  // Both endpoints can be on passable cells while the direct source melee
  // segment crosses a wall corner. A repeated AttackNow/clickid can never
  // change that geometry, so let the production pathfinder route all the way
  // to the same typed actor before retrying the physical hit.
  if (rejectedAttackNeedsObstacleRoute(render, target)
    && Number.isFinite(target?.world_x)
    && Number.isFinite(target?.world_y)) {
    const routePoint = [
      Math.floor(target.world_x / 64) * 64 + 32,
      Math.floor(target.world_y / 32) * 32 + 16,
    ];
    const destination = render?.player?.last_navigation_request
      ?? render?.player?.route_destination;
    const routedToTarget = Array.isArray(destination)
      && destination.length === 2
      && destination[0] === routePoint[0]
      && destination[1] === routePoint[1];
    // Production navigation can legitimately stop at the nearest passable
    // point. Route to the centre of the target's authoritative 64x32 cell so
    // the ordinary walk command cannot short-circuit merely because the
    // actor is already inside attack range on the opposite side of a corner.
    // Retry only after that route settles inside the original attack box.
    if (routedToTarget
      && combatActorIsStationary(render)
      && inSourceBasicAttackApproachRange(render, target)) {
      return `attacknow ${target.id}`;
    }
    return `walk ${routePoint[0]} ${routePoint[1]}`;
  }
  if (inSourceBasicAttackApproachRange(render, target)) return `attacknow ${target.id}`;
  const targetVisible = (render?.entities ?? [])
    .some((entity) => entity.id === target.id);
  // The selected client's entity-click adapter only acquires actors inside
  // its inclusive 400x300 rectangle. A visible actor outside that rectangle
  // must first receive an ordinary production walk, otherwise click retries
  // are correctly ignored forever without creating a chase route.
  if ((!targetVisible || !inSourceEntityClickRange(render, target))
    && Number.isFinite(target.world_x)
    && Number.isFinite(target.world_y)) {
    return `walk ${target.world_x} ${target.world_y}`;
  }
  if (rejectedAttackNeedsChase(render, target)) {
    const boundaryApproach = sourceAttackBoundaryApproachDestination(render, target);
    return boundaryApproach
      ? `walk ${boundaryApproach.x} ${boundaryApproach.y}`
      : `clickid ${target.id}`;
  }
  return `clickid ${target.id}`;
}

export function partyCombatRetreatDestination(target, contributionOrigin) {
  if (!Array.isArray(contributionOrigin) || contributionOrigin.length !== 2) return null;
  if (!Number.isFinite(target?.world_x) || !Number.isFinite(target?.world_y)) return null;
  const [x, y] = contributionOrigin;
  if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
  // A contribution that began beside the same actor has no audited escape
  // route.  A remote click-to-chase does: its pre-chase authoritative point
  // was already reached by production navigation, and is comfortably beyond
  // the original 128x64 action rectangle.
  if (Math.abs(target.world_x - x) < 256 && Math.abs(target.world_y - y) < 128) return null;
  return { x, y };
}

export function partyCombatOwnerDeathRetreatDestination({
  target,
  contributionOrigin,
  routePoints,
  partnerConfirmed,
}) {
  const contributionRetreat = partyCombatRetreatDestination(
    target,
    contributionOrigin,
  );
  if (contributionRetreat) {
    return { ...contributionRetreat, source: 'contribution-origin' };
  }
  if (!Array.isArray(partnerConfirmed) || partnerConfirmed.length !== 2) return null;
  const [partnerX, partnerY] = partnerConfirmed;
  if (!Number.isFinite(partnerX) || !Number.isFinite(partnerY)) return null;
  const candidates = (routePoints ?? [])
    .filter((point) => Number.isFinite(point?.x) && Number.isFinite(point?.y))
    .filter((point) => point.targetId !== target?.id)
    // The original loss rectangle is inclusive 400 by 200. Keep an explicit
    // 112 by 56 margin so a moving population actor cannot immediately pull
    // the waiting teammate back into its retaliation ledger.
    .filter((point) => Math.abs(point.x - target.world_x) > 512
      || Math.abs(point.y - target.world_y) > 256)
    .sort((left, right) => {
      const leftDistance = Math.hypot(left.x - partnerX, left.y - partnerY);
      const rightDistance = Math.hypot(right.x - partnerX, right.y - partnerY);
      return leftDistance - rightDistance
        || left.x - right.x
        || left.y - right.y
        || String(left.targetId ?? '').localeCompare(String(right.targetId ?? ''));
    });
  const selected = candidates[0];
  return selected == null ? null : {
    x: selected.x,
    y: selected.y,
    source: 'population-route',
    targetId: selected.targetId ?? null,
  };
}

export function partyCombatShouldPauseForOwnerDeath({
  partnerLife,
  partnerDisengaged,
  partnerRetiredFromCombat,
}) {
  return Number.isFinite(partnerLife)
    && partnerLife > 0
    && partnerDisengaged !== true
    && partnerRetiredFromCombat !== true;
}

export function partyCombatShouldResumeAfterOwnerReturn({
  partnerLife,
  partnerRetiredFromCombat,
  partnerReturnDeferred,
  pausedForOwnerReturn,
  targetChanged,
  targetHp,
  partnerStopHp,
}) {
  return Number.isFinite(partnerLife)
    && partnerLife > 0
    && partnerRetiredFromCombat !== true
    && partnerReturnDeferred !== true
    && (pausedForOwnerReturn === true || targetChanged === true)
    && Number.isFinite(targetHp)
    && targetHp > partnerStopHp;
}

export function partyCombatShouldDeferPartnerDeathReturn({
  primaryLife,
  targetHp,
  partnerRetiredFromCombat,
}) {
  // The task owner is already driving the authoritative target. Walking the
  // support character back synchronously advances the shared controlled clock
  // without observing the owner, so a dense population route can repeatedly
  // kill the support character and starve the actual objective fight. Revive
  // the real second client at its source return point, keep the typed target
  // owned by the primary, and reunite the party after this actor resolves.
  return Number.isFinite(primaryLife)
    && primaryLife > 0
    && Number.isFinite(targetHp)
    && targetHp > 0
    && partnerRetiredFromCombat !== true;
}

export function partyRouteShouldDeferPartnerCrossMapReturn({
  expectedMap,
  primaryMap,
  partnerMap,
  primaryLife,
}) {
  return typeof expectedMap === 'string'
    && expectedMap.length > 0
    && primaryMap === expectedMap
    && partnerMap !== expectedMap
    && Number.isFinite(primaryLife)
    && primaryLife > 0;
}

export function partyCombatShouldAbandonTargetAfterOwnerDeaths({
  targetId,
  partnerReturnDeferredTargetId,
  ownerDeathCount,
  maxOwnerDeathsPerTarget = 2,
}) {
  return typeof targetId === 'string'
    && targetId.length > 0
    && partnerReturnDeferredTargetId === targetId
    && Number.isInteger(ownerDeathCount)
    && ownerDeathCount >= maxOwnerDeathsPerTarget;
}

function workflowCombatSkill(profession) {
  if (profession === '儒家') return '儒家/火系/014';
  if (profession === '道家') return '道家/剑术/001';
  return null;
}

export function mainStoryPartyCombatPolicy(
  scriptedSpawn,
  {
    primaryProfession = '道家',
    partnerProfession = '儒家',
  } = {},
) {
  return {
    // Kill and drop progress belongs to the task owner, and a high-level
    // support skill can defeat a target from well above any useful stop-HP
    // threshold. Keep the second authenticated character in the route/party
    // proof, but let the task-owning primary perform objective combat alone.
    // Profession combat coverage uses its separately owned objective fixture.
    partnerMayAttack: false,
    // A source-scripted objective is an owned encounter, not an ordinary
    // population pull.  Do not begin it while even one unrelated population
    // actor is still carrying aggro: the scripted actors already form their
    // own encounter and unrelated retaliation stacks outside that contract.
    // Ordinary population combat keeps the existing one-add tolerance because
    // both authenticated party members participate there.
    maxNearbyThreats: scriptedSpawn == null ? 1 : 0,
    combatSkillId: workflowCombatSkill(primaryProfession),
    requireCombatSkillCast: true,
    combatSkillCycleMs: 3_000,
    partnerCombatSkillId: workflowCombatSkill(partnerProfession),
    partnerCombatSkillCycleMs: 7_000,
    partnerWaitForPrimaryDamage: true,
    // The durable partner uses its level-20 growth points as a body-based
    // support build. Enter recovery before a population enemy can land a
    // second large hit,
    // and re-evaluate after each source one-second medicine cadence instead
    // of remaining in a multi-item window while the enemy keeps attacking.
    partnerRecoveryTriggerLife: 800,
    partnerRecoveryAmount: 0,
    partnerRecoveryIntervalMs: 1_000,
    partnerRecoveryMaxUsesPerWindow: 1,
    partnerMinimumAttackWindowMs: 500,
    // Keep the second real character in the fight through ordinary medicine
    // and death-return recovery. The controller still disengages below
    // partnerStopHp so the task owner delivers the drop-owning final hit.
    partnerWithdrawAfterObservedDamage: false,
    partnerMinimumContributionWindowMs: 500,
    // 三昧真火 is intentionally much stronger than a basic attack. Withdraw
    // with a wide margin so an already accepted projectile cannot steal the
    // task owner's final hit.
    partnerStopHp: 700,
  };
}
import { actionKindCode, actionResultCode } from './action-correlation.mjs';
