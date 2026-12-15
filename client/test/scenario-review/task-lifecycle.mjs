const distance = (left, right) => Math.hypot(left.x - right.x, left.y - right.y);

export function sourcePathNavigationTarget(destination) {
  if (!Array.isArray(destination)
    || destination.length !== 2
    || !destination.every(Number.isFinite)) return null;
  // Always ask for the authoritative destination. The server pathfinder owns
  // obstacle-aware segmentation and returns the first reachable 1,000 cells
  // when the complete path is longer. A geometric intermediate point can land
  // inside a wall or a disconnected pocket even when the real portal is
  // reachable, causing the client to retry the same impossible leg forever.
  return destination.map(Math.round);
}

export function selectLiveEnemy(
  render,
  name,
  { maxNearbyThreats = Number.POSITIVE_INFINITY, targetId = null } = {},
) {
  const player = {
    x: render.camera?.player_x ?? 0,
    y: render.camera?.player_y ?? 0,
  };
  const liveEnemies = (render.entities ?? [])
    .filter((entity) => entity.kind === 'enemy'
      && entity.id
      && (entity.hp == null || entity.hp > 0));
  const nearbyThreatCount = (target) => liveEnemies.filter((entity) =>
    entity.id !== target.id
      && Number.isFinite(entity.world_x)
      && Number.isFinite(entity.world_y)
      // These are the original strict basic-attack dimensions.  A target
      // sharing this rectangle with several population actors can turn one
      // intentional fight into stacked retaliation while medicine prepares.
      && Math.abs(entity.world_x - target.world_x) < 128
      && Math.abs(entity.world_y - target.world_y) < 64).length;
  const selected = liveEnemies
    .filter((entity) => entity.name === name
      && (targetId == null || entity.id === targetId))
    .sort((left, right) => nearbyThreatCount(left) - nearbyThreatCount(right)
      || distance(player, { x: left.world_x, y: left.world_y })
        - distance(player, { x: right.world_x, y: right.world_y })
      || left.id.localeCompare(right.id))[0] ?? null;
  return selected && nearbyThreatCount(selected) <= maxNearbyThreats ? selected : null;
}

// `excludedIds` holds targets the controller abandoned as unreachable (no
// route and no swing after repeated clicks). A player would click another
// monster instead, so selection never returns one of them again.
function withoutExcluded(render, excludedIds) {
  if (!excludedIds || excludedIds.size === 0) return render;
  return {
    ...render,
    entities: (render.entities ?? []).filter((entity) => !excludedIds.has(entity.id)),
  };
}

export function selectPopulationRouteEnemy(render, name, routePoint, options) {
  render = withoutExcluded(render, options?.excludedIds);
  if (routePoint?.targetId) {
    return (render.entities ?? []).find((entity) => entity.kind === 'enemy'
      && entity.id === routePoint.targetId
      && entity.name === name
      && (entity.hp == null || entity.hp > 0)) ?? null;
  }
  return selectLiveEnemy(render, name, options);
}

export function populationRouteAggressors(
  render,
  routePoint,
  { ignoredName = null, excludedIds = null } = {},
) {
  render = withoutExcluded(render, excludedIds);
  const player = {
    x: render.camera?.player_x ?? render.player?.confirmed?.[0] ?? 0,
    y: render.camera?.player_y ?? render.player?.confirmed?.[1] ?? 0,
  };
  return (render.entities ?? [])
    .filter((entity) => entity.kind === 'enemy'
      && entity.id
      && entity.id !== routePoint?.targetId
      && (ignoredName == null || entity.name !== ignoredName)
      && (entity.hp == null || entity.hp > 0)
      && Number.isFinite(entity.world_x)
      && Number.isFinite(entity.world_y)
      // ProcessNpcAI/ProcessActNpcAI keep an acquired target until the
      // original inclusive 400×200 loss boundary. A route must therefore
      // keep riding while any non-target actor is still inside this larger
      // rectangle; checking only the 300×200 acquisition box can dismount in
      // the 301..400 tail while an already-acquired boss is still chasing.
      && Math.abs(entity.world_x - player.x) <= 400
      && Math.abs(entity.world_y - player.y) <= 200)
    .sort((left, right) => distance(player, { x: left.world_x, y: left.world_y })
      - distance(player, { x: right.world_x, y: right.world_y })
      || left.id.localeCompare(right.id));
}

