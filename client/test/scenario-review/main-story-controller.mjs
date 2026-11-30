const COMPLETE_STATUSES = new Set(['已完成', 'completed', 'Completed']);

export function scriptedProviderRouteKey(mapName, npcName, point) {
  if (typeof point?.targetId === 'string' && point.targetId.length > 0) {
    return point.targetId;
  }
  if (!Number.isFinite(point?.x) || !Number.isFinite(point?.y)) {
    throw new Error(`scripted provider route point is invalid: ${mapName}/${npcName}`);
  }
  return `${mapName}\0${npcName}\0${point.x}\0${point.y}`;
}

export function selectUnrelocatedScriptedProviderPoint(
  route,
  relocatedKeys,
  mapName,
  npcName,
) {
  if (!Array.isArray(route)) {
    throw new Error(`scripted provider route is invalid: ${mapName}/${npcName}`);
  }
  return route.find((point) => !relocatedKeys.has(
    scriptedProviderRouteKey(mapName, npcName, point),
  )) ?? null;
}

function taskById(catalogue) {
  return new Map(catalogue.tasks.map((task) => [task.id, task]));
}

export function buildPersonaRun(catalogue, persona) {
  if (!['immortal', 'demon'].includes(persona)) {
    throw new Error(`main-story persona must be immortal or demon: ${persona}`);
  }
  const declared = catalogue.persona_runs?.find((run) => run.persona === persona);
  if (!declared) throw new Error(`main-story catalogue has no ${persona} run`);
  const known = taskById(catalogue);
  const tasks = declared.task_ids.map((id) => {
    const task = known.get(id);
    if (!task) throw new Error(`main-story run references unknown task: ${id}`);
    if (task.lane !== 'shared' && task.lane !== persona) {
      throw new Error(`${persona} run crosses into ${task.lane}: ${id}`);
    }
    return task;
  });
  if (tasks.length !== 55 || new Set(tasks.map((task) => task.id)).size !== 55) {
    throw new Error(`${persona} main-story run must contain 55 unique tasks`);
  }
  return tasks;
}

function currentStep(task, observed) {
  const visibleIndex = Number.isInteger(observed.step_index) ? observed.step_index : 0;
  // SetTaskVar values are source control-flow states, not task presentation
  // indices. Provider selection from those values is handled separately from
  // exact dialogue commands; the visible SetTaskLog index owns presentation.
  return task.steps.find((step) => step.index === visibleIndex)
    ?? task.steps.at(-1);
}

function sourceVariableProgressionProviders(task, sourceVariable) {
  if (!Number.isInteger(sourceVariable)) return [];
  const expectedNext = sourceVariable + 1;
  const providers = task.dialogue_candidates ?? [];
  const scriptTransitions = providers.filter((provider) =>
    (provider.task_links?.length ?? 0) === 0
      && (provider.task_script_links ?? []).some((link) => {
        const writesNext = (link.task_variable_writes ?? [])
          .some((write) => write.value === expectedNext);
        const guards = link.task_guards ?? [];
        return writesNext && (guards.length === 0
          || guards.some((guard) => guard.operator === '==' && guard.value === sourceVariable));
      }));
  // A pure RunTask provider with an audited SetTaskVar(next) is stronger than
  // another NPC merely exposing `If(task == next)` for the subsequent stage.
  // 十方之墓 uses this exact split between 乩童 and 妙善.
  if (scriptTransitions.length > 0) return scriptTransitions;
  return providers.filter((provider) =>
    (provider.task_links ?? []).some((link) => {
      const command = link.command?.trim() ?? '';
      const set = /^SetTaskVar\(\$([^,]+),\s*(\d+)\)$/.exec(command);
      if (set?.[1] === task.id && Number(set[2]) === expectedNext) return true;
      const guard = /^If\(\$([^ ]+)\s*==\s*(\d+)\)$/.exec(command);
      return guard?.[1] === task.id && Number(guard[2]) === expectedNext;
    }));
}

function sourceVariableProgressionAction(task, sourceVariable) {
  const providers = sourceVariableProgressionProviders(task, sourceVariable);
  if (providers.length === 0) return null;
  if (providers.length > 1) {
    return {
      kind: 'blocked',
      reason: 'ambiguous-source-variable-progression-provider',
      task_id: task.id,
      source_variable: sourceVariable,
      providers: providers.map((provider) => provider.npc_name),
    };
  }
  return {
    kind: 'navigate-to-turn-in',
    task_id: task.id,
    npc_candidates: [providers[0].npc_name],
    providers,
    source_variable: sourceVariable,
    provider_policy: 'exact-next-source-variable-dialogue-link',
  };
}

