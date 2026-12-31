import assert from 'node:assert/strict';
import test from 'node:test';

import {
  canAttemptCombatRecovery,
  combatActorIsStationary,
  combatRouteTargetReady,
  combatResumeCommand,
  exactTargetChaseDeadline,
  returnCityRecoveryRetryableReason,
  returnCityReviveAcknowledged,
  combatResumeAcknowledged,
  inSourceBasicAttackApproachRange,
  inSourceEntityClickRange,
  inSourceMagicTargetRange,
  inventoryItemObjectiveReached,
  latestTypedCombatTarget,
  mainStoryPartyCombatPolicy,
  navigationRecoveryStopIsUnsafe,
  mountToggleRefusedForNow,
  navigationDismountBlockedReason,
  dismountRetreatSegmentDecision,
  observedDismountRetreatDeadline,
  partnerShouldDisengageAtStopHp,
  partyCombatOwnerDeathRetreatDestination,
  partyCombatRetreatDestination,
  partyCombatShouldAbandonTargetAfterOwnerDeaths,
  partyCombatShouldDeferPartnerDeathReturn,
  partyCombatShouldPauseForOwnerDeath,
  partyCombatShouldResumeAfterOwnerReturn,
  partyRouteShouldDeferPartnerCrossMapReturn,
  manaRestTarget,
  skillManaFloorAfterCast,
  rangedOpeningApproachDestination,
  rangedSkillOpeningMayFallbackToBasicAttack,
  rangedSkillMayRepeat,
  rejectedAttackNeedsChase,
  rejectedAttackNeedsObstacleRoute,
  recoveryItemQuantity,
  sourceAttackBoundaryApproachDestination,
  typedAttackTargetsEntity,
  quickBarSlotForSkill,
} from './combat-control.mjs';

test('partner stop-hp policy is inert when the scenario has no partner browser', () => {
  // Arrange
  const singlePlayerSample = {
    partnerAvailable: false,
    partnerDisengaged: false,
    partnerReturnDeferred: false,
    targetHp: 40,
    partnerStopHp: 45,
  };

  // Act
  const shouldDisengage = partnerShouldDisengageAtStopHp(singlePlayerSample);

  // Assert
  assert.equal(shouldDisengage, false);
});

test('partner stop-hp policy withdraws only an active non-deferred partner', () => {
  // Arrange
  const activePartnerSample = {
    partnerAvailable: true,
    partnerDisengaged: false,
    partnerReturnDeferred: false,
    targetHp: 40,
    partnerStopHp: 45,
  };

  // Act
  const active = partnerShouldDisengageAtStopHp(activePartnerSample);
  const alreadyDisengaged = partnerShouldDisengageAtStopHp({
    ...activePartnerSample,
    partnerDisengaged: true,
  });
  const deferred = partnerShouldDisengageAtStopHp({
    ...activePartnerSample,
    partnerReturnDeferred: true,
  });

  // Assert
  assert.equal(active, true);
  assert.equal(alreadyDisengaged, false);
  assert.equal(deferred, false);
});

test('observed dismount retreat deadline covers a verified far-side map route', () => {
  assert.equal(observedDismountRetreatDeadline([9_504, 13_552], [27_488, 9_456]), 520_000);
  assert.equal(observedDismountRetreatDeadline([9_504, 13_552], [9_600, 13_600]), 180_000);
  assert.equal(observedDismountRetreatDeadline(null, [9_600, 13_600]), 180_000);
  assert.equal(observedDismountRetreatDeadline([0, 0], [100_000, 100_000]), 600_000);
});

test('a stationary retreat segment probes a nearer authoritative dismount point once', () => {
  // Arrange
  const segment = {
    confirmed: [9_504, 9_264],
    safe: [21_792, 1_936],
    destination: [21_792, 1_936],
    stationary: true,
  };

  // Act
  const first = dismountRetreatSegmentDecision(segment);
  const duplicate = dismountRetreatSegmentDecision({
    ...segment,
    previousProbeKey: first.probeKey,
  });

  // Assert
  assert.deepEqual(first, {
    atSafe: false,
    shouldProbe: true,
    probeKey: '9504:9264',
  });
  assert.equal(duplicate.shouldProbe, false);
});

