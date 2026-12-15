import assert from 'node:assert/strict';
import test from 'node:test';

import {
  findTaskObjective,
  idleCombatDestination,
  hasArrivedAtRoutePoint,
  implicitCombatGateReached,
  inPopulationTargetDangerRectangle,
  isExpectedMountFallbackPathError,
  nearestNeighborRoute,
  objectiveReached,
  partyRouteFollowDestination,
  partyRouteRendezvousDestination,
  populationObjectiveThreatsAreAcceptable,
  populationRouteAggressors,
  populationRoutePoints,
  resolvePopulationMap,
  selectPopulationObjectiveAggressor,
  selectPopulationRouteEnemy,
  selectPopulationRouteAggressor,
  attackNeedsAnotherClick,
  isMusicSwitchAbort,
  selectLiveEnemy,
  sourcePathNavigationTarget,
} from './task-lifecycle.mjs';

test('sourcePathNavigationTarget delegates long obstacle-aware segmentation to the server', () => {
  assert.deepEqual(
    sourcePathNavigationTarget([27_786, 19_037]),
    [27_786, 19_037],
  );
  assert.deepEqual(
    sourcePathNavigationTarget([1_512, 1_256]),
    [1_512, 1_256],
  );
  assert.deepEqual(sourcePathNavigationTarget([6_000.4, 8_000.6]), [6_000, 8_001]);
  assert.equal(sourcePathNavigationTarget([Number.NaN, 8_000]), null);
});

test('selectLiveEnemy ignores dead and unrelated actors and chooses the nearest live target', () => {
  const render = {
    camera: { player_x: 100, player_y: 100 },
    entities: [
      { id: 'dead', kind: 'enemy', name: '花蝴蝶', hp: 0, world_x: 101, world_y: 100 },
      { id: 'npc', kind: 'npc', name: '花蝴蝶', hp: 10, world_x: 100, world_y: 100 },
      { id: 'far', kind: 'enemy', name: '花蝴蝶', hp: 10, world_x: 300, world_y: 100 },
      { id: 'near', kind: 'enemy', name: '花蝴蝶', hp: 10, world_x: 120, world_y: 100 },
    ],
  };
  assert.equal(selectLiveEnemy(render, '花蝴蝶')?.id, 'near');
});

test('selectLiveEnemy can pin one typed population actor even when another is nearer', () => {
  // Arrange
  const render = {
    camera: { player_x: 100, player_y: 100 },
    entities: [
      { id: 'butterfly/near', kind: 'enemy', name: '赤血蝶', hp: 84,
        world_x: 120, world_y: 100 },
      { id: 'butterfly/regression', kind: 'enemy', name: '赤血蝶', hp: 84,
        world_x: 9_504, world_y: 14_736 },
    ],
  };

  // Act
  const selected = selectLiveEnemy(render, '赤血蝶', {
    targetId: 'butterfly/regression',
  });

  // Assert
  assert.equal(selected?.id, 'butterfly/regression');
});

test('selectLiveEnemy prefers an isolated population actor over a nearer stacked group', () => {
  const render = {
    camera: { player_x: 1_200, player_y: 1_200 },
    entities: [
      { kind: 'enemy', id: 'target/crowded', name: '金锤盗贼', hp: 546,
        world_x: 1_248, world_y: 1_264 },
      { kind: 'enemy', id: 'add/key', name: '金匙盗贼', hp: 451,
        world_x: 1_212, world_y: 1_274 },
      { kind: 'enemy', id: 'add/stone', name: '石锤盗贼', hp: 513,
        world_x: 1_212, world_y: 1_232 },
      { kind: 'enemy', id: 'target/isolated', name: '金锤盗贼', hp: 546,
        world_x: 1_120, world_y: 1_584 },
    ],
  };

  assert.equal(selectLiveEnemy(render, '金锤盗贼')?.id, 'target/isolated');
});