function sourceVariableCurrentGuardAction(task, sourceVariable) {
  if (!Number.isInteger(sourceVariable)) return null;
  const providers = (task.dialogue_candidates ?? []).filter((provider) =>
    (provider.task_links ?? []).some((link) => {
      const command = link.command?.trim() ?? '';
      const guard = /^If\(\$([^ ]+)\s*==\s*(\d+)\)$/.exec(command);
      return guard?.[1] === task.id && Number(guard[2]) === sourceVariable;
    }));
  // A current-state guard is useful only when it identifies one exact source
  // procedure. Ambiguity continues through the ordinary server-rendered
  // provider probe instead of guessing between NPCs.
  if (providers.length !== 1) return null;
  return {
    kind: 'navigate-to-turn-in',
    task_id: task.id,
    npc_candidates: [providers[0].npc_name],
    providers,
    source_variable: sourceVariable,
    provider_policy: 'exact-current-source-variable-dialogue-guard',
  };
}

export function sourceStepRecipientAction(task, observed) {
  const step = currentStep(task, observed);
  const candidates = step?.npc_candidates ?? [];
  const currentText = typeof observed?.text === 'string' ? observed.text : '';
  const textProviders = candidates
    .filter((provider) => currentText.includes(provider.npc_name))
    .filter((provider, index, matches) => matches.findIndex((candidate) =>
      candidate.spawn_id === provider.spawn_id
        && candidate.npc_name === provider.npc_name) === index);
  if (textProviders.length === 1) {
    return {
      kind: 'navigate-to-turn-in',
      task_id: task.id,
      npc_candidates: [textProviders[0].npc_name],
      providers: textProviders,
      provider_policy: 'unique-current-task-text-provider',
    };
  }
  const offerAnchors = candidates.filter((provider) =>
    (provider.task_offers ?? []).some((offer) => offer.task_id === task.id));
  if (candidates.length < 2 || offerAnchors.length === 0) return null;
  const recipients = candidates.filter((provider) =>
    !(provider.task_offers ?? []).some((offer) => offer.task_id === task.id));
  const steps = task.steps ?? [];
  const currentStepOffset = steps.indexOf(step);
  const firstStepCandidates = steps[0]?.npc_candidates ?? [];
  const sameTwoProviderTopology = steps.length === 2
    && candidates.length === 2
    && firstStepCandidates.length === 2
    && candidates.every((provider, index) =>
      provider.spawn_id === firstStepCandidates[index]?.spawn_id
        && provider.npc_name === firstStepCandidates[index]?.npc_name);
  // The source catalogue has one exact two-NPC exchange topology: both steps
  // retain the giver and recipient as navigation context. Step one delivers
  // the giver's item to the non-offer recipient; step two carries the return
  // item back to the unique offer anchor. Keeping this structural prevents a
  // second visit to the recipient after its script has already advanced the
  // task, without hard-coding either NPC or task name.
  if (sameTwoProviderTopology
    && currentStepOffset === 1
    && offerAnchors.length === 1
    && recipients.length === 1) {
    return {
      kind: 'navigate-to-turn-in',
      task_id: task.id,
      npc_candidates: [offerAnchors[0].npc_name],
      providers: offerAnchors,
      provider_policy: 'exact-two-provider-return-to-offer-anchor',
    };
  }
  // Some original task steps retain the task giver as navigation context while
  // naming one different NPC that actually advances the current step. Use that
  // source-declared recipient only when exclusion of the exact task offer
  // leaves a single unambiguous provider. Otherwise continue through the
  // ordinary dialogue/provider path instead of guessing.
  if (recipients.length !== 1) return null;
  return {
    kind: 'navigate-to-turn-in',
    task_id: task.id,
    npc_candidates: [recipients[0].npc_name],
    providers: recipients,
    provider_policy: 'exact-current-source-step-non-offer-provider',
  };
}

function collectTaskOffers(task, offers = []) {
  const providers = [...(task.provider_candidates ?? []), ...(task.dialogue_candidates ?? [])];
  for (const provider of providers) {
    for (const offer of provider.task_offers ?? []) offers.push(offer);
  }
  for (const prerequisite of task.prerequisite_tasks ?? []) {
    collectTaskOffers(prerequisite, offers);
  }
  return offers;
}

function sourceOfferProviders(task, actorGender = null) {
  return [...(task.provider_candidates ?? []), ...(task.dialogue_candidates ?? [])]
    .filter((provider) => (provider.task_offers ?? [])
      .some((offer) => offer.task_id === task.id
        && (offer.actor_gender == null
          || actorGender == null
          || offer.actor_gender === actorGender)));
}