test('a moving retreat or the verified safe destination does not trigger a segment probe', () => {
  // Arrange
  const base = {
    safe: [21_792, 1_936],
    destination: [21_792, 1_936],
  };

  // Act
  const moving = dismountRetreatSegmentDecision({
    ...base,
    confirmed: [13_920, 5_872],
    stationary: false,
  });
  const arrived = dismountRetreatSegmentDecision({
    ...base,
    confirmed: [21_792, 1_936],
    stationary: true,
  });

  // Assert
  assert.equal(moving.shouldProbe, false);
  assert.deepEqual(arrived, {
    atSafe: true,
    shouldProbe: false,
    probeKey: '21792:1936',
  });
});

test('a terminal exact-target chase receives one bounded route grace window', () => {
  assert.equal(exactTargetChaseDeadline(60_000, false), 90_000);
  assert.equal(exactTargetChaseDeadline(90_000, true), 90_000);
  assert.equal(exactTargetChaseDeadline(60_000, false, 12_000), 72_000);
});

test('a population route hands off to combat inside either original attack range', () => {
  assert.equal(combatRouteTargetReady({
    primaryBasicReady: true,
    partnerBasicReady: true,
    primaryRangedReady: false,
    partnerRangedReady: false,
    sharedRangedTarget: false,
  }), true);
  assert.equal(combatRouteTargetReady({
    primaryBasicReady: false,
    partnerBasicReady: false,
    primaryRangedReady: true,
    partnerRangedReady: true,
    sharedRangedTarget: true,
  }), true, 'the task owner may establish its typed claim before pet auto-combat');
  assert.equal(combatRouteTargetReady({
    primaryBasicReady: false,
    partnerBasicReady: false,
    primaryRangedReady: true,
    partnerRangedReady: true,
    sharedRangedTarget: false,
  }), false, 'two clients cannot hand off against different ranged targets');
});

test('craft dependencies complete from authoritative bag quantity without a task objective', () => {
  const render = {
    tasks: [{
      title: '魔种初踪',
      objectives: [{ kind: 'item', target: '香皂', progress: 0, required: 1 }],
    }],
    inventory_state: {
      bag: [
        { name: '香樟树叶', quantity: 4 },
        { name: '香樟树叶', quantity: 6 },
      ],
    },
  };
  const dependency = { kind: 'item', target: '香樟树叶', progress: 10 };
  assert.equal(inventoryItemObjectiveReached(render, dependency), true);
  assert.equal(inventoryItemObjectiveReached(render, { ...dependency, progress: 11 }), false);
  assert.equal(inventoryItemObjectiveReached(render, {
    kind: 'kill', target: '香樟树叶', progress: 10,
  }), false);
});

test('retained evidence frames expose the same authoritative bag quantity as live renders', () => {
  // Arrange
  const liveRender = {
    inventory_state: { bag: [{ name: '缘启之戒', quantity: 1 }] },
  };
  const retainedFrame = {
    inventoryState: { bag: [{ name: '缘启之戒', quantity: 1 }] },
  };

  // Act
  const liveQuantity = recoveryItemQuantity(liveRender, '缘启之戒');
  const retainedQuantity = recoveryItemQuantity(retainedFrame, '缘启之戒');

  // Assert
  assert.equal(liveQuantity, 1);
  assert.equal(retainedQuantity, liveQuantity);
});

test('an accepted ranged skill cannot starve basic-attack liveness without damaging its target', () => {
  const target = { id: 'enemy/flower', hp: 128 };
  assert.equal(rangedSkillMayRepeat({
    previousTargetId: target.id,
    previousTargetHp: 128,
    target,
  }), false, 'same accepted skill and unchanged hp must yield to the basic attack retry');
  assert.equal(rangedSkillMayRepeat({
    previousTargetId: target.id,
    previousTargetHp: 128,
    target: { ...target, hp: 96 },
  }), true, 'observed authoritative damage permits the next skill cycle');
  assert.equal(rangedSkillMayRepeat({
    previousTargetId: target.id,
    previousTargetHp: 128,
    target: { id: 'enemy/next-flower', hp: 128 },
  }), true, 'a newly selected typed entity starts its own skill cycle');
});