export function selectPopulationRouteAggressor(render, routePoint, options) {
  return populationRouteAggressors(render, routePoint, options)[0] ?? null;
}

// Where a combat controller with no live target walks next. A dead (hp 0)
// or vanished target is never kept: while clearing aggressors met on the way
// to a population route target, go back to that target once (it may be out
// of view), then continue the remaining route. `null` means nothing is left.
export function idleCombatDestination({
  populationTransitTarget,
  transitResumed,
  routeCursor,
  routeLength,
}) {
  if (populationTransitTarget
    && !transitResumed
    && Number.isFinite(populationTransitTarget.x)
    && Number.isFinite(populationTransitTarget.y)) {
    return { kind: 'route-target', point: populationTransitTarget };
  }
  if (routeCursor < routeLength) return { kind: 'route', index: routeCursor };
  return null;
}

export function selectPopulationObjectiveAggressor(
  render,
  routePoint,
  objectiveName,
  trackedName,
) {
  if (!objectiveName || trackedName === objectiveName) return null;
  return populationRouteAggressors(render, routePoint)
    .find((entity) => entity.name === objectiveName) ?? null;
}

export function populationObjectiveThreatsAreAcceptable({
  trackedName,
  objectiveName,
  unrelatedThreatCount,
  maxNearbyThreats = 1,
}) {
  return trackedName === objectiveName
    && Number.isInteger(unrelatedThreatCount)
    && unrelatedThreatCount >= 0
    && unrelatedThreatCount <= maxNearbyThreats;
}

export function inPopulationTargetDangerRectangle(render, target) {
  const [confirmedX, confirmedY] = render?.player?.confirmed ?? [];
  const playerX = render?.camera?.player_x ?? confirmedX;
  const playerY = render?.camera?.player_y ?? confirmedY;
  return Number.isFinite(playerX)
    && Number.isFinite(playerY)
    && Number.isFinite(target?.world_x)
    && Number.isFinite(target?.world_y)
    // ProcessNpcAI retains an acquired player through this inclusive source
    // rectangle. Party regrouping must begin before the leader waits inside
    // it, not only after reaching the much smaller player attack rectangle.
    && Math.abs(target.world_x - playerX) <= 400
    && Math.abs(target.world_y - playerY) <= 200;
}

export function findTaskObjective(frames, taskId, expected) {
  for (let index = frames.length - 1; index >= 0; index -= 1) {
    const task = (frames[index].tasks ?? []).find((candidate) => candidate.title === taskId);
    const objective = task?.objectives?.find((candidate) =>
      candidate.kind === expected.kind && candidate.target === expected.target);
    if (objective) return objective;
  }
  return null;
}

export function objectiveReached(frames, taskId, expected, captureLabel = null) {
  const evidenceFrames = captureLabel == null
    ? frames
    : frames.filter((frame) => frame.label === captureLabel);
  const objective = findTaskObjective(evidenceFrames, taskId, expected);
  return objective != null && objective.progress >= expected.progress;
}

export function implicitCombatGateReached(render, gate) {
  return selectLiveEnemy(render, gate?.target) == null;
}

export function hasArrivedAtRoutePoint(render, routePoint, elapsedMs) {
  const [playerX, playerY] = render.player?.confirmed ?? [];
  return elapsedMs > 0
    && render.player?.moving === false
    && Number.isFinite(playerX)
    && Number.isFinite(playerY)
    && Math.abs(playerX - routePoint.x) <= 128
    && Math.abs(playerY - routePoint.y) <= 64;
}