function automaticStartLink(provider, taskId) {
  const direct = (provider.task_links ?? []).find((link) => {
    const match = /^AddTaskLog\("([^"]+)"\)$/.exec(link.command?.trim() ?? '');
    return match?.[1] === taskId;
  });
  if (direct) return direct;
  const scripted = (provider.task_script_links ?? []).find((link) =>
    link.starts_task === true);
  return scripted == null ? null : {
    ...scripted,
    task_id: taskId,
    activation: 'selected-server-task-script',
  };
}

function sourceStartProviders(task, actorGender = null) {
  const offers = sourceOfferProviders(task, actorGender);
  if (offers.length > 0) return { kind: 'choice-offer', providers: offers };
  const providers = [
    ...(task.provider_candidates ?? []),
    ...(task.dialogue_candidates ?? []),
  ].filter((provider) => {
    const link = automaticStartLink(provider, task.id);
    return link != null
      && (link.actor_gender == null || actorGender == null || link.actor_gender === actorGender);
  });
  return { kind: 'automatic-dialogue', providers };
}

function chooseDialogueAction(
  dialogue,
  remainingIds,
  dialogueIntent = null,
  sourceOffers = [],
) {
  const options = dialogue.options ?? [];
  if (dialogueIntent?.offer && options.length > 1) {
    const offer = dialogueIntent.offer;
    const index = offer.accept_choice_index;
    if (!Number.isInteger(index) || options[index] !== offer.accept_choice_text) {
      return {
        kind: 'blocked',
        reason: 'source-task-offer-choice-drifted',
        task_id: offer.task_id,
        expected_choice_index: index,
        expected_choice_text: offer.accept_choice_text,
        options,
      };
    }
    return {
      kind: 'dialogue-choice',
      choice_index: index,
      reason: 'source-task-offer-acceptance',
      task_id: offer.task_id,
      evidence: offer.evidence,
    };
  }
  if (options.length <= 1) {
    return { kind: 'dialogue-choice', choice_index: 0, reason: 'single-capability-continuation' };
  }
  const progressionMatches = (dialogueIntent?.progressionChoices ?? []).filter((choice) =>
    remainingIds.includes(choice.task_id)
      && Number.isInteger(choice.choice_index)
      && options[choice.choice_index] === choice.choice_text);
  if (progressionMatches.length === 1) {
    const choice = progressionMatches[0];
    return {
      kind: 'dialogue-choice',
      choice_index: choice.choice_index,
      reason: 'source-task-progression',
      task_id: choice.task_id,
      evidence: choice.evidence,
    };
  }
  if (progressionMatches.length > 1) {
    return {
      kind: 'blocked',
      reason: 'ambiguous-source-task-progression',
      task_ids: progressionMatches.map((choice) => choice.task_id),
      options,
    };
  }
  const remaining = new Set(remainingIds);
  const sourceOfferMatches = sourceOffers.filter((offer) =>
    remaining.has(offer.task_id)
      && Number.isInteger(offer.accept_choice_index)
      && options[offer.accept_choice_index] === offer.accept_choice_text);
  if (sourceOfferMatches.length === 1) {
    const offer = sourceOfferMatches[0];
    return {
      kind: 'dialogue-choice',
      choice_index: offer.accept_choice_index,
      reason: 'unique-source-task-offer-acceptance',
      task_id: offer.task_id,
      evidence: offer.evidence,
    };
  }
  if (sourceOfferMatches.length > 1) {
    return {
      kind: 'blocked',
      reason: 'ambiguous-source-task-offer-dialogue',
      task_ids: sourceOfferMatches.map((offer) => offer.task_id),
      options,
    };
  }
  const matches = options
    .map((text, choiceIndex) => ({ text, choiceIndex }))
    .filter(({ text }) => remainingIds.some((id) => text.includes(id)));
  if (matches.length === 1) {
    return {
      kind: 'dialogue-choice',
      choice_index: matches[0].choiceIndex,
      reason: 'unique-planned-task-option',
      task_id: remainingIds.find((id) => matches[0].text.includes(id)),
    };
  }
  return {
    kind: 'blocked',
    reason: matches.length > 1 ? 'ambiguous-main-story-dialogue' : 'unmapped-main-story-dialogue',
    options,
  };
}