test('a sequential objective target falls back only from its typed ranged-skill cooldown', () => {
  const target = { id: 'enemy/toad' };
  assert.equal(rangedSkillOpeningMayFallbackToBasicAttack({
    last_action: {
      kind: 2,
      result: 2,
      reason: 'cooldown',
      target_id: target.id,
    },
  }, target), true);
  assert.equal(rangedSkillOpeningMayFallbackToBasicAttack({
    last_action: {
      kind: 2,
      result: 2,
      reason: 'invalid-target',
      target_id: target.id,
    },
  }, target), false, 'an identity failure must remain fatal');
  assert.equal(rangedSkillOpeningMayFallbackToBasicAttack({
    last_action: {
      kind: 2,
      result: 2,
      reason: 'cooldown',
      target_id: 'enemy/other',
    },
  }, target), false, 'a stale cooldown for another actor cannot authorize fallback');
  assert.equal(rangedSkillOpeningMayFallbackToBasicAttack({
    last_action: {
      kind: 1,
      result: 2,
      reason: 'cooldown',
      target_id: target.id,
    },
  }, target), false, 'only a typed skill action can authorize fallback');
});

test('combat completion waits for every production navigation state to settle', () => {
  const settled = {
    player: {
      server_motion: null,
      moving: false,
      run_active: false,
      path_waiting: false,
      waypoints_remaining: 0,
    },
  };
  assert.equal(combatActorIsStationary(settled), true);
  for (const player of [
    { ...settled.player, server_motion: { destination: [4, 8] } },
    { ...settled.player, moving: true },
    { ...settled.player, run_active: true },
    { ...settled.player, path_waiting: true },
    { ...settled.player, waypoints_remaining: 1 },
  ]) {
    assert.equal(combatActorIsStationary({ player }), false);
  }
});

test('return-city medicine waits for the authoritative revive action', () => {
  const beforeSeq = 41;
  const base = {
    last_action_seq: 42,
    last_action: { kind: 7, result: 1 },
    player: { action: '站立' },
  };
  assert.equal(returnCityReviveAcknowledged(base, beforeSeq), true);
  assert.equal(returnCityReviveAcknowledged({
    ...base,
    last_action_seq: beforeSeq,
  }, beforeSeq), false, 'a stale revive outcome cannot acknowledge the new UI command');
  assert.equal(returnCityReviveAcknowledged({
    ...base,
    last_action: { kind: 10, result: 2, reason: 'dead' },
  }, beforeSeq), false, 'an item rejection cannot stand in for the revive response');
  assert.equal(returnCityReviveAcknowledged({
    ...base,
    player: { action: '死亡' },
  }, beforeSeq), false, 'the accepted response and rendered lifecycle must both settle');
});

test('navigation recovery refuses to read medicine while stopping still takes damage', () => {
  assert.equal(navigationRecoveryStopIsUnsafe(743, 503), true);
  assert.equal(navigationRecoveryStopIsUnsafe(743, 743), false);
  assert.equal(navigationRecoveryStopIsUnsafe(null, 743), false);
});

test('navigation recovery recognizes a new original low-obstacle dismount rejection', () => {
  const oldChat = [{ text: '路途遥远' }];
  const rejected = [...oldChat, { text: '不能在这里下坐骑' }];
  assert.equal(navigationDismountBlockedReason(oldChat, rejected), '不能在这里下坐骑');
  assert.equal(navigationDismountBlockedReason(rejected, rejected), null);
});

test('a mount refusal that passes by itself is told from one that stays', () => {
  // Arrange
  const chat = (text) => [{ text: '小金猪出现在杭州城外！' }, { text }];

  // Act
  const refused = [
    '减速时不能上坐骑', '加速时不能上下坐骑', '上下坐骑过于频繁', '刚被打下坐骑，1 秒后才能再上',
    '你还没有装备坐骑',
  ].map((text) => mountToggleRefusedForNow(chat(text)));

  // Assert
  assert.deepEqual(refused, [true, true, true, true, false]);
  assert.equal(mountToggleRefusedForNow(undefined), false);
});

test('return-city recovery retries only the original shared item cooldown', () => {
  assert.equal(returnCityRecoveryRetryableReason({
    kind: 10,
    result: 2,
    reason: 'item-cooldown',
  }), true);
  assert.equal(returnCityRecoveryRetryableReason({
    kind: 10,
    result: 2,
    reason: 'item-use-pending',
  }), false);
  assert.equal(returnCityRecoveryRetryableReason({
    kind: 10,
    result: 1,
    reason: 'item-cooldown',
  }), false);
});