export function partyRouteFollowDestination(primaryRender, partnerRender, threshold = 512) {
  const primary = primaryRender?.player?.confirmed;
  const partner = partnerRender?.player?.confirmed;
  if (!Array.isArray(primary) || primary.length !== 2
    || !Array.isArray(partner) || partner.length !== 2
    || !primary.every(Number.isFinite)
    || !partner.every(Number.isFinite)) return null;
  const lagX = Math.abs(primary[0] - partner[0]);
  const lagY = Math.abs(primary[1] - partner[1]);
  if (Math.max(lagX, lagY) <= threshold) return null;
  return { x: primary[0], y: primary[1], lagX, lagY };
}

export function partyRouteRendezvousDestination(
  primaryRender,
  partnerRender,
  target,
  threshold = 160,
) {
  const gap = partyRouteFollowDestination(primaryRender, partnerRender, threshold);
  if (!gap
    || !Number.isFinite(target?.world_x ?? target?.x)
    || !Number.isFinite(target?.world_y ?? target?.y)) return null;
  const primary = primaryRender.player.confirmed;
  const partner = partnerRender.player.confirmed;
  const targetX = target.world_x ?? target.x;
  const targetY = target.world_y ?? target.y;
  const primaryDistance = Math.hypot(primary[0] - targetX, primary[1] - targetY);
  const partnerDistance = Math.hypot(partner[0] - targetX, partner[1] - targetY);
  const closerRole = primaryDistance <= partnerDistance ? 'primary' : 'partner';
  const closer = closerRole === 'primary' ? primary : partner;
  // A return-city revival can place one player thousands of source pixels
  // behind a leader that is already safely outside the hostile actor's
  // retained-aggro rectangle. Pulling that leader all the way back makes the
  // party replay the dangerous route every time the follower dies. Use the
  // closer confirmed point as the fixed relay when it has an explicit
  // 112-by-56 margin beyond the original inclusive 400-by-200 loss box.
  // Inside that margin, preserve the original safer-side retreat.
  const closerIsSafeRelay = Math.abs(closer[0] - targetX) > 512
    || Math.abs(closer[1] - targetY) > 256;
  const role = closerIsSafeRelay
    ? closerRole
    : (primaryDistance >= partnerDistance ? 'primary' : 'partner');
  const destination = role === 'primary' ? primary : partner;
  return {
    x: destination[0],
    y: destination[1],
    role,
    lagX: gap.lagX,
    lagY: gap.lagY,
  };
}

export function isExpectedMountFallbackPathError(error, controllerEvents) {
  if (typeof error !== 'string' || !error.startsWith('http 422: ')) return false;
  let url;
  try {
    url = new URL(error.slice('http 422: '.length));
  } catch {
    return false;
  }
  if (url.pathname !== '/path' || url.searchParams.get('mounted') !== 'false') return false;
  const map = url.searchParams.get('map');
  const start = [Number(url.searchParams.get('start_x')), Number(url.searchParams.get('start_y'))];
  const destination = [Number(url.searchParams.get('end_x')), Number(url.searchParams.get('end_y'))];
  if (![...start, ...destination].every(Number.isFinite)) return false;
  const stalled = controllerEvents.find((event) =>
    (event.kind === 'production-route-foot-path-stalled'
      || event.kind === 'region-portal-foot-path-stalled')
      && event.role
      && (event.sourceMap == null || event.sourceMap === map)
      && event.confirmed?.[0] === start[0]
      && event.confirmed?.[1] === start[1]
      && event.destination?.[0] === destination[0]
      && event.destination?.[1] === destination[1]);
  if (!stalled) return false;
  return controllerEvents.some((event) =>
    event.kind === 'navigation-mount-authoritative'
      && event.role === stalled.role
      && event.logicalMs >= stalled.logicalMs
      && event.mounted === true
      && event.confirmed?.[0] === start[0]
      && event.confirmed?.[1] === start[1]
      && map != null);
}