function objectiveAction(taskId, objective, acquisitionGraph, render) {
  if (objective.kind === 'kill') {
    const graph = acquisitionGraph?.graph ?? acquisitionGraph;
    const scriptedSpawns = (graph?.[taskId]?.[objective.target] ?? [])
      .filter((source) => source.kind === 'scripted-combat'
        && ((source.spawn_items?.length ?? 0) > 0
          || (source.spawn_dialogues?.length ?? 0) > 0));
    if (scriptedSpawns.length > 1) {
      return {
        kind: 'blocked',
        reason: 'ambiguous-scripted-combat-spawn-source',
        task_id: taskId,
        target: objective.target,
        source_count: scriptedSpawns.length,
      };
    }
    if (scriptedSpawns.length === 1) {
      const liveTarget = (render?.entities ?? []).some((entity) =>
        entity.name === objective.target
          && Number(entity.hp) > 0
          && typeof entity.id === 'string'
          && entity.id.startsWith('entity/npc-spawn/source-script/'));
      if (liveTarget) {
        return {
          kind: 'combat-objective',
          task_id: taskId,
          target: objective.target,
          source: scriptedSpawns[0],
          ...((scriptedSpawns[0].spawn_dialogues?.length ?? 0) > 0
            ? {
                completion_progress: Math.min(
                  Number(objective.progress ?? 0) + 1,
                  Number(objective.required ?? 1),
                ),
              }
            : {}),
        };
      }
      return {
        kind: (scriptedSpawns[0].spawn_items?.length ?? 0) > 0
          ? 'spawn-scripted-combat-objective'
          : 'spawn-dialogue-scripted-combat-objective',
        task_id: taskId,
        target: objective.target,
        source: scriptedSpawns[0],
      };
    }
    return { kind: 'combat-objective', task_id: taskId, target: objective.target };
  }
  if (objective.kind === 'timer') {
    return { kind: 'advance-controlled-clock', task_id: taskId, target: objective.target };
  }
  if (objective.kind === 'item') {
    const graph = acquisitionGraph?.graph ?? acquisitionGraph;
    const sources = (graph?.[taskId]?.[objective.target] ?? [])
      .filter((source) => source.kind === 'task-drop'
        || source.kind === 'script-grant'
        || source.kind === 'capture-pet'
        || source.kind === 'prerequisite-task-reward'
        || source.kind === 'craft-item'
        || source.kind === 'source-gather'
        || source.kind === 'source-peel');
    if (sources.length !== 1) {
      return {
        kind: 'blocked',
        reason: sources.length === 0 ? 'missing-item-acquisition-source' : 'ambiguous-item-acquisition-source',
        task_id: taskId,
        target: objective.target,
        source_count: sources.length,
      };
    }
    if (sources[0].kind === 'task-drop') {
      const scriptedTargets = (sources[0].targets ?? [])
        .filter((target) => (target.scripted_spawn_providers?.length ?? 0) > 0);
      if (scriptedTargets.length > 1) {
        return {
          kind: 'blocked',
          reason: 'ambiguous-scripted-task-drop-target',
          task_id: taskId,
          target: objective.target,
          monsters: scriptedTargets.map((target) => target.monster),
        };
      }
      if (scriptedTargets.length === 1) {
        const scriptedTarget = scriptedTargets[0];
        const liveTarget = (render?.entities ?? []).some((entity) =>
          entity.name === scriptedTarget.monster
            && Number(entity.hp) > 0
            && typeof entity.id === 'string'
            && entity.id.startsWith('entity/npc-spawn/source-script/'));
        if (!liveTarget) {
          const declaredProviders = scriptedTarget.scripted_spawn_providers
            .filter((provider) => provider.declared_for_step === true);
          const providers = declaredProviders.length > 0
            ? declaredProviders
            : scriptedTarget.scripted_spawn_providers;
          if (providers.length !== 1) {
            return {
              kind: 'blocked',
              reason: 'ambiguous-scripted-task-drop-provider',
              task_id: taskId,
              target: objective.target,
              providers: providers.map((provider) => provider.npc_name),
            };
          }
          return {
            kind: 'spawn-scripted-task-drop',
            task_id: taskId,
            target: objective.target,
            monster: scriptedTarget.monster,
            providers,
            source: sources[0],
            spawn_evidence: scriptedTarget.scripted_spawn_evidence,
          };
        }
      }
    }
    return {
      kind: sources[0].kind === 'capture-pet'
        ? 'capture-item-objective'
        : sources[0].kind === 'prerequisite-task-reward'
          ? 'complete-prerequisite-provider'
          : sources[0].kind === 'craft-item'
            ? 'craft-item-objective'
          : 'acquire-item-objective',
      task_id: taskId,
      target: objective.target,
      source: sources[0],
      provider_task_ids: sources[0].providers?.map((provider) => provider.task_id) ?? [],
    };
  }
  if (objective.kind === 'interact' || objective.kind === 'scripted') {
    const graph = acquisitionGraph?.graph ?? acquisitionGraph;
    const allowedKinds = objective.kind === 'interact'
      ? new Set(['world-interaction'])
      : new Set(['world-interaction', 'scripted-combat']);
    const sources = (graph?.[taskId]?.[objective.target] ?? [])
      .filter((source) => allowedKinds.has(source.kind));
    if (sources.length !== 1) {
      return {
        kind: 'blocked',
        reason: sources.length === 0
          ? 'missing-scripted-objective-source'
          : 'ambiguous-scripted-objective-source',
        task_id: taskId,
        target: objective.target,
        source_count: sources.length,
      };
    }
    return {
      kind: objective.kind === 'interact' ? 'world-interaction-objective' : 'scripted-objective',
      task_id: taskId,
      target: objective.target,
      source: sources[0],
    };
  }
  if (objective.kind === 'talk') {
    return { kind: 'talk-objective', task_id: taskId, npc_candidates: [objective.target] };
  }
  if (objective.kind === 'travel') {
    return { kind: 'travel-objective', task_id: taskId, target: objective.target };
  }
  return {
    kind: 'blocked',
    reason: 'unsupported-objective-kind',
    task_id: taskId,
    objective_kind: objective.kind,
    target: objective.target,
  };
}