test('population combat can reject the only visible target when its group is unsafe', () => {
  const render = {
    camera: { player_x: 1_200, player_y: 1_200 },
    entities: [
      { kind: 'enemy', id: 'target/crowded', name: '金锤盗贼', hp: 546,
        world_x: 1_248, world_y: 1_264 },
      { kind: 'enemy', id: 'add/key', name: '金匙盗贼', hp: 451,
        world_x: 1_212, world_y: 1_274 },
      { kind: 'enemy', id: 'add/stone', name: '石锤盗贼', hp: 513,
        world_x: 1_212, world_y: 1_232 },
    ],
  };

  assert.equal(selectLiveEnemy(render, '金锤盗贼', { maxNearbyThreats: 1 }), null);
  assert.equal(selectLiveEnemy(render, '金锤盗贼')?.id, 'target/crowded');
});

test('findTaskObjective uses the latest task snapshot', () => {
  const frames = [
    { tasks: [{ title: '【启缘篇】消灭害虫', objectives: [{ kind: 'kill', target: '花蝴蝶', progress: 0 }] }] },
    { tasks: [{ title: '【启缘篇】消灭害虫', objectives: [{ kind: 'kill', target: '花蝴蝶', progress: 1 }] }] },
  ];
  const expected = { kind: 'kill', target: '花蝴蝶', progress: 1 };
  assert.equal(findTaskObjective(frames, '【启缘篇】消灭害虫', expected)?.progress, 1);
  assert.equal(objectiveReached(frames, '【启缘篇】消灭害虫', expected), true);
  assert.equal(objectiveReached(frames, '【启缘篇】消灭害虫', { ...expected, progress: 2 }), false);
});

test('objectiveReached can pin evidence before a repeatable task is accepted again', () => {
  // Arrange
  const frames = [
    {
      label: 'tenth-ready',
      tasks: [{
        title: '犬妖为祸',
        objectives: [{ kind: 'kill', target: '狼犬妖', progress: 13 }],
      }],
    },
    {
      label: 'next-day-accepted',
      tasks: [{
        title: '犬妖为祸',
        objectives: [{ kind: 'kill', target: '狼犬妖', progress: 0 }],
      }],
    },
  ];
  const expected = { kind: 'kill', target: '狼犬妖', progress: 13 };

  // Act
  const latestReached = objectiveReached(frames, '犬妖为祸', expected);
  const tenthReached = objectiveReached(frames, '犬妖为祸', expected, 'tenth-ready');

  // Assert
  assert.equal(latestReached, false);
  assert.equal(tenthReached, true);
});

test('implicit scripted combat completes only after its typed live actor is gone', () => {
  const gate = { target: '慧清的魔宠', source_variable: 3 };
  assert.equal(implicitCombatGateReached({
    entities: [{ id: 'pet', kind: 'enemy', name: '慧清的魔宠', hp: 700 }],
  }, gate), false);
  assert.equal(implicitCombatGateReached({
    entities: [{ id: 'pet', kind: 'enemy', name: '慧清的魔宠', hp: 0 }],
  }, gate), true);
  assert.equal(implicitCombatGateReached({ entities: [] }, gate), true);
});

test('hasArrivedAtRoutePoint only accepts a settled player inside source tolerances', () => {
  const point = { x: 1_000, y: 2_000 };
  assert.equal(hasArrivedAtRoutePoint({ player: { confirmed: [1_128, 2_064], moving: false } }, point, 500), true);
  assert.equal(hasArrivedAtRoutePoint({ player: { confirmed: [1_129, 2_064], moving: false } }, point, 500), false);
  assert.equal(hasArrivedAtRoutePoint({ player: { confirmed: [1_128, 2_065], moving: false } }, point, 500), false);
  assert.equal(hasArrivedAtRoutePoint({ player: { confirmed: [1_000, 2_000], moving: true } }, point, 500), false);
  assert.equal(hasArrivedAtRoutePoint({ player: { confirmed: [1_000, 2_000], moving: false } }, point, 0), false);
});