export function populationRoutePoints(
  catalogue,
  mapName,
  targetName,
  { preferSafest = false, targetId = null } = {},
) {
  const population = catalogue?.[mapName];
  if (!Array.isArray(population)) {
    throw new Error(`production population map is missing: ${mapName}`);
  }
  const requestedSpawnId = typeof targetId === 'string'
    ? targetId.replace(/^entity\//, '')
    : null;
  const targets = population.filter((entry) => entry?.name === targetName
    && (requestedSpawnId == null || entry?.spawn_id === requestedSpawnId));
  if (requestedSpawnId != null && targets.length === 0) {
    throw new Error(
      `production population target is missing: ${mapName}/${targetName}/${targetId}`,
    );
  }
  const detectionThreatCount = (target) => population.filter((entry) =>
    entry?.spawn_id !== target?.spawn_id
      && Number.isInteger(entry?.x)
      && Number.isInteger(entry?.y)
      // Original FindNpcAttackSpc acquisition window.
      && Math.abs(entry.x - target.x) <= 300
      && Math.abs(entry.y - target.y) <= 200).length;
  const minimumThreats = preferSafest && targets.length > 0
    ? Math.min(...targets.map(detectionThreatCount))
    : null;
  const seen = new Set();
  return targets
    .filter((entry) => minimumThreats == null || detectionThreatCount(entry) === minimumThreats)
    .map((entry) => {
      if (!Number.isInteger(entry.x) || !Number.isInteger(entry.y)) {
        throw new Error(`invalid production population coordinate: ${mapName}/${targetName}`);
      }
      return {
        x: entry.x,
        y: entry.y,
        ...(typeof entry.spawn_id === 'string' && entry.spawn_id.length > 0
          ? { targetId: `entity/${entry.spawn_id}` }
          : {}),
      };
    })
    .filter((point) => {
      const key = `${point.x}:${point.y}`;
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
}

export function resolvePopulationMap(catalogue, targetName, currentMap, declaredMap = null) {
  const auditedMaps = Object.entries(catalogue ?? {})
    .filter(([, population]) => Array.isArray(population)
      && population.some((entry) => entry?.name === targetName))
    .map(([mapName]) => mapName);
  if (declaredMap != null) {
    if (!auditedMaps.includes(declaredMap)) {
      throw new Error(`declared production population is missing: ${declaredMap}/${targetName}`);
    }
    return declaredMap;
  }
  if (auditedMaps.includes(currentMap)) return currentMap;
  if (auditedMaps.length === 1) return auditedMaps[0];
  if (auditedMaps.length === 0) {
    throw new Error(`task target has no audited population map: ${targetName}`);
  }
  throw new Error(`task target population map is ambiguous: ${targetName}/${auditedMaps.join(',')}`);
}

export function nearestNeighborRoute(points, start) {
  const remaining = points.map((point, index) => ({ ...point, index }));
  const ordered = [];
  let cursor = { x: start.x, y: start.y };
  while (remaining.length > 0) {
    remaining.sort((left, right) => distance(cursor, left) - distance(cursor, right)
      || left.index - right.index);
    const next = remaining.shift();
    const { index: _index, ...point } = next;
    ordered.push(point);
    cursor = next;
  }
  return ordered;
}

/**
 * A track change drops the old <audio> element's source before its blob has
 * finished loading (client/src/music/player.rs `detach`), so the browser
 * reports that request as aborted. Nothing else may abort silently.
 */
export function isMusicSwitchAbort(resourceType, url, errorText) {
  return resourceType === 'media' && url.startsWith('blob:') && errorText === 'net::ERR_ABORTED';
}

/**
 * Whether a player would click the monster again: the hero stands idle and the
 * monster is alive and unhurt since `lastHp`. The client drops an attack whose
 * monster left the view on a detour (source DeleteSpcObj clears m_Object) and
 * only walks to the clicked point.
 */
export function attackNeedsAnotherClick(render, targetId, lastHp, idleMs, afterMs = 5_000) {
  const target = (render.entities ?? []).find((entity) => entity.id === targetId);
  return idleMs >= afterMs
    && target?.hp > 0
    && target.hp === lastHp
    && render.player?.moving === false
    && render.player?.path_waiting === false;
}