function implicitCombatAction(taskId, render, acquisitionGraph) {
  const sourceVariable = render.task_variables?.[taskId];
  if (!Number.isInteger(sourceVariable)) return null;
  const gates = (acquisitionGraph?.implicit_combat?.[taskId] ?? [])
    .filter((gate) => gate.source_variable === sourceVariable);
  const liveGates = gates.filter((gate) => (render.entities ?? []).some((entity) =>
    entity.name === gate.target
      && entity.hp > 0
      && (entity.kind === 'enemy' || entity.actor_class === 'monster')));
  if (liveGates.length === 0) return null;
  if (liveGates.length > 1) {
    return {
      kind: 'blocked',
      reason: 'ambiguous-implicit-scripted-combat-gate',
      task_id: taskId,
      targets: liveGates.map((gate) => gate.target),
      source_variable: sourceVariable,
    };
  }
  return {
    kind: 'combat-objective',
    task_id: taskId,
    target: liveGates[0].target,
    source: liveGates[0],
  };
}

function sourceItemUseAction(task, observed, render, acquisitionGraph) {
  const availableItems = new Set(
    (render.inventory_state?.bag ?? [])
      .filter((item) => (item.quantity ?? 0) > 0)
      .map((item) => item.name),
  );
  const eligibleTargets = new Set(
    (task.steps ?? [])
      .filter((step) => step.index <= observed.step_index)
      .flatMap((step) => step.requirements ?? [])
      .map((requirement) => requirement.name),
  );
  const graph = acquisitionGraph?.graph ?? acquisitionGraph;
  const candidates = [...eligibleTargets]
    .filter((target) => availableItems.has(target))
    .flatMap((target) => (graph?.[task.id]?.[target] ?? [])
      .filter((source) => source.use_effect != null)
      .map((source) => ({ target, source })));
  if (candidates.length === 0) return null;
  if (candidates.length > 1) {
    return {
      kind: 'blocked',
      reason: 'ambiguous-source-item-use',
      task_id: task.id,
      item_names: candidates.map((candidate) => candidate.target),
    };
  }
  return {
    kind: 'use-task-item',
    task_id: task.id,
    item_name: candidates[0].target,
    source: candidates[0].source,
    expected_effect: candidates[0].source.use_effect,
  };
}

function inventoryQuantity(render, itemName) {
  return (render?.inventory_state?.bag ?? [])
    .filter((item) => item.name === itemName)
    .reduce((total, item) => total + (item.quantity ?? 0), 0);
}