test('party combat retreats only along an audited pre-chase route', () => {
  const target = { world_x: 1_248, world_y: 1_264 };
  assert.deepEqual(partyCombatRetreatDestination(target, [403, 393]), { x: 403, y: 393 });
  assert.equal(partyCombatRetreatDestination(target, [1_200, 1_240]), null);
  assert.equal(partyCombatRetreatDestination(target, null), null);
});

test('owner death retreat falls back to the nearest safe production route point', () => {
  const target = {
    id: 'enemy/roadblock',
    world_x: 2_400,
    world_y: 6_192,
  };
  assert.deepEqual(partyCombatOwnerDeathRetreatDestination({
    target,
    contributionOrigin: [2_336, 6_192],
    partnerConfirmed: [2_400, 6_192],
    routePoints: [
      { x: 2_080, y: 6_160, targetId: 'enemy/too-close' },
      { x: 2_592, y: 5_424, targetId: 'enemy/cleared-checkpoint' },
      { x: 4_448, y: 4_336, targetId: 'enemy/farther' },
    ],
  }), {
    x: 2_592,
    y: 5_424,
    source: 'population-route',
    targetId: 'enemy/cleared-checkpoint',
  });
  assert.equal(partyCombatOwnerDeathRetreatDestination({
    target,
    contributionOrigin: null,
    partnerConfirmed: [2_400, 6_192],
    routePoints: [{ x: 2_080, y: 6_160, targetId: 'enemy/too-close' }],
  }), null);
});

test('a living active partner pauses while the drop owner returns from death', () => {
  assert.equal(partyCombatShouldPauseForOwnerDeath({
    partnerLife: 645,
    partnerDisengaged: false,
    partnerRetiredFromCombat: false,
  }), true);
  assert.equal(partyCombatShouldPauseForOwnerDeath({
    partnerLife: 645,
    partnerDisengaged: true,
    partnerRetiredFromCombat: false,
  }), false, 'preserve an intentional final-hit withdrawal');
  assert.equal(partyCombatShouldPauseForOwnerDeath({
    partnerLife: 0,
    partnerDisengaged: false,
    partnerRetiredFromCombat: false,
  }), false);
});

test('the partner resumes only a live target after the drop owner returns', () => {
  const base = {
    partnerLife: 645,
    partnerRetiredFromCombat: false,
    partnerReturnDeferred: false,
    pausedForOwnerReturn: true,
    targetChanged: false,
    targetHp: 702,
    partnerStopHp: 45,
  };
  assert.equal(partyCombatShouldResumeAfterOwnerReturn(base), true);
  assert.equal(partyCombatShouldResumeAfterOwnerReturn({
    ...base,
    pausedForOwnerReturn: false,
    targetChanged: true,
  }), true, 'a newly promoted objective resets per-enemy withdrawal');
  assert.equal(partyCombatShouldResumeAfterOwnerReturn({ ...base, targetHp: 22 }), false);
  assert.equal(partyCombatShouldResumeAfterOwnerReturn({ ...base, partnerLife: 0 }), false);
  assert.equal(partyCombatShouldResumeAfterOwnerReturn({
    ...base,
    partnerReturnDeferred: true,
  }), false, 'a support client at its return point must not direct-chase through the live fight');
});

test('a dead partner revives at return point without starving a live owner fight', () => {
  assert.equal(partyCombatShouldDeferPartnerDeathReturn({
    primaryLife: 503,
    targetHp: 314,
    partnerRetiredFromCombat: false,
  }), true);
  assert.equal(partyCombatShouldDeferPartnerDeathReturn({
    primaryLife: 503,
    targetHp: 0,
    partnerRetiredFromCombat: false,
  }), false, 'a resolved actor can proceed to ordinary party regroup');
  assert.equal(partyCombatShouldDeferPartnerDeathReturn({
    primaryLife: 0,
    targetHp: 314,
    partnerRetiredFromCombat: false,
  }), false, 'owner death restoration remains authoritative first');
});