test('a lagging party member follows the primary authoritative route in bounded segments', () => {
  const primary = { player: { confirmed: [19_424, 16_048] } };
  const nearbyPartner = { player: { confirmed: [19_000, 16_048] } };
  const laggingPartner = { player: { confirmed: [20_512, 16_048] } };

  assert.equal(partyRouteFollowDestination(primary, nearbyPartner), null);
  assert.deepEqual(partyRouteFollowDestination(primary, laggingPartner), {
    x: 19_424,
    y: 16_048,
    lagX: 1_088,
    lagY: 0,
  });
  assert.equal(partyRouteFollowDestination(primary, { player: {} }), null);
});

test('target regroup uses a safe forward relay and retreats only inside retained aggro', () => {
  const target = { world_x: 5_000, world_y: 4_000 };
  const primaryNearTarget = { player: { confirmed: [4_800, 3_900] } };
  const partnerBehind = { player: { confirmed: [4_000, 3_200] } };
  assert.deepEqual(
    partyRouteRendezvousDestination(primaryNearTarget, partnerBehind, target),
    { x: 4_000, y: 3_200, role: 'partner', lagX: 800, lagY: 700 },
  );

  const primaryAfterReturnCity = { player: { confirmed: [1_572, 860] } };
  const partnerNearTarget = { player: { confirmed: [4_768, 3_472] } };
  assert.deepEqual(
    partyRouteRendezvousDestination(primaryAfterReturnCity, partnerNearTarget, target),
    { x: 4_768, y: 3_472, role: 'partner', lagX: 3_196, lagY: 2_612 },
    'the forward player is already outside the 512 by 256 safety margin',
  );
  assert.deepEqual(
    partyRouteRendezvousDestination(
      { player: { confirmed: [3_936, 2_608] } },
      { player: { confirmed: [1_508, 860] } },
      { world_x: 4_559, world_y: 3_712 },
    ),
    { x: 3_936, y: 2_608, role: 'primary', lagX: 2_428, lagY: 1_748 },
    'a revived follower advances to the safe leader instead of pulling the route to spawn',
  );
  assert.equal(
    partyRouteRendezvousDestination(
      primaryNearTarget,
      { player: { confirmed: [4_700, 3_850] } },
      target,
    ),
    null,
  );
});

test('party target danger uses the original inclusive 400 by 200 loss rectangle', () => {
  const target = { world_x: 2_400, world_y: 2_200 };
  assert.equal(inPopulationTargetDangerRectangle({
    camera: { player_x: 2_000, player_y: 2_000 },
  }, target), true);
  assert.equal(inPopulationTargetDangerRectangle({
    camera: { player_x: 1_999, player_y: 2_000 },
  }, target), false);
  assert.equal(inPopulationTargetDangerRectangle({
    player: { confirmed: [2_000, 2_000] },
  }, target), true);
  assert.equal(inPopulationTargetDangerRectangle({ player: {} }, target), false);
});

test('a 422 foot path is expected only when the same role proves authoritative mount fallback', () => {
  const error = 'http 422: http://127.0.0.1:64558/path?map=%E5%A4%A9%E7%9B%AE%E5%B1%B1&start_x=15520&start_y=11408&end_x=4069&end_y=5681&mounted=false';
  const stalled = {
    logicalMs: 2011,
    role: 'primary',
    kind: 'production-route-foot-path-stalled',
    confirmed: [15520, 11408],
    destination: [4069, 5681],
  };
  const mounted = {
    logicalMs: 2012,
    role: 'primary',
    kind: 'navigation-mount-authoritative',
    mounted: true,
    confirmed: [15520, 11408],
  };
  assert.equal(isExpectedMountFallbackPathError(error, [stalled, mounted]), true);
  assert.equal(isExpectedMountFallbackPathError(error, [stalled]), false);
  assert.equal(isExpectedMountFallbackPathError(error, [stalled, { ...mounted, role: 'partner' }]), false);
  assert.equal(isExpectedMountFallbackPathError(error, [
    { ...stalled, kind: 'region-portal-foot-path-stalled', sourceMap: '天目山' },
    mounted,
  ]), true);
  assert.equal(isExpectedMountFallbackPathError(error, [
    { ...stalled, kind: 'region-portal-foot-path-stalled', sourceMap: '杭州城' },
    mounted,
  ]), false);
  assert.equal(isExpectedMountFallbackPathError(error.replace('mounted=false', 'mounted=true'), [stalled, mounted]), false);
  assert.equal(isExpectedMountFallbackPathError('http 422: http://localhost/asset', [stalled, mounted]), false);
});