function teamRoleBranchAction({
  taskId,
  acquisitionGraph,
  render,
  actorGender,
  partnerRender,
  partnerGender,
}) {
  const contract = acquisitionGraph?.role_branches?.[taskId];
  if (!contract) return null;
  const members = [
    { role: 'primary', gender: actorGender, render },
    { role: 'partner', gender: partnerGender, render: partnerRender },
  ].filter((member) => member.render != null && member.gender != null);
  const memberByGender = new Map(members.map((member) => [member.gender, member]));
  if (memberByGender.size !== Object.keys(contract.actors ?? {}).length) {
    return {
      kind: 'blocked',
      reason: 'source-team-role-branch-members-absent',
      task_id: taskId,
      required_genders: Object.keys(contract.actors ?? {}),
      observed_genders: [...memberByGender.keys()],
    };
  }

  const stateFor = (gender) => {
    const member = memberByGender.get(gender);
    const observed = (member.render.tasks ?? []).find((task) => task.title === taskId);
    return {
      ...member,
      observed,
      sourceVariable: member.render.task_variables?.[taskId]
        ?? (observed == null ? null : 0),
    };
  };
  const states = Object.fromEntries(
    Object.keys(contract.actors).map((gender) => [gender, stateFor(gender)]),
  );

  // The male half must first complete its source collection gate. This keeps
  // the shared final SetTeamLog from firing while one role is still at zero.
  for (const gender of ['male', 'female']) {
    const branch = contract.actors[gender];
    const state = states[gender];
    const stage = branch.source_variables?.[String(state.sourceVariable)];
    if (!stage) continue;
    if (stage.actor_must_be_primary === true && state.role !== 'primary') continue;
    if (stage.kind === 'visit-provider') {
      return {
        kind: 'team-role-visit-provider',
        task_id: taskId,
        role: state.role,
        actor_gender: gender,
        source_variable: state.sourceVariable,
        provider: stage.provider,
      };
    }
    if (stage.kind === 'collect-items-and-visit-provider') {
      const missing = stage.requirements.find((requirement) =>
        inventoryQuantity(state.render, requirement.item_name) < requirement.required);
      if (missing) {
        return {
          kind: 'team-role-acquire-item',
          task_id: taskId,
          role: state.role,
          actor_gender: gender,
          source_variable: state.sourceVariable,
          target: missing.item_name,
          required: missing.required,
          progress: inventoryQuantity(state.render, missing.item_name),
          source: missing.acquisition,
        };
      }
      return {
        kind: 'team-role-visit-provider',
        task_id: taskId,
        role: state.role,
        actor_gender: gender,
        source_variable: state.sourceVariable,
        provider: stage.provider,
      };
    }
    if (stage.kind === 'acquire-script-items-and-visit-provider') {
      const missing = stage.requirements.find((requirement) =>
        inventoryQuantity(state.render, requirement.item_name) < requirement.required);
      if (missing) {
        return {
          kind: 'team-role-acquire-script-items',
          task_id: taskId,
          role: state.role,
          actor_gender: gender,
          source_variable: state.sourceVariable,
          requirements: stage.requirements.map((requirement) => ({
            ...requirement,
            progress: inventoryQuantity(state.render, requirement.item_name),
          })),
          provider: stage.acquisition_provider,
          offer: stage.acquisition_offer,
          cost: stage.cost,
          grant_evidence: stage.grant_evidence,
        };
      }
      return {
        kind: 'team-role-visit-provider',
        task_id: taskId,
        role: state.role,
        actor_gender: gender,
        source_variable: state.sourceVariable,
        provider: stage.provider,
      };
    }
    if (stage.kind === 'visit-provider-after-team-variable') {
      const teamReady = Object.values(states).every((member) =>
        Number(member.sourceVariable) >= stage.requires_both_source_variable);
      if (!teamReady) continue;
      return {
        kind: 'team-role-visit-provider',
        task_id: taskId,
        role: state.role,
        actor_gender: gender,
        source_variable: state.sourceVariable,
        provider: stage.provider,
        provider_policy: 'source-both-role-variable-gate',
      };
    }
    if (stage.kind === 'use-item-kill-and-visit-provider') {
      if (inventoryQuantity(state.render, stage.item_name) > 0) {
        return {
          kind: 'team-role-use-spawn-item',
          task_id: taskId,
          role: state.role,
          actor_gender: gender,
          source_variable: state.sourceVariable,
          item_name: stage.item_name,
          target: stage.target,
          spawn: stage.spawn,
        };
      }
      const liveTarget = (state.render.entities ?? []).find((entity) =>
        entity.name === stage.target && Number(entity.hp) > 0);
      if (liveTarget) {
        return {
          kind: 'team-role-combat',
          task_id: taskId,
          role: state.role,
          actor_gender: gender,
          source_variable: state.sourceVariable,
          target: stage.target,
          source: { kind: 'scripted-combat', spawn: stage.spawn },
        };
      }
      return {
        kind: 'team-role-visit-provider',
        task_id: taskId,
        role: state.role,
        actor_gender: gender,
        source_variable: state.sourceVariable,
        provider: stage.provider,
      };
    }
  }

  const femaleStage = contract.actors.female?.source_variables?.[
    String(states.female?.sourceVariable)
  ];
  if (femaleStage?.kind === 'finalize-team-at-provider'
    && states.male?.sourceVariable === femaleStage.requires_both_source_variable) {
    return {
      kind: 'team-role-visit-provider',
      task_id: taskId,
      role: states.female.role,
      actor_gender: 'female',
      source_variable: states.female.sourceVariable,
      provider: femaleStage.provider,
      provider_policy: 'source-opposite-role-team-finalization',
    };
  }
  return null;
}