test('a route survivor stays on the objective map when support returns to town', () => {
  const base = {
    expectedMap: '七星洞',
    primaryMap: '七星洞',
    partnerMap: '杭州城',
    primaryLife: 626,
  };
  assert.equal(partyRouteShouldDeferPartnerCrossMapReturn(base), true);
  assert.equal(partyRouteShouldDeferPartnerCrossMapReturn({
    ...base,
    primaryLife: 0,
  }), false, 'a dead owner should reunite at the shared return point');
  assert.equal(partyRouteShouldDeferPartnerCrossMapReturn({
    ...base,
    primaryMap: '天台山',
  }), false, 'an owner already off the objective map needs ordinary regroup');
});

test('repeated owner deaths abandon only the actor whose support return is deferred', () => {
  const base = {
    targetId: 'enemy/tree/005',
    partnerReturnDeferredTargetId: 'enemy/tree/005',
    ownerDeathCount: 2,
  };
  assert.equal(partyCombatShouldAbandonTargetAfterOwnerDeaths(base), true);
  assert.equal(partyCombatShouldAbandonTargetAfterOwnerDeaths({
    ...base,
    ownerDeathCount: 1,
  }), false);
  assert.equal(partyCombatShouldAbandonTargetAfterOwnerDeaths({
    ...base,
    partnerReturnDeferredTargetId: 'enemy/tree/004',
  }), false, 'a support client near the current actor still gets ordinary owner return');
});

test('a moving enemy keeps its typed identity and refreshes its authoritative coordinates', () => {
  const tracked = { id: 'enemy/1', world_x: 100, world_y: 100, hp: 579 };
  const observed = { id: 'enemy/1', world_x: 260, world_y: 180, hp: 533 };

  assert.equal(latestTypedCombatTarget(tracked, observed), observed);
});

test('a different or temporarily invisible actor cannot replace the tracked combat target', () => {
  const tracked = { id: 'enemy/1', world_x: 100, world_y: 100 };

  assert.equal(latestTypedCombatTarget(tracked, null), tracked);
  assert.equal(
    latestTypedCombatTarget(tracked, { id: 'enemy/2', world_x: 260, world_y: 180 }),
    tracked,
  );
});

test('combat recovery is disabled after every matching medicine stack is exhausted', () => {
  const render = {
    inventory_state: {
      bag: [
        { name: '红升散', quantity: 0 },
        { name: '止血散', quantity: 5 },
      ],
    },
  };

  assert.equal(recoveryItemQuantity(render, '红升散'), 0);
  assert.equal(canAttemptCombatRecovery(render, '红升散'), false);
  assert.equal(canAttemptCombatRecovery(render, '止血散'), true);
});

test('an authoritative out-of-range attack forces production click-to-chase', () => {
  const target = { id: 'enemy/1' };
  const rejected = {
    last_action: {
      kind: 1,
      target_id: 'enemy/1',
      result: 2,
      reason: 'out-of-range',
    },
  };

  assert.equal(rejectedAttackNeedsChase(rejected, target), true);
  assert.equal(rejectedAttackNeedsChase({
    last_action: { ...rejected.last_action, result: 1, reason: '' },
  }, target), false);
  assert.equal(rejectedAttackNeedsChase(rejected, { id: 'enemy/2' }), false);
});

test('an authoritative blocked path routes to the same typed actor before retrying', () => {
  // Arrange
  const target = { id: 'enemy/spider', world_x: 3_726, world_y: 12_512 };
  const render = {
    player: { confirmed: [3_680, 12_496] },
    entities: [target],
    last_action: {
      kind_code: 1,
      result_code: 2,
      reason: 'blocked-path',
      target_id: target.id,
    },
  };

  // Act
  const needsRoute = rejectedAttackNeedsObstacleRoute(render, target);
  const command = combatResumeCommand(render, target);

  // Assert
  assert.equal(needsRoute, true);
  assert.equal(command, 'walk 3744 12528');
});

test('a completed obstacle route retries the same typed attack', () => {
  // Arrange
  const target = { id: 'enemy/spider', world_x: 3_726, world_y: 12_512 };
  const render = {
    player: {
      confirmed: [3_744, 12_528],
      last_navigation_request: [3_744, 12_528],
      server_motion: null,
      moving: false,
      run_active: false,
      path_waiting: false,
      waypoints_remaining: 0,
    },
    entities: [target],
    last_action: {
      kind_code: 1,
      result_code: 2,
      reason: 'blocked-path',
      target_id: target.id,
    },
  };

  // Act
  const command = combatResumeCommand(render, target);

  // Assert
  assert.equal(command, 'attacknow enemy/spider');
});