test('production population route validates, deduplicates, and orders deterministically', () => {
  const catalogue = {
    杭州城: [
      { name: '花蝴蝶', x: 30, y: 0 },
      { name: '蓝蝴蝶', x: 1, y: 0 },
      { name: '花蝴蝶', x: 10, y: 0 },
      { name: '花蝴蝶', x: 10, y: 0 },
      { name: '花蝴蝶', x: 20, y: 0 },
    ],
  };
  const points = populationRoutePoints(catalogue, '杭州城', '花蝴蝶');
  assert.deepEqual(points, [{ x: 30, y: 0 }, { x: 10, y: 0 }, { x: 20, y: 0 }]);
  assert.deepEqual(nearestNeighborRoute(points, { x: 0, y: 0 }), [
    { x: 10, y: 0 }, { x: 20, y: 0 }, { x: 30, y: 0 },
  ]);
  assert.throws(() => populationRoutePoints({}, '杭州城', '花蝴蝶'), /map is missing/);
  assert.throws(
    () => populationRoutePoints({ 杭州城: [{ name: '花蝴蝶', x: '10', y: 0 }] }, '杭州城', '花蝴蝶'),
    /invalid production population coordinate/,
  );
});

test('production population route can keep only source-detection-isolated targets', () => {
  const catalogue = {
    秘道: [
      { spawn_id: 'target/crowded', name: '金锤盗贼', x: 1_000, y: 1_000 },
      { spawn_id: 'add/near', name: '金匙盗贼', x: 1_200, y: 1_100 },
      { spawn_id: 'target/isolated', name: '金锤盗贼', x: 4_000, y: 4_000 },
    ],
  };

  assert.deepEqual(
    populationRoutePoints(catalogue, '秘道', '金锤盗贼', { preferSafest: true }),
    [{ x: 4_000, y: 4_000, targetId: 'entity/target/isolated' }],
  );
});

test('production population route can pin one audited typed spawn for a regression fixture', () => {
  // Arrange
  const catalogue = {
    杭州城: [
      { spawn_id: 'population/杭州城/赤血蝶/0100', name: '赤血蝶', x: 21_792, y: 2_896 },
      { spawn_id: 'population/杭州城/赤血蝶/0233', name: '赤血蝶', x: 9_504, y: 13_840 },
    ],
  };

  // Act
  const route = populationRoutePoints(catalogue, '杭州城', '赤血蝶', {
    preferSafest: true,
    targetId: 'entity/population/杭州城/赤血蝶/0233',
  });

  // Assert
  assert.deepEqual(route, [{
    x: 9_504,
    y: 13_840,
    targetId: 'entity/population/杭州城/赤血蝶/0233',
  }]);
  assert.throws(
    () => populationRoutePoints(catalogue, '杭州城', '赤血蝶', {
      targetId: 'entity/population/杭州城/赤血蝶/9999',
    }),
    /production population target is missing/,
  );
});

