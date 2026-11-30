function taskVariable(task) {
  if (!task) return 0;
  const step = Number.isInteger(task.step_index) ? task.step_index : 0;
  return task.status === '已完成' ? step + 1 : step;
}

export function routeRequirementFailure(requirements = {}, render = {}, spentGold = 0) {
  if ((requirements.ambiguous_task_requirement ?? []).length > 0) {
    return 'ambiguous-task-requirement';
  }
  if ((requirements.ambiguous_class_requirement ?? []).length > 0) {
    return 'ambiguous-class-requirement';
  }
  const character = render.character_state ?? {};
  const minAscension = requirements.min_ascension_class ?? 0;
  if ((character.asc_class ?? 0) < minAscension) return 'ascension-requirement';
  const gold = requirements.gold ?? 0;
  if ((character.gold ?? 0) < spentGold + gold) return 'gold-requirement';
  const tasks = render.tasks ?? [];
  for (const requirement of requirements.task_logs ?? []) {
    const task = tasks.find((candidate) => candidate.title === requirement.name);
    if (!(requirement.any_of ?? []).includes(taskVariable(task))) {
      return `task-requirement:${requirement.name}`;
    }
  }
  return null;
}

export function renderedPortalChoiceLabel(choice = {}) {
  return [choice.label, ...(choice.columns ?? [])]
    .map((column) => String(column ?? '').trim())
    .filter(Boolean)
    .join(' ');
}

export function sourcePortalDrilldownIndex(provider, options = []) {
  const sourceMenuLabel = provider === '驿站车夫' ? '驿站传送' : null;
  return sourceMenuLabel == null ? -1 : options.indexOf(sourceMenuLabel);
}

function sourceEdges(catalogue) {
  return [...(catalogue.regions ?? []), ...(catalogue.npc_portals ?? [])]
    .filter((portal) => portal.action_kind === 'transition' && portal.destination?.map);
}

function compareRouteCost(left, right, routePolicy) {
  if (routePolicy === 'fewest-hops') {
    return left.hops - right.hops || left.gold - right.gold;
  }
  return left.gold - right.gold || left.hops - right.hops;
}

export function planMainStoryRoute(
  catalogue,
  sourceMap,
  destinationMap,
  render,
  { routePolicy = 'least-gold' } = {},
) {
  if (sourceMap === destinationMap) return [];
  const edges = sourceEdges(catalogue);
  const frontier = [{ map: sourceMap, route: [], gold: 0 }];
  const best = new Map([[sourceMap, { gold: 0, hops: 0 }]]);
  while (frontier.length > 0) {
    frontier.sort((left, right) => compareRouteCost(
      { gold: left.gold, hops: left.route.length },
      { gold: right.gold, hops: right.route.length },
      routePolicy,
    ));
    const current = frontier.shift();
    if (current.map === destinationMap) return current.route;
    const known = best.get(current.map);
    if (known && compareRouteCost(
      { gold: current.gold, hops: current.route.length },
      known,
      routePolicy,
    ) > 0) continue;
    for (const edge of edges) {
      if (edge.map !== current.map) continue;
      const failure = routeRequirementFailure(edge.requirements, render, current.gold);
      if (failure) continue;
      const nextGold = current.gold + (edge.requirements?.gold ?? 0);
      const nextMap = edge.destination.map;
      const nextHops = current.route.length + 1;
      const previous = best.get(nextMap);
      if (previous && compareRouteCost(
        previous,
        { gold: nextGold, hops: nextHops },
        routePolicy,
      ) <= 0) continue;
      best.set(nextMap, { gold: nextGold, hops: nextHops });
      frontier.push({ map: nextMap, route: [...current.route, edge], gold: nextGold });
    }
  }
  return null;
}