test('an unfinished obstacle route cannot retry the attack early', () => {
  // Arrange
  const target = { id: 'enemy/spider', world_x: 3_726, world_y: 12_512 };
  const render = {
    player: {
      confirmed: [3_744, 12_528],
      last_navigation_request: [3_744, 12_528],
      server_motion: { destination: [3_744, 12_528] },
      moving: true,
      run_active: true,
      path_waiting: false,
      waypoints_remaining: 1,
    },
    entities: [target],
    last_action: {
      kind_code: 1,
      result_code: 2,
      reason: 'blocked-path',
      target_id: target.id,
    },
  };

  // Act
  const command = combatResumeCommand(render, target);

  // Assert
  assert.equal(command, 'walk 3744 12528');
});

test('basic attack approach uses the original strict 64 by 32 rectangle', () => {
  const render = { player: { confirmed: [1_000, 1_000] } };

  assert.equal(inSourceBasicAttackApproachRange(render, {
    world_x: 1_063,
    world_y: 1_031,
  }), true);
  assert.equal(inSourceBasicAttackApproachRange(render, {
    world_x: 1_064,
    world_y: 1_031,
  }), false);
  assert.equal(inSourceBasicAttackApproachRange(render, {
    world_x: 1_063,
    world_y: 1_032,
  }), false);
});

test('ranged skill opening uses the original inclusive 400 by 300 target rectangle', () => {
  const render = { camera: { player_x: 1_000, player_y: 2_000 } };
  assert.equal(inSourceMagicTargetRange(render, { world_x: 1_400, world_y: 2_300 }), true);
  assert.equal(inSourceMagicTargetRange(render, { world_x: 1_401, world_y: 2_300 }), false);
  assert.equal(inSourceMagicTargetRange(render, { world_x: 1_400, world_y: 2_301 }), false);
});

test('a ranged opening reapproaches the exact target after a successful retreat dismount', () => {
  // Arrange
  const target = { id: 'entity/butterfly/0233', world_x: 9_504, world_y: 13_840 };
  const retreated = { camera: { player_x: 9_504, player_y: 9_264 } };
  const alreadyInRange = { camera: { player_x: 9_504, player_y: 13_552 } };

  // Act
  const destination = rangedOpeningApproachDestination(retreated, target);
  const unnecessary = rangedOpeningApproachDestination(alreadyInRange, target);

  // Assert
  assert.deepEqual(destination, { x: 9_504, y: 13_840 });
  assert.equal(unnecessary, null);
});

test('a visible target outside the entity-click rectangle walks before retrying combat', () => {
  // Arrange
  const target = { id: 'entity/black-ant/004', world_x: 5_664, world_y: 5_904 };
  const render = {
    player: { confirmed: [5_472, 6_224] },
    camera: { player_x: 5_472, player_y: 6_224 },
    entities: [target],
  };

  // Act
  const command = combatResumeCommand(render, target);

  // Assert
  assert.equal(inSourceEntityClickRange(render, target), false);
  assert.equal(command, 'walk 5664 5904');
});

test('a visible target inside the entity-click rectangle keeps typed click-to-chase', () => {
  // Arrange
  const target = { id: 'entity/black-ant/005', world_x: 5_664, world_y: 5_904 };
  const render = {
    player: { confirmed: [5_472, 6_192] },
    camera: { player_x: 5_472, player_y: 6_192 },
    entities: [target],
  };

  // Act
  const command = combatResumeCommand(render, target);

  // Assert
  assert.equal(inSourceEntityClickRange(render, target), true);
  assert.equal(command, 'clickid entity/black-ant/005');
});