test('population route target keeps the exact typed spawn identity', () => {
  const render = {
    camera: { player_x: 4_000, player_y: 4_000 },
    entities: [
      { id: 'entity/target/distant', kind: 'enemy', name: '金锤盗贼', hp: 100, world_x: 4_100, world_y: 4_000 },
      { id: 'entity/target/route', kind: 'enemy', name: '金锤盗贼', hp: 100, world_x: 4_000, world_y: 4_000 },
    ],
  };
  assert.equal(
    selectPopulationRouteEnemy(
      render,
      '金锤盗贼',
      { x: 4_000, y: 4_000, targetId: 'entity/target/route' },
    )?.id,
    'entity/target/route',
  );
  assert.equal(
    selectPopulationRouteEnemy(
      render,
      '金锤盗贼',
      { x: 4_000, y: 4_000, targetId: 'entity/target/missing' },
    ),
    null,
  );
});

test('population route clears a carried aggressor before the exact drop target', () => {
  const render = {
    camera: { player_x: 672, player_y: 3_824 },
    entities: [
      { id: 'entity/target/route', kind: 'enemy', name: '金锤盗贼', hp: 546, world_x: 672, world_y: 3_824 },
      { id: 'entity/follower/far', kind: 'enemy', name: '金匙盗贼', hp: 451, world_x: 1_000, world_y: 3_824 },
      { id: 'entity/follower/near', kind: 'enemy', name: '雪貂', hp: 546, world_x: 714, world_y: 3_824 },
    ],
  };
  assert.equal(
    selectPopulationRouteAggressor(
      render,
      { x: 672, y: 3_824, targetId: 'entity/target/route' },
    )?.id,
    'entity/follower/near',
  );
  assert.equal(
    selectPopulationRouteAggressor(
      {
        ...render,
        entities: render.entities.filter((entity) => entity.id !== 'entity/follower/near'),
      },
      { x: 672, y: 3_824, targetId: 'entity/target/route' },
    )?.id,
    'entity/follower/far',
    'an acquired actor remains dangerous through the original 400x200 loss boundary',
  );
});

test('a same-name population aggressor remains a valid task-drop combat source', () => {
  const render = {
    camera: { player_x: 4_448, player_y: 4_336 },
    entities: [
      { kind: 'enemy', id: 'bat/target', name: '飞天蝙蝠', hp: 762,
        world_x: 4_498, world_y: 4_311 },
      { kind: 'enemy', id: 'bat/objective-add', name: '飞天蝙蝠', hp: 762,
        world_x: 4_448, world_y: 4_219 },
      { kind: 'enemy', id: 'bat/unrelated', name: '蝙蝠', hp: 762,
        world_x: 4_700, world_y: 4_300 },
    ],
  };
  const routePoint = { targetId: 'bat/target' };
  assert.equal(selectPopulationRouteAggressor(render, routePoint)?.id, 'bat/objective-add');
  assert.equal(
    selectPopulationRouteAggressor(render, routePoint, { ignoredName: '飞天蝙蝠' })?.id,
    'bat/unrelated',
  );
  assert.deepEqual(
    populationRouteAggressors(render, routePoint, { ignoredName: '飞天蝙蝠' })
      .map((entity) => entity.id),
    ['bat/unrelated'],
    'same-name acquisition sources do not inflate the unrelated threat count',
  );
});

test('population route exposes every unrelated aggressor for encounter safety', () => {
  const render = {
    camera: { player_x: 4_448, player_y: 4_336 },
    entities: [
      { kind: 'enemy', id: 'bat/target', name: '飞天蝙蝠', hp: 762,
        world_x: 4_498, world_y: 4_311 },
      { kind: 'enemy', id: 'bat/near', name: '蝙蝠', hp: 762,
        world_x: 4_462, world_y: 4_255 },
      { kind: 'enemy', id: 'bat/far', name: '幻影蝙蝠', hp: 762,
        world_x: 4_700, world_y: 4_300 },
      { kind: 'enemy', id: 'bat/outside', name: '巨型蝙蝠', hp: 762,
        world_x: 4_849, world_y: 4_336 },
    ],
  };
  assert.deepEqual(
    populationRouteAggressors(render, { targetId: 'bat/target' })
      .map((entity) => entity.id),
    ['bat/near', 'bat/far'],
  );
});