export function nextMainStoryAction({
  catalogue,
  persona,
  actorGender = null,
  partnerRender = null,
  partnerGender = actorGender === 'female' ? 'male' : actorGender === 'male' ? 'female' : null,
  render,
  acquisitionGraph = {},
  dialogueIntent = null,
}) {
  const run = buildPersonaRun(catalogue, persona);
  const runById = new Map(run.map((task) => [task.id, task]));
  const plannedIds = run.map((task) => task.id);
  const observedById = new Map((render.tasks ?? []).map((task) => [task.title, task]));
  const completedIds = new Set(
    [...observedById].filter(([, task]) => COMPLETE_STATUSES.has(task.status)).map(([id]) => id),
  );
  const remainingIds = plannedIds.filter((id) => !completedIds.has(id));

  if (render.dialogue?.requires_response) {
    const sourceOffers = run.flatMap((task) => collectTaskOffers(task));
    return chooseDialogueAction(
      render.dialogue,
      remainingIds,
      dialogueIntent,
      sourceOffers,
    );
  }

  const active = run
    .map((task) => ({ task, observed: observedById.get(task.id) }))
    .find(({ observed }) => observed && !COMPLETE_STATUSES.has(observed.status));
  if (active) {
    const incompletePrerequisites = (active.task.prerequisite_tasks ?? [])
      .map((relationship) => {
        const canonical = runById.get(relationship.id);
        return canonical == null ? relationship : { ...canonical, ...relationship };
      })
      .filter((task) => !Number.isInteger(task.required_parent_step)
        || task.required_parent_step === active.observed.step_index)
      .filter((task) => !COMPLETE_STATUSES.has(observedById.get(task.id)?.status));
    if (incompletePrerequisites.length > 0) {
      const running = incompletePrerequisites
        .map((task) => ({ task, observed: observedById.get(task.id) }))
        .find(({ observed }) => observed != null);
      if (running) {
        const roleBranch = teamRoleBranchAction({
          taskId: running.task.id,
          acquisitionGraph,
          render,
          actorGender,
          partnerRender,
          partnerGender,
        });
        if (roleBranch) return roleBranch;
        const step = currentStep(running.task, running.observed);
        const incomplete = (running.observed.objectives ?? [])
          .find((objective) => objective.complete !== true
            && objective.progress < objective.required);
        if (incomplete) {
          const action = objectiveAction(running.task.id, incomplete, acquisitionGraph, render);
          const providers = (step?.npc_candidates ?? [])
            .filter((provider) => provider.npc_name === incomplete.target);
          return providers.length > 0 ? { ...action, providers } : action;
        }
        const implicitCombat = implicitCombatAction(
          running.task.id,
          render,
          acquisitionGraph,
        );
        if (implicitCombat) return implicitCombat;
        const sourceItemUse = sourceItemUseAction(
          running.task,
          running.observed,
          render,
          acquisitionGraph,
        );
        if (sourceItemUse) return sourceItemUse;
        const sourceRecipient = sourceStepRecipientAction(running.task, running.observed);
        if (sourceRecipient) return sourceRecipient;
        const sourceProgression = sourceVariableProgressionAction(
          running.task,
          render.task_variables?.[running.task.id],
        );
        if (sourceProgression) return sourceProgression;
        return {
          kind: 'navigate-to-turn-in',
          task_id: running.task.id,
          required_by: active.task.id,
          npc_candidates: step?.npc_names ?? [],
          providers: (step?.npc_candidates?.length ?? 0) > 0
            ? step.npc_candidates
            : (running.task.dialogue_candidates ?? []),
        };
      }
      const graph = acquisitionGraph?.graph ?? acquisitionGraph;
      const readyPrerequisites = incompletePrerequisites.filter((task) => {
        const rewardSources = Object.values(graph?.[task.id] ?? {})
          .flat()
          .filter((source) => source.kind === 'prerequisite-task-reward');
        return rewardSources.every((source) =>
          (source.providers ?? []).some((provider) => completedIds.has(provider.task_id)));
      });
      const offeredPrerequisites = readyPrerequisites.length > 0
        ? readyPrerequisites
        : incompletePrerequisites;
      const firstSourceStart = offeredPrerequisites.length > 0
        ? sourceStartProviders(offeredPrerequisites[0], actorGender)
        : null;
      if (firstSourceStart?.kind === 'automatic-dialogue') {
        return {
          kind: 'discover-task-start',
          allowed_task_ids: [offeredPrerequisites[0].id],
          provider_starts: [{
            task_id: offeredPrerequisites[0].id,
            providers: firstSourceStart.providers.map((provider) => ({
              ...provider,
              automatic_task_start: automaticStartLink(
                provider,
                offeredPrerequisites[0].id,
              ),
            })),
          }],
          required_by: active.task.id,
          provider_policy: 'source-script-task-start',
        };
      }
      return {
        kind: 'discover-task-offer',
        allowed_task_ids: offeredPrerequisites.map((task) => task.id),
        provider_offers: offeredPrerequisites.map((task) => ({
          task_id: task.id,
          providers: sourceOfferProviders(task, actorGender),
        })),
        required_by: active.task.id,
        provider_policy: 'source-offer-marker-or-story-elder',
      };
    }
    const incomplete = (active.observed.objectives ?? [])
      .find((objective) => objective.complete !== true && objective.progress < objective.required);
    const roleBranch = teamRoleBranchAction({
      taskId: active.task.id,
      acquisitionGraph,
      render,
      actorGender,
      partnerRender,
      partnerGender,
    });
    if (roleBranch) return roleBranch;
    const step = currentStep(active.task, active.observed);
    if (incomplete) {
      const action = objectiveAction(active.task.id, incomplete, acquisitionGraph, render);
      const providers = (step?.npc_candidates ?? [])
        .filter((provider) => provider.npc_name === incomplete.target);
      return providers.length > 0 ? { ...action, providers } : action;
    }
    const implicitCombat = implicitCombatAction(active.task.id, render, acquisitionGraph);
    if (implicitCombat) return implicitCombat;
    const sourceItemUse = sourceItemUseAction(
      active.task,
      active.observed,
      render,
      acquisitionGraph,
    );
    if (sourceItemUse) return sourceItemUse;
    const sourceRecipient = sourceStepRecipientAction(active.task, active.observed);
    if (sourceRecipient) return sourceRecipient;
    const sourceProgression = sourceVariableProgressionAction(
      active.task,
      render.task_variables?.[active.task.id],
    );
    if (sourceProgression) return sourceProgression;
    const currentGuard = sourceVariableCurrentGuardAction(
      active.task,
      render.task_variables?.[active.task.id],
    );
    if (currentGuard) return currentGuard;
    return {
      kind: 'navigate-to-turn-in',
      task_id: active.task.id,
      npc_candidates: step?.npc_names ?? [],
      providers: (step?.npc_candidates?.length ?? 0) > 0
        ? step.npc_candidates
        : (active.task.dialogue_candidates ?? []),
    };
  }

  if (remainingIds.length === 0) return { kind: 'run-complete', persona };
  // Source catalogue order groups tasks for review; it is not an executable
  // dependency order. The original talk scripts decide which offer is legal
  // from the current authoritative variables (for example 血图天月 gates
  // 仁心之祸 even though the latter appears first in the review catalogue).
  // Expose every remaining source-backed start so the runner can probe the
  // ordinary NPC dialogue surface and accept only an option the server
  // actually renders. Never infer or force a task variable here.
  const sourceBacked = run
    .filter((task) => !completedIds.has(task.id))
    .map((task) => ({ task, start: sourceStartProviders(task, actorGender) }))
    .filter(({ start }) => start.providers.length > 0);
  if (sourceBacked.length === 0) {
    return {
      kind: 'blocked',
      reason: 'no-source-backed-main-story-offer-remains',
      remaining_task_ids: remainingIds,
    };
  }
  return {
    kind: 'discover-task-source',
    allowed_task_ids: sourceBacked.map(({ task }) => task.id),
    provider_sources: sourceBacked.map(({ task, start }) => ({
      task_id: task.id,
      providers: start.providers.map((provider) => ({
        ...provider,
        ...(start.kind === 'automatic-dialogue' ? {
          automatic_task_start: automaticStartLink(provider, task.id),
        } : {}),
      })),
    })),
    provider_policy: 'server-rendered-currently-eligible-source-dialogue',
  };
}