test('an inclusive entity-click edge gets one inward source-range walk', () => {
  const render = { player: { confirmed: [3_360, 1_552] } };
  assert.deepEqual(sourceAttackBoundaryApproachDestination(render, {
    world_x: 3_360,
    world_y: 1_584,
  }), { x: 3_360, y: 1_568 });
  assert.deepEqual(sourceAttackBoundaryApproachDestination(render, {
    world_x: 3_424,
    world_y: 1_584,
  }), { x: 3_392, y: 1_568 });
  assert.equal(sourceAttackBoundaryApproachDestination(render, {
    world_x: 3_423,
    world_y: 1_583,
  }), null, 'already inside the strict source attack rectangle');
  assert.equal(sourceAttackBoundaryApproachDestination(render, {
    world_x: 3_425,
    world_y: 1_584,
  }), null, 'distant targets remain owned by production click-to-chase');
});

test('real party combat joins fixed populations but preserves scripted encounter ownership', () => {
  assert.equal(mainStoryPartyCombatPolicy(null).partnerMayAttack, false);
  assert.equal(mainStoryPartyCombatPolicy({ evidence: 'source-script' }).partnerMayAttack, false);
  assert.equal(mainStoryPartyCombatPolicy(null).maxNearbyThreats, 1);
  assert.equal(mainStoryPartyCombatPolicy({ evidence: 'source-script' }).maxNearbyThreats, 0);
  assert.equal(mainStoryPartyCombatPolicy(null).combatSkillId, '道家/剑术/001');
  assert.equal(mainStoryPartyCombatPolicy(null).partnerCombatSkillId, '儒家/火系/014');
  assert.equal(mainStoryPartyCombatPolicy(null).requireCombatSkillCast, true);
  assert.equal(mainStoryPartyCombatPolicy(null, {
    primaryProfession: '儒家',
    partnerProfession: '道家',
  }).combatSkillId, '儒家/火系/014');
  assert.equal(mainStoryPartyCombatPolicy(null, {
    primaryProfession: '儒家',
    partnerProfession: '道家',
  }).partnerCombatSkillId, '道家/剑术/001');
  assert.equal(mainStoryPartyCombatPolicy(null).partnerWaitForPrimaryDamage, true);
  assert.equal(mainStoryPartyCombatPolicy(null).partnerRecoveryTriggerLife, 800);
  assert.equal(mainStoryPartyCombatPolicy(null).partnerRecoveryMaxUsesPerWindow, 1);
  assert.equal(mainStoryPartyCombatPolicy(null).partnerMinimumAttackWindowMs, 500);
  assert.equal(mainStoryPartyCombatPolicy(null).partnerWithdrawAfterObservedDamage, false);
  assert.equal(mainStoryPartyCombatPolicy(null).partnerMinimumContributionWindowMs, 500);
});

test('party attack liveness is correlated to the current typed entity after retargeting', () => {
  const oldAttack = {
    last_action: {
      kind: 1,
      target_id: 'enemy/old',
      result: 3,
    },
  };

  assert.equal(typedAttackTargetsEntity(oldAttack, { id: 'enemy/new' }), false);
  assert.equal(typedAttackTargetsEntity(oldAttack, { id: 'enemy/old' }), true);
  assert.equal(typedAttackTargetsEntity({ last_action: null }, { id: 'enemy/old' }), false);
});

test('combat resume accepts either the typed attack or the selected entity chase route', () => {
  const target = { id: 'enemy/ant', world_x: 5_024, world_y: 5_616 };
  assert.equal(combatResumeAcknowledged({
    last_action_seq: 8,
    last_action: {
      kind: 'basic_attack',
      kind_code: 1,
      target_id: target.id,
    },
  }, target, 7, `attacknow ${target.id}`), true);
  assert.equal(combatResumeAcknowledged({
    last_action_seq: 7,
    player: {
      moving: true,
      route_destination: [5_024, 5_616],
      waypoints_remaining: 13,
    },
  }, target, 7, `clickid ${target.id}`), true);
  assert.equal(combatResumeAcknowledged({
    last_action_seq: 7,
    player: { moving: true, route_destination: [4_000, 4_000] },
  }, target, 7, `clickid ${target.id}`), false);
  assert.equal(combatResumeAcknowledged({
    last_action_seq: 7,
    player: { moving: false, route_destination: [5_024, 5_616] },
  }, target, 7, `clickid ${target.id}`), false);
  assert.equal(combatResumeAcknowledged({
    last_action_seq: 7,
    player: {
      moving: true,
      last_navigation_request: [5_024, 5_616],
      waypoints_remaining: 8,
    },
    entities: [],
  }, target, 7, 'walk 5024 5616'), true,
  'an invisible tracked target can be reacquired through its last typed coordinates');
  assert.equal(combatResumeAcknowledged({
    last_action_seq: 7,
    player: {
      moving: true,
      last_navigation_request: [4_000, 4_000],
      waypoints_remaining: 8,
    },
    entities: [],
  }, target, 7, 'walk 5024 5616'), false,
  'an unrelated walk cannot acknowledge target reacquisition');
});