test('death return promotes a task-drop aggressor only from an unrelated target', () => {
  const render = {
    camera: { player_x: 2_826, player_y: 5_392 },
    entities: [
      { kind: 'enemy', id: 'bat/unrelated-target', name: '吸血蝙蝠', hp: 429,
        world_x: 2_826, world_y: 5_392 },
      { kind: 'enemy', id: 'bat/objective-add', name: '飞天蝙蝠', hp: 762,
        world_x: 2_784, world_y: 5_371 },
      { kind: 'enemy', id: 'bat/unrelated-add', name: '蝙蝠', hp: 762,
        world_x: 2_900, world_y: 5_400 },
    ],
  };
  const routePoint = { targetId: 'bat/unrelated-target' };
  assert.equal(
    selectPopulationObjectiveAggressor(
      render,
      routePoint,
      '飞天蝙蝠',
      '吸血蝙蝠',
    )?.id,
    'bat/objective-add',
  );
  assert.equal(
    selectPopulationObjectiveAggressor(
      render,
      routePoint,
      '飞天蝙蝠',
      '飞天蝙蝠',
    ),
    null,
    'an already tracked objective actor keeps its exact typed identity',
  );
});

test('death return accepts one unrelated add only for an objective target', () => {
  assert.equal(populationObjectiveThreatsAreAcceptable({
    trackedName: '飞天蝙蝠',
    objectiveName: '飞天蝙蝠',
    unrelatedThreatCount: 1,
  }), true);
  assert.equal(populationObjectiveThreatsAreAcceptable({
    trackedName: '飞天蝙蝠',
    objectiveName: '飞天蝙蝠',
    unrelatedThreatCount: 2,
  }), false);
  assert.equal(populationObjectiveThreatsAreAcceptable({
    trackedName: '吸血蝙蝠',
    objectiveName: '飞天蝙蝠',
    unrelatedThreatCount: 1,
  }), false);
});

test('combat population map prefers the current audited map and fails closed on ambiguity', () => {
  const catalogue = {
    杭州城: [{ name: '花蝴蝶', x: 10, y: 20 }],
    太湖: [{ name: '花蝴蝶', x: 30, y: 40 }],
    仙霞岭: [{ name: '毒刺兰', x: 50, y: 60 }],
  };
  assert.equal(resolvePopulationMap(catalogue, '花蝴蝶', '杭州城'), '杭州城');
  assert.equal(resolvePopulationMap(catalogue, '毒刺兰', '杭州城'), '仙霞岭');
  assert.equal(resolvePopulationMap(catalogue, '花蝴蝶', '杭州城', '太湖'), '太湖');
  assert.throws(
    () => resolvePopulationMap(catalogue, '花蝴蝶', '仙霞岭'),
    /population map is ambiguous/,
  );
  assert.throws(
    () => resolvePopulationMap(catalogue, '不存在', '杭州城'),
    /no audited population map/,
  );
});

test('selectPopulationRouteAggressor skips abandoned unreachable actors and takes the next one', () => {
  // Arrange: 雁荡山 土狼/013 is walled in and was abandoned; 土狼/005 is the
  // next live actor inside the 400×200 loss rectangle.
  const render = {
    camera: { player_x: 14_817, player_y: 3_316 },
    entities: [
      { id: 'wolf/013', kind: 'enemy', name: '土狼', hp: 365, world_x: 15_008, world_y: 3_312 },
      { id: 'wolf/005', kind: 'enemy', name: '土狼', hp: 365, world_x: 15_008, world_y: 3_248 },
    ],
  };
  const routePoint = { x: 14_432, y: 3_408, targetId: 'wolf/016' };

  // Act
  const selected = selectPopulationRouteAggressor(render, routePoint, {
    excludedIds: new Set(['wolf/013']),
  });

  // Assert
  assert.equal(selected?.id, 'wolf/005');
});