test('a moving typed target acknowledges the server chase at its latest coordinates', () => {
  const selected = { id: 'enemy/bat', world_x: 2_030, world_y: 6_050 };
  assert.equal(combatResumeAcknowledged({
    last_action_seq: 12,
    player: {
      moving: true,
      route_destination: [2_066, 6_096],
      waypoints_remaining: 2,
    },
    entities: [{
      id: selected.id,
      world_x: 2_066,
      world_y: 6_096,
    }],
  }, selected, 12, `clickid ${selected.id}`), true);
  assert.equal(combatResumeAcknowledged({
    last_action_seq: 12,
    player: {
      moving: true,
      route_destination: [2_066, 6_096],
      waypoints_remaining: 2,
    },
    entities: [{ id: 'enemy/other', world_x: 2_066, world_y: 6_096 }],
  }, selected, 12, `clickid ${selected.id}`), false);
});

test('quickBarSlotForSkill keeps a placed skill and otherwise takes the first empty slot', () => {
  // Arrange
  const bar = ['儒家/火系/014', '', '', '', '', '', '', '', '', ''];

  // Act
  const placed = quickBarSlotForSkill(bar, '儒家/火系/014');
  const missing = quickBarSlotForSkill(bar, '道家/剑术/001');
  const full = quickBarSlotForSkill(Array(10).fill('x'), '道家/剑术/001');

  // Assert
  assert.equal(placed, null);
  assert.equal(missing, 1);
  assert.equal(full, 0);
});

test('an optional ranged opening falls back to a basic attack when the caster lacks mana', () => {
  // Arrange: a full main-story run reaches 月光宝盒 with the mana its earlier
  // chapters spent; a player then simply swings.
  const target = { id: 'enemy/toad' };
  const render = {
    last_action: {
      kind: 2,
      result: 2,
      reason: 'insufficient-resources',
      target_id: target.id,
    },
  };

  // Act
  const optional = rangedSkillOpeningMayFallbackToBasicAttack(render, target);
  const required = rangedSkillOpeningMayFallbackToBasicAttack(render, target, { required: true });

  // Assert
  assert.equal(optional, true);
  assert.equal(required, false, 'a required workflow cast must still be proven');
});

test('a required skill fight starts with enough mana or sits first', () => {
  // 0.8.9 full prologue: four 守月 guardians in a row spent the mana and the
  // 守月火蟾精 opening was refused insufficient-resources after a 7 min walk.
  assert.equal(manaRestTarget({ hud: { mana: 12, mana_max: 300 } }), 300);
  assert.equal(manaRestTarget({ hud: { mana: 149, mana_max: 300 } }), 300);
  assert.equal(manaRestTarget({ hud: { mana: 150, mana_max: 300 } }), null);
  assert.equal(manaRestTarget({ hud: { mana: 0, mana_max: 0 } }), null);
  assert.equal(manaRestTarget({}), null);
});

test('a skill refused for mana is not re-sent until the mana rose', () => {
  // Each re-send stands the hero first (disengage), so a starved caster
  // stopped swinging every 3 s and died (0.8.9 prologue 三叶花魔).
  const refused = {
    hud: { mana: 7, mana_max: 300 },
    last_action: { kind: 2, result: 2, reason: 'insufficient-resources' },
  };
  const accepted = {
    hud: { mana: 40, mana_max: 300 },
    last_action: { kind: 2, result: 1, reason: '' },
  };

  assert.equal(skillManaFloorAfterCast(refused, 0), 8);
  assert.equal(skillManaFloorAfterCast(accepted, 8), 0);
  assert.equal(skillManaFloorAfterCast({ last_action: { kind: 1, result: 1 } }, 8), 8);
});