test('selectPopulationRouteEnemy does not return an abandoned route target', () => {
  // Arrange
  const render = {
    camera: { player_x: 100, player_y: 100 },
    entities: [
      { id: 'route', kind: 'enemy', name: '土狼', hp: 10, world_x: 120, world_y: 100 },
    ],
  };

  // Act
  const selected = selectPopulationRouteEnemy(
    render,
    '土狼',
    { x: 120, y: 100, targetId: 'route' },
    { excludedIds: new Set(['route']) },
  );

  // Assert
  assert.equal(selected, null);
});

test('a cleared route aggressor with nothing left resumes the route target', () => {
  // 0.8.9 prologue chapter 4: the last stray 花蝴蝶 died on the way to
  // 强盗/0004, no other actor was near, and the route list was spent. The
  // controller held the dead (then vanished) 花蝴蝶 for 270 s.
  const routeTarget = { x: 22_240, y: 12_752, targetId: 'entity/强盗/0004' };

  const resumed = idleCombatDestination({
    populationTransitTarget: routeTarget,
    transitResumed: false,
    routeCursor: 1,
    routeLength: 1,
  });

  assert.deepEqual(resumed, { kind: 'route-target', point: routeTarget });
});

test('an already resumed route target falls back to the remaining route', () => {
  const routeTarget = { x: 22_240, y: 12_752, targetId: 'entity/强盗/0004' };

  assert.deepEqual(
    idleCombatDestination({
      populationTransitTarget: routeTarget,
      transitResumed: true,
      routeCursor: 0,
      routeLength: 2,
    }),
    { kind: 'route', index: 0 },
  );
  assert.equal(
    idleCombatDestination({
      populationTransitTarget: routeTarget,
      transitResumed: true,
      routeCursor: 2,
      routeLength: 2,
    }),
    null,
  );
  assert.deepEqual(
    idleCombatDestination({
      populationTransitTarget: null,
      transitResumed: false,
      routeCursor: 0,
      routeLength: 1,
    }),
    { kind: 'route', index: 0 },
  );
});

test('attackNeedsAnotherClick asks again once the hero stands idle at a live monster', () => {
  // Arrange: 花蝴蝶/0082 left the view on a detour; the hero stands on it.
  const render = {
    player: { moving: false, path_waiting: false },
    entities: [{ id: 'butterfly', hp: 72 }],
  };

  // Act
  const needed = attackNeedsAnotherClick(render, 'butterfly', 72, 5_000);

  // Assert
  assert.equal(needed, true);
});

test('attackNeedsAnotherClick leaves a walking, fighting or finished hero alone', () => {
  // Arrange
  const standing = { moving: false, path_waiting: false };
  const at = (player, hp) => ({ player, entities: [{ id: 'butterfly', hp }] });

  // Act
  const needed = [
    attackNeedsAnotherClick(at({ ...standing, moving: true }, 72), 'butterfly', 72, 9_000),
    attackNeedsAnotherClick(at(standing, 40), 'butterfly', 72, 9_000),
    attackNeedsAnotherClick(at(standing, 0), 'butterfly', 0, 9_000),
    attackNeedsAnotherClick(at(standing, 72), 'butterfly', 72, 4_750),
    attackNeedsAnotherClick({ player: standing, entities: [] }, 'butterfly', undefined, 9_000),
  ];

  // Assert
  assert.deepEqual(needed, [false, false, false, false, false]);
});

test('isMusicSwitchAbort excuses only an aborted blob media request', () => {
  // Arrange
  const aborted = 'net::ERR_ABORTED';

  // Act
  const excused = [
    isMusicSwitchAbort('media', 'blob:http://game.test/1', aborted),
    isMusicSwitchAbort('image', 'blob:http://game.test/1', aborted),
    isMusicSwitchAbort('media', 'http://game.test/a.ogg', aborted),
    isMusicSwitchAbort('media', 'blob:http://game.test/1', 'net::ERR_FILE_NOT_FOUND'),
  ];

  // Assert
  assert.deepEqual(excused, [true, false, false, false]);
});
