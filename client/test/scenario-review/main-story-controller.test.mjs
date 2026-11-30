import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';

import { mainStoryScenarios } from './main-story-catalog.mjs';
import {
  buildPersonaRun,
  nextMainStoryAction,
  scriptedProviderRouteKey,
  selectUnrelocatedScriptedProviderPoint,
  sourceStepRecipientAction,
} from './main-story-controller.mjs';

const catalogue = JSON.parse(await readFile(
  new URL('../../../data/tasks/main_story_e2e_catalogue.json', import.meta.url),
  'utf8',
));
const acquisitionGraph = JSON.parse(await readFile(
  new URL('../../../data/tasks/main_story_acquisition_graph.json', import.meta.url),
  'utf8',
));
const taskIr = JSON.parse(await readFile(
  new URL('../../../data/tasks/task_ir.json', import.meta.url),
  'utf8',
));

test('弦真 reward contract preserves source EXP and its capped observable delta', () => {
  // Arrange
  const scenario = mainStoryScenarios.find(
    (entry) => entry.id === 'main-story-13-xianzhen-concern',
  );
  const sourceScript = taskIr.server_scripts.find(
    (script) => script.virtual_path === '\\Task\\主线任务\\弦真之虑.txt',
  );

  // Act
  const sourceRewardCalls = sourceScript.instructions
    .filter((instruction) => instruction.op === 'host_call'
      && instruction.source_line >= 49
      && instruction.source_line <= 61)
    .map((instruction) => instruction.raw);

  // Assert
  assert.deepEqual(sourceRewardCalls, [
    'AddExp(8000)',
    'GiveGold(500)',
    'AddNumen(200)',
    'AddFame(10)',
    'GetProfession($Zy)',
    'GiveItem("浮云",1,1)',
    'GiveItem("荆棘",1,1)',
    'GiveItem("苍松",1,1)',
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 500,
    exp: 8_000,
    atStageCap: { level: 90, observableExp: 0 },
    numen: 200,
    fame: 10,
    items: [{ name: '苍松', quantity: 1 }],
  });
});

test('exact turn-in gold windows contain no walk that can cross source auto-repair', () => {
  // Arrange: AutoRepairItem (Assistant.cpp:977) runs 全部修理 every 600
  // callbacks while stopped, and natural SubEquipWear (GameMain.cpp:12268)
  // wears armour every ten online minutes, so a walk inside a gold window can
  // legitimately spend gold that the turn-in itself never charged.
  const windows = mainStoryScenarios.flatMap((scenario) => [
    ...(scenario.expectedTurnInCost == null ? [] : [{
      scenario,
      before: scenario.turnInCostBeforeCapture ?? 'zhu-ni-drops-ready-to-return',
      after: scenario.turnInCostAfterCapture ?? 'zhu-ni-items-and-gold-delivered',
    }]),
    ...(scenario.expectedItemConsumptions ?? []).map((expected) => ({
      scenario, before: expected.beforeCapture, after: expected.afterCapture,
    })),
  ]);

  // Act
  const walkingWindows = windows.filter(({ scenario, before, after }) => {
    const steps = scenario.steps ?? [];
    const start = steps.findIndex((step) => step.capture === before);
    const end = steps.findIndex((step) => step.capture === after);
    assert.ok(start >= 0 && end > start, `${scenario.id}: ${before} precedes ${after}`);
    return steps.slice(start, end).some((step) => step.command === 'walk-to'
      || step.command === 'acquire-task-drops'
      || step.command === 'complete-combat-objectives');
  }).map(({ scenario, before }) => `${scenario.id}:${before}`);

  // Assert
  assert.ok(windows.length >= 7);
  assert.deepEqual(walkingWindows, []);
});

test('two 55-task persona runs cover all 70 main-story tasks', () => {
  const immortal = buildPersonaRun(catalogue, 'immortal');
  const demon = buildPersonaRun(catalogue, 'demon');
  assert.equal(immortal.length, 55);
  assert.equal(demon.length, 55);
  assert.equal(new Set([...immortal, ...demon].map((task) => task.id)).size, 70);
});

test('two-provider exchange returns the second source step to its offer anchor', () => {
  const parent = catalogue.tasks.find((task) => task.id === '洗心先贤');
  const exchange = parent.prerequisite_tasks.find(
    (task) => task.id === '【启缘篇】情定终生',
  );
  const first = sourceStepRecipientAction(exchange, { step_index: 1 });
  assert.deepEqual(first.providers.map((provider) => provider.npc_name), ['丫鬟翠玉']);
  assert.equal(first.provider_policy, 'exact-current-source-step-non-offer-provider');

  const second = sourceStepRecipientAction(exchange, { step_index: 2 });
  assert.deepEqual(second.providers.map((provider) => provider.npc_name), ['李普']);
  assert.equal(second.provider_policy, 'exact-two-provider-return-to-offer-anchor');
});

test('current task text overrides the non-offer shortcut when it names one provider', () => {
  // Arrange
  const parent = catalogue.tasks.find((task) => task.id === '洗心先贤');
  const chivalry = parent.prerequisite_tasks.find(
    (task) => task.id === '【启缘篇】行侠仗义',
  );
  const observed = {
    step_index: 2,
    text: '真相大白，警告薛公子。',
  };

  // Act
  const action = sourceStepRecipientAction(chivalry, observed);

  // Assert
  assert.deepEqual(action.providers.map((provider) => provider.npc_name), ['薛公子']);
  assert.equal(action.provider_policy, 'unique-current-task-text-provider');
});

test('月色五香 review chain checkpoints every source role transition separately', () => {
  const moon = mainStoryScenarios.filter((scenario) =>
    scenario.id.startsWith('main-story-23-moon-'));
  assert.deepEqual(moon.map((scenario) => scenario.id), [
    'main-story-23-moon-male-ingredients',
    'main-story-23-moon-female-ingredients',
    'main-story-23-moon-male-blend',
    'main-story-23-moon-female-blend',
    'main-story-23-moon-male-turn-in',
    'main-story-23-moon-female-turn-in',
  ]);
  const controllerSteps = moon.map((scenario) =>
    scenario.steps.find((step) => step.command === 'run-main-story-controller'));
  assert.deepEqual(controllerSteps.map((step) => step.actorGender), [
    'male', 'female', 'male', 'female', 'male', 'female',
  ]);
  assert.deepEqual(controllerSteps.map((step) => step.untilSourceVariable ?? null), [
    2, 2, 3, 3, null, null,
  ]);
  assert.deepEqual(controllerSteps.map((step) => step.untilStatus), [
    '进行中', '进行中', '进行中', '进行中', '已完成', '已完成',
  ]);
});

test('dialogue selection fails closed when it cannot identify one planned task', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    render: { tasks: [], dialogue: { requires_response: true, options: ['随便看看', '离开'] } },
  });
  assert.equal(action.kind, 'blocked');
  assert.equal(action.reason, 'unmapped-main-story-dialogue');
});

test('kill objectives select the real combat controller', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    render: {
      tasks: [{
        title: '朱妮被劫', status: '进行中', step_index: 0,
        objectives: [{ kind: 'kill', target: '强盗', progress: 0, required: 10, complete: false }],
      }],
    },
  });
  assert.deepEqual(action, { kind: 'combat-objective', task_id: '朱妮被劫', target: '强盗' });
});

test('script-spawned kill objectives use the original item before combat', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '柳家大院', status: '进行中', step_index: 1,
        objectives: [{ kind: 'kill', target: '鬼魂', progress: 0, required: 1, complete: false }],
      }],
    },
  });
  assert.equal(action.kind, 'spawn-scripted-combat-objective');
  assert.equal(action.source.spawn_items[0].item_name, '凤烛');
  assert.deepEqual(
    action.source.spawn_items[0].spawns[0],
    {
      monster: '鬼魂', map: '杭州城', x: 10840, y: 8383,
      evidence: action.source.spawn_items[0].spawns[0].evidence,
    },
  );
});

test('item objectives require one authoritative acquisition source', () => {
  const render = {
    tasks: [{
      title: '朱妮被劫', status: '进行中', step_index: 0,
      objectives: [{ kind: 'item', target: '绸缎', progress: 0, required: 1, complete: false }],
    }],
  };
  assert.equal(nextMainStoryAction({ catalogue, persona: 'immortal', render }).reason,
    'missing-item-acquisition-source');
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    render,
    acquisitionGraph: { 朱妮被劫: { 绸缎: [{ kind: 'task-drop', monster: '强盗', denominator: 1 }] } },
  });
  assert.equal(action.kind, 'acquire-item-objective');
  assert.equal(action.source.monster, '强盗');
});

test('generated graph drives the real Zhu Ni bandit drop strategy', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'demon',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '朱妮被劫', status: '进行中', step_index: 0,
        objectives: [{ kind: 'item', target: '朱妮的包裹', progress: 0, required: 1, complete: false }],
      }],
    },
  });
  assert.equal(action.kind, 'acquire-item-objective');
  assert.equal(action.source.kind, 'task-drop');
  assert.deepEqual(action.source.targets.map((target) => target.monster), ['强盗']);
});

test('generated graph routes the live pheasant objective through source capture', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '捕捉山鸡', status: '进行中', step_index: 0,
        objectives: [{ kind: 'item', target: '山鸡', progress: 0, required: 1, complete: false }],
      }],
    },
  });
  assert.equal(action.kind, 'capture-item-objective');
  assert.equal(action.source.kind, 'capture-pet');
  assert.equal(action.source.skill_id, '生活/捕捉');
  assert.equal(action.source.targets[0].map, '杭州城');
});

test('world interaction objectives cannot accidentally select reset-to-zero evidence', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'demon',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '爱财如命', status: '进行中', step_index: 5,
        objectives: [{ kind: 'interact', target: '西门公告栏', progress: 0, required: 1, complete: false }],
      }],
    },
  });
  assert.equal(action.kind, 'world-interaction-objective');
  assert.equal(action.source.kind, 'world-interaction');
  assert.ok(action.source.triggers.every((trigger) => !trigger.raw.endsWith(',0)')));
});

test('active 洗心先贤 discovers its real source side-task gates before turn-in', () => {
  const task = catalogue.tasks.find((entry) => entry.id === '洗心先贤');
  assert.equal(task.prerequisite_tasks.length, 11);
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{ title: '洗心先贤', status: '进行中', step_index: 0, objectives: [] }],
    },
  });
  assert.equal(action.kind, 'discover-task-offer');
  assert.equal(action.required_by, '洗心先贤');
  assert.deepEqual(
    new Set(action.allowed_task_ids),
    new Set(task.prerequisite_tasks
      .map((entry) => entry.id)
      .filter((id) => id !== '【启缘篇】救死扶伤')),
  );
  const redAntOffer = action.provider_offers.find(
    (offer) => offer.task_id === '【启缘篇】红蚂蚁粉',
  );
  assert.deepEqual({
    ...redAntOffer.providers[0],
    task_offers: undefined,
  }, {
    ordinal: 0,
    npc_name: '冯老伯',
    map: '杭州城',
    x: 11040,
    y: 12592,
    spawn_id: 'npc-spawn/华东/杭州城/043',
    population_source: 'data/monsters/by_map.json',
    dialogue_source: 'data/dialogues/maps/杭州城/冯老伯.json',
    task_offers: undefined,
  });
  assert.equal(
    redAntOffer.providers[0].task_offers[0].accept_choice_text,
    '好,我这就去帮你找.',
  );
});

test('butterfly low-obstacle regression stops after one real controller action', () => {
  // Arrange
  const scenario = mainStoryScenarios.find((entry) =>
    entry.id === 'main-story-14-butterfly-dismount-probe');

  // Act
  const controller = scenario?.steps.find((step) =>
    step.command === 'run-main-story-controller');
  const mountStep = scenario?.steps.find((step) =>
    step.command === 'mount-for-navigation');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(mountStep, {
    command: 'mount-for-navigation',
    context: '赤血蝶低障碍回归',
  });
  assert.deepEqual(controller, {
    command: 'run-main-story-controller',
    persona: 'immortal',
    untilTaskId: '【启缘篇】救死扶伤',
    untilStatus: '已完成',
    maxActions: 1,
    stopAfterActionLimit: true,
    preferredPopulationTargetId: 'entity/npc-spawn/population/杭州城/赤血蝶/0233',
  });
  assert.deepEqual(scenario.expectedControllerEventKinds, [
    'combat-dismount-retreat-selected',
    'combat-dismount-retreat-probe',
    'combat-dismount-retreat-probe-succeeded',
    'combat-dismount-reapproach-succeeded',
    'main-story-controller-action-limit-reached',
  ]);
});

test('source-backed offer intent selects the audited acceptance branch', () => {
  const task = catalogue.tasks.find((entry) => entry.id === '洗心先贤');
  const prerequisite = task.prerequisite_tasks.find(
    (entry) => entry.id === '【启缘篇】红蚂蚁粉',
  );
  const offer = prerequisite.provider_candidates[0].task_offers[0];
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    dialogueIntent: { offer },
    render: {
      tasks: [{ title: '洗心先贤', status: '进行中', step_index: 1, objectives: [] }],
      dialogue: {
        requires_response: true,
        options: ['好,我这就去帮你找.', '蚂蚁?我最讨厌虫子,还是算了吧.'],
      },
    },
  });
  assert.equal(action.kind, 'dialogue-choice');
  assert.equal(action.choice_index, 0);
  assert.equal(action.task_id, '【启缘篇】红蚂蚁粉');
  assert.equal(action.reason, 'source-task-offer-acceptance');
});

test('parent turn-in accepts the uniquely source-mapped next main-story offer', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{ title: '洗心先贤', status: '进行中', step_index: 1, objectives: [] }],
      dialogue: {
        requires_response: true,
        options: ['正好，我可以试试!', '哇，这么恐怖!那我还是不要去了!'],
      },
    },
  });
  assert.equal(action.kind, 'dialogue-choice');
  assert.equal(action.choice_index, 0);
  assert.equal(action.task_id, '柳家大院');
  assert.equal(action.reason, 'unique-source-task-offer-acceptance');
  assert.equal(action.evidence.grant_command, 'AddTaskLog("柳家大院")');
});

test('active task uses an exact provider-scoped source progression choice', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{ title: '柳家大院', status: '进行中', step_index: 0, objectives: [] }],
      dialogue: {
        requires_response: true,
        options: ['好，没问题!', '我可没空哦，你自己找酒喝去吧!'],
      },
    },
    dialogueIntent: {
      progressionChoices: [{
        task_id: '柳家大院',
        choice_index: 0,
        choice_text: '好，没问题!',
        evidence: { transition_command: 'SetTaskVar($柳家大院,2)' },
      }],
    },
  });
  assert.equal(action.kind, 'dialogue-choice');
  assert.equal(action.choice_index, 0);
  assert.equal(action.reason, 'source-task-progression');
  assert.equal(action.evidence.transition_command, 'SetTaskVar($柳家大院,2)');
});

test('active 洗心先贤 prerequisite uses the ordinary objective controller', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'demon',
    acquisitionGraph: {
      '【启缘篇】红蚂蚁粉': {
        红蚂蚁粉: [{ kind: 'task-drop', targets: [{ monster: '红蚂蚁' }] }],
      },
    },
    render: {
      tasks: [
        { title: '洗心先贤', status: '进行中', step_index: 0, objectives: [] },
        {
          title: '【启缘篇】红蚂蚁粉', status: '进行中', step_index: 0,
          objectives: [{
            kind: 'item', target: '红蚂蚁粉', progress: 0, required: 5, complete: false,
          }],
        },
      ],
    },
  });
  assert.equal(action.kind, 'acquire-item-objective');
  assert.equal(action.task_id, '【启缘篇】红蚂蚁粉');
  assert.equal(action.source.targets[0].monster, '红蚂蚁');
});

test('cross-task prerequisite rewards defer their consumer until providers complete', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{ title: '洗心先贤', status: '进行中', step_index: 0, objectives: [] }],
    },
  });
  assert.equal(action.kind, 'discover-task-offer');
  assert.equal(action.allowed_task_ids.includes('【启缘篇】救死扶伤'), false);
  assert.equal(action.allowed_task_ids.includes('【启缘篇】东施借镜'), true);
  assert.equal(action.allowed_task_ids.includes('【启缘篇】消灭害虫'), true);
});

test('an already-active reward consumer redirects to a real provider task', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [
        { title: '洗心先贤', status: '进行中', step_index: 0, objectives: [] },
        {
          title: '【启缘篇】救死扶伤', status: '进行中', step_index: 0,
          objectives: [{
            kind: 'item', target: '止血散', progress: 0, required: 3, complete: false,
          }],
        },
      ],
    },
  });
  assert.equal(action.kind, 'complete-prerequisite-provider');
  assert.deepEqual(
    new Set(action.provider_task_ids),
    new Set(['【启缘篇】东施借镜', '【启缘篇】失而复得']),
  );
});

test('completed wash-heart prerequisites return to dialogue-indexed Shiwuzun', () => {
  const washHeart = catalogue.tasks.find((entry) => entry.id === '洗心先贤');
  const completedPrerequisites = washHeart.prerequisite_tasks.map((entry) => ({
    title: entry.id,
    status: '已完成',
    step_index: entry.completion_steps,
    objectives: [],
  }));
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [
        { title: '洗心先贤', status: '进行中', step_index: 1, objectives: [] },
        ...completedPrerequisites,
      ],
    },
  });
  assert.equal(action.kind, 'navigate-to-turn-in');
  assert.equal(action.task_id, '洗心先贤');
  assert.ok(action.providers.some((provider) =>
    provider.npc_name === '释武尊' && provider.map === '杭州城'));
});

test('an idle run exposes every remaining source-backed task for runtime discovery', () => {
  const completedThroughLiu = [
    // The production checkpoint intentionally omits the implicit 序言 record;
    // idle discovery must skip tasks that have no source-backed offer.
    '仙侣起程', '仙霞接人', '弦真之虑', '捕捉山鸡', '收服花魔',
    '月光宝盒', '朱妮被劫', '河东母狮', '治伤白药', '柳家大院', '洗心先贤',
  ].map((title) => ({ title, status: '已完成', step_index: 99, objectives: [] }));
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: { tasks: completedThroughLiu },
  });
  assert.equal(action.kind, 'discover-task-source');
  assert.equal(action.allowed_task_ids.includes('杭州画舫'), true);
  assert.equal(action.allowed_task_ids.includes('仁心之祸'), true);
  const paintedBoat = action.provider_sources.find((entry) => entry.task_id === '杭州画舫');
  assert.equal(paintedBoat.providers.length, 1);
  const provider = paintedBoat.providers[0];
  assert.equal(provider.npc_name, '小青');
  assert.equal(provider.map, '杭州城');
  assert.equal(provider.task_offers[0].accept_choice_text,
    '年画这东西到处都有，我帮你去找几张!');
});

test('runtime discovery preserves source AddTaskLog evidence without a choice offer', () => {
  const run = buildPersonaRun(catalogue, 'immortal');
  const targetIndex = run.findIndex((task) => task.id === '灵隐妖僧');
  const completed = run.slice(0, targetIndex).map((task) => ({
    title: task.id,
    status: '已完成',
    step_index: task.completion_steps,
    objectives: [],
  }));
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: { tasks: completed },
  });
  assert.equal(action.kind, 'discover-task-source');
  assert.equal(action.allowed_task_ids.includes('灵隐妖僧'), true);
  assert.equal(
    action.provider_policy,
    'server-rendered-currently-eligible-source-dialogue',
  );
  const provider = action.provider_sources
    .find((entry) => entry.task_id === '灵隐妖僧').providers[0];
  assert.equal(provider.npc_name, '柳如烟');
  assert.equal(provider.map, '杭州城');
  assert.equal(provider.automatic_task_start.command, 'AddTaskLog("灵隐妖僧")');
});

test('runtime discovery follows 马致远 RunTask into the 魔种初踪 task-log grant', () => {
  const run = buildPersonaRun(catalogue, 'immortal');
  const completed = run
    .filter((task) => task.id === '玉剑青桐')
    .map((task) => ({
      title: task.id,
      status: '已完成',
      step_index: task.completion_steps,
      objectives: [],
    }));
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: { tasks: completed },
  });
  assert.equal(action.kind, 'discover-task-source');
  assert.equal(action.allowed_task_ids.includes('魔种初踪'), true);
  const provider = action.provider_sources
    .find((entry) => entry.task_id === '魔种初踪').providers[0];
  assert.equal(provider.npc_name, '马致远');
  assert.equal(provider.map, '杭州城');
  assert.equal(provider.task_offers[0].accept_choice_text, '好的，我马上去');
  assert.equal(
    provider.task_offers[0].evidence.grant_command,
    'RunTask("\\Task\\主线任务\\给原界珠.txt")',
  );
});

test('魔种初踪 uses the granted 原界珠 before any ordinary map route', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '魔种初踪',
        status: '进行中',
        step_index: 1,
        objectives: [],
      }],
      task_variables: { 魔种初踪: 2 },
      inventory_state: {
        bag: [{ index: 7, name: '原界珠', quantity: 1 }],
      },
    },
  });
  assert.equal(action.kind, 'use-task-item');
  assert.equal(action.task_id, '魔种初踪');
  assert.equal(action.item_name, '原界珠');
  assert.deepEqual(
    {
      itemScript: action.expected_effect.item_script,
      map: action.expected_effect.map,
      x: action.expected_effect.x,
      y: action.expected_effect.y,
    },
    {
      itemScript: '\\Task\\物品\\原界珠.txt',
      map: '七星洞',
      x: 1243,
      y: 7393,
    },
  );
});

test('魔种初踪 resolves 香皂 through audited task drops and the original recipe', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '魔种初踪',
        status: '进行中',
        step_index: 4,
        objectives: [{
          kind: 'item',
          target: '香皂',
          progress: 0,
          required: 1,
          complete: false,
        }],
      }],
      task_variables: { 魔种初踪: 5 },
      inventory_state: { bag: [] },
    },
  });
  assert.equal(action.kind, 'craft-item-objective');
  assert.equal(action.task_id, '魔种初踪');
  assert.equal(action.target, '香皂');
  assert.equal(action.source.action, 9);
  assert.deepEqual(
    action.source.ingredients.map((ingredient) => ({
      item: ingredient.item_name,
      required: ingredient.required,
      monster: ingredient.acquisition.targets[0].monster,
    })),
    [
      { item: '香樟树叶', required: 10, monster: '食人花' },
      { item: '香料', required: 8, monster: '蜜蜂' },
    ],
  );
});

test('completed 魔种初踪 discovers the source-backed 太公垂钓 offer at 渔翁', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: ['玉剑青桐', '魔种初踪'].map((title) => ({
        title,
        status: '已完成',
        step_index: 99,
        objectives: [],
      })),
    },
  });
  assert.equal(action.kind, 'discover-task-source');
  assert.equal(action.allowed_task_ids.includes('太公垂钓'), true);
  const provider = action.provider_sources
    .find((entry) => entry.task_id === '太公垂钓').providers[0];
  assert.equal(provider.npc_name, '渔翁');
  assert.equal(provider.map, '杭州城');
  assert.equal(provider.x, 8800);
  assert.equal(provider.y, 12784);
  assert.equal(
    provider.task_offers[0].accept_choice_text,
    '好，<color=255,128,64>仙霞岭密道</color>这东西挺多的!',
  );
});

test('太公垂钓 acquires ten 百花酒 from all four audited tunnel thieves', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '太公垂钓',
        status: '进行中',
        step_index: 1,
        objectives: [{
          kind: 'item', target: '百花酒', progress: 0, required: 10, complete: false,
        }],
      }],
    },
  });
  assert.equal(action.kind, 'acquire-item-objective');
  assert.equal(action.task_id, '太公垂钓');
  assert.equal(action.source.kind, 'task-drop');
  assert.deepEqual(
    action.source.targets.map((target) => ({
      monster: target.monster,
      map: target.map,
      denominator: target.denominator,
      population: target.populations[0].population_count,
    })),
    [
      { monster: '独眼盗贼', map: '仙霞岭秘道', denominator: 3, population: 400 },
      { monster: '石锤盗贼', map: '仙霞岭秘道', denominator: 3, population: 400 },
      { monster: '金匙盗贼', map: '仙霞岭秘道', denominator: 3, population: 400 },
      { monster: '金锤盗贼', map: '仙霞岭秘道', denominator: 3, population: 400 },
    ],
  );
});

test('active 风花雪月 follows its source-guarded 太公垂钓 child before turn-in', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '风花雪月', status: '进行中', step_index: 0, objectives: [],
      }],
    },
  });
  assert.equal(action.kind, 'discover-task-offer');
  assert.deepEqual(action.allowed_task_ids, ['太公垂钓', '月色五香']);
  const provider = action.provider_offers
    .find((entry) => entry.task_id === '太公垂钓').providers[0];
  assert.equal(provider.npc_name, '渔翁');
  assert.equal(provider.map, '杭州城');
  assert.equal(provider.task_offers[0].task_id, '太公垂钓');
});

test('idle discovery does not mistake review order for source eligibility', () => {
  const run = buildPersonaRun(catalogue, 'immortal');
  const lingyinIndex = run.findIndex((task) => task.id === '灵隐妖僧');
  const completed = run.slice(0, lingyinIndex + 1).map((task) => ({
    title: task.id,
    status: '已完成',
    step_index: task.completion_steps,
    objectives: [],
  }));
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: { tasks: completed },
  });
  assert.equal(action.kind, 'discover-task-source');
  assert.equal(action.allowed_task_ids.includes('仁心之祸'), true);
  assert.equal(action.allowed_task_ids.includes('血图天月'), true);
  assert.ok(action.provider_sources.some((entry) =>
    entry.task_id === '仁心之祸'
      && entry.providers.some((provider) => provider.npc_name === '释武尊')));
  assert.ok(action.provider_sources.some((entry) =>
    entry.task_id === '血图天月'
      && entry.providers.some((provider) => provider.npc_name === '慧明方丈')));
});

test('血图天月 acquires all twenty fragments from audited 太湖 task drops', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '血图天月',
        status: '进行中',
        step_index: 0,
        objectives: [{
          kind: 'item', target: '天月血图残片', progress: 0, required: 20, complete: false,
        }],
      }],
    },
  });
  assert.equal(action.kind, 'acquire-item-objective');
  assert.equal(action.task_id, '血图天月');
  assert.equal(action.source.kind, 'task-drop');
  assert.deepEqual(
    action.source.targets.map((target) => ({
      monster: target.monster,
      map: target.map,
      denominator: target.denominator,
      population: target.populations[0].population_count,
    })),
    [
      { monster: '毒蟾蜍', map: '太湖', denominator: 10, population: 400 },
      { monster: '火蟾精', map: '太湖', denominator: 3, population: 10 },
      { monster: '癞蛤蟆', map: '太湖', denominator: 10, population: 400 },
      { monster: '绿毒蛙', map: '太湖', denominator: 10, population: 400 },
      { monster: '蓝毒蛙', map: '太湖', denominator: 10, population: 400 },
    ],
  );
});

test('太湖妖怪 talks to the original tourist spawner, then uses real combat', () => {
  for (const target of ['虾将', '蛙魔', '蟾蜍妖', '蟹魔将']) {
    const spawnAction = nextMainStoryAction({
      catalogue,
      persona: 'immortal',
      acquisitionGraph,
      render: {
        tasks: [{
          title: '太湖妖怪',
          status: '进行中',
          step_index: 0,
          objectives: [{
            kind: 'kill', target, progress: 0, required: 4, complete: false,
          }],
        }],
      },
    });
    assert.equal(spawnAction.kind, 'spawn-dialogue-scripted-combat-objective');
    assert.equal(spawnAction.task_id, '太湖妖怪');
    assert.equal(spawnAction.target, target);
    assert.equal(spawnAction.source.spawn_dialogues[0].npc_name, '游客');

    const combatAction = nextMainStoryAction({
      catalogue,
      persona: 'immortal',
      acquisitionGraph,
      render: {
        entities: [{
          id: `entity/npc-spawn/source-script/${target}/1`,
          name: target,
          hp: 1253,
        }],
        tasks: [{
          title: '太湖妖怪',
          status: '进行中',
          step_index: 0,
          objectives: [{
            kind: 'kill', target, progress: 0, required: 4, complete: false,
          }],
        }],
      },
    });
    assert.equal(combatAction.kind, 'combat-objective');
    assert.equal(combatAction.target, target);
    assert.equal(combatAction.completion_progress, 1);
    assert.equal(combatAction.source.spawn_dialogues[0].dialogue_script, '\\Talk\\太湖\\游客.txt');
  }
});

test('source task variables route 灵隐妖僧 through 小和尚 and both 慧清 phases', () => {
  const observed = {
    title: '灵隐妖僧',
    status: '进行中',
    // The original source log remains at zero across these two variable-only
    // transitions, so this deliberately cannot identify either provider.
    step_index: 0,
    objectives: [],
  };
  const monk = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: { tasks: [observed], task_variables: { 灵隐妖僧: 1 } },
  });
  assert.equal(monk.kind, 'navigate-to-turn-in');
  assert.equal(monk.providers[0].npc_name, '小和尚');
  assert.equal(monk.providers[0].map, '杭州城');

  const huiqing = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: { tasks: [observed], task_variables: { 灵隐妖僧: 2 } },
  });
  assert.equal(huiqing.kind, 'navigate-to-turn-in');
  assert.deepEqual(huiqing.providers.map((provider) => provider.npc_name), ['慧清']);

  const fight = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{ ...observed, step_index: 2 }],
      task_variables: { 灵隐妖僧: 3 },
      entities: [{
        name: '慧清的魔宠', kind: 'enemy', actor_class: 'monster', hp: 700,
      }],
    },
  });
  assert.equal(fight.kind, 'combat-objective');
  assert.equal(fight.target, '慧清的魔宠');
  assert.equal(fight.source.source_variable, 3);

  const afterFight = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{ ...observed, step_index: 2 }],
      task_variables: { 灵隐妖僧: 3 },
      entities: [],
    },
  });
  assert.equal(afterFight.kind, 'navigate-to-turn-in');
  assert.deepEqual(afterFight.providers.map((provider) => provider.npc_name), ['慧清']);
});

test('completed 南冥之戒 acquisition selects 马致远 from the exact current source guard', () => {
  const action = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [{
        title: '南湘之戒',
        status: '进行中',
        step_index: 3,
        objectives: [{
          kind: 'item', target: '南冥之戒', progress: 1, required: 1, complete: true,
        }],
      }],
      task_variables: { 南湘之戒: 4 },
    },
  });
  assert.equal(action.kind, 'navigate-to-turn-in');
  assert.equal(action.provider_policy, 'exact-current-source-variable-dialogue-guard');
  assert.deepEqual(action.providers.map((provider) => provider.npc_name), ['马致远']);
});

test('黄金玲珑 follows the recovered box, both scripted fights, and source turn-in', () => {
  const active = (stepIndex, objectives = []) => ({
    title: '黄金玲珑', status: '进行中', step_index: stepIndex, objectives,
  });
  const firstBox = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: { tasks: [active(1)], task_variables: { 黄金玲珑: 1 } },
  });
  assert.equal(firstBox.kind, 'navigate-to-turn-in');
  assert.equal(firstBox.providers[0].npc_name, '玲珑宝盒');
  assert.equal(firstBox.providers[0].map, '奇石洞');

  const key = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [active(2, [{
        kind: 'item', target: '黄金钥匙', progress: 0, required: 1, complete: false,
      }])],
      task_variables: { 黄金玲珑: 2 },
      entities: [{ name: '护宝小妖', kind: 'enemy', actor_class: 'monster', hp: 900 }],
    },
  });
  assert.equal(key.kind, 'acquire-item-objective');
  assert.equal(key.source.kind, 'task-drop');
  assert.equal(key.source.targets[0].monster, '护宝小妖');

  const secondBox = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [active(2, [{
        kind: 'item', target: '黄金钥匙', progress: 1, required: 1, complete: true,
      }])],
      task_variables: { 黄金玲珑: 2 },
    },
  });
  assert.equal(secondBox.kind, 'navigate-to-turn-in');
  assert.equal(secondBox.providers[0].npc_name, '玲珑宝盒');

  const shield = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [active(3, [{
        kind: 'item', target: '玲珑盾', progress: 0, required: 1, complete: false,
      }])],
      task_variables: { 黄金玲珑: 3 },
      entities: [{
        id: 'entity/npc-spawn/source-script/golden-box/001',
        name: '魔种慧清',
        kind: 'enemy',
        actor_class: 'monster',
        hp: 6000,
      }],
    },
  });
  assert.equal(shield.kind, 'acquire-item-objective');
  assert.equal(shield.source.kind, 'task-drop');
  assert.equal(shield.source.targets[0].monster, '魔种慧清');

  const turnIn = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [active(3, [{
        kind: 'item', target: '玲珑盾', progress: 1, required: 1, complete: true,
      }])],
      task_variables: { 黄金玲珑: 3 },
    },
  });
  assert.equal(turnIn.kind, 'navigate-to-turn-in');
  assert.equal(turnIn.providers[0].npc_name, '慧明方丈');
  assert.equal(turnIn.providers[0].map, '杭州城');
});

test('黄金玲珑 browser slice stops at source lifecycle completion before probing another offer', () => {
  const scenario = mainStoryScenarios.find(
    (candidate) => candidate.id === 'main-story-20-golden-box',
  );
  assert.ok(scenario);
  const controllerStep = scenario.steps.find(
    (step) => step.command === 'run-main-story-controller',
  );
  assert.deepEqual(
    {
      task: controllerStep.untilTaskId,
      status: controllerStep.untilStatus,
      completed: scenario.expectedCompletedTaskIds,
      active: scenario.expectedActiveTaskIds,
    },
    {
      task: '黄金玲珑',
      status: '已完成',
      completed: ['玉剑青桐', '魔种初踪', '黄金玲珑'],
      active: [],
    },
  );
});

test('太湖妖怪 browser slice requires source completion and an empty active-task set', () => {
  const scenario = mainStoryScenarios.find(
    (candidate) => candidate.id === 'main-story-21-taihu-monsters',
  );
  assert.ok(scenario);
  const controllerStep = scenario.steps.find(
    (step) => step.command === 'run-main-story-controller',
  );
  assert.deepEqual(
    {
      task: controllerStep.untilTaskId,
      status: controllerStep.untilStatus,
      completed: scenario.expectedCompletedTaskIds,
      active: scenario.expectedActiveTaskIds,
    },
    {
      task: '太湖妖怪',
      status: '已完成',
      completed: ['玉剑青桐', '魔种初踪', '黄金玲珑', '太湖妖怪'],
      active: [],
    },
  );
});

test('秋风鸿雁 follows all twelve source recipients in order before Hui明 turn-in', () => {
  const recipients = [
    [1, '龙文', '仙霞岭'],
    [2, '妙善', '天台山'],
    [3, '天涯', '天目山'],
    [4, '巧姑', '仙霞岭秘道'],
    [5, '方竹', '雁荡山'],
    [6, '王维', '太湖湖底'],
    [7, '红叶居士', '武夷山'],
    [8, '赵大侠', '奇石洞'],
    [9, '元元师太', '太湖'],
    [10, '文丑丑', '武夷山秘道'],
    [11, '浪翻云', '七星洞'],
    [12, '魔云上师', '花雨洞'],
    [13, '慧明方丈', '杭州城'],
  ];
  for (const [sourceVariable, npcName, map] of recipients) {
    const action = nextMainStoryAction({
      catalogue,
      persona: 'immortal',
      acquisitionGraph,
      render: {
        tasks: [{
          title: '秋风鸿雁', status: '进行中', step_index: sourceVariable, objectives: [],
        }],
        task_variables: { 秋风鸿雁: sourceVariable },
      },
    });
    assert.equal(action.kind, 'navigate-to-turn-in');
    assert.deepEqual(action.providers.map((provider) => [provider.npc_name, provider.map]), [
      [npcName, map],
    ]);
    if (sourceVariable <= 12) {
      assert.equal(action.provider_policy, 'exact-current-source-step-non-offer-provider');
    }
    if (npcName === '红叶居士') {
      assert.equal(
        action.providers[0].task_offers.some((offer) => offer.task_id === '红叶剑客'),
        true,
      );
    }
  }

  const scenario = mainStoryScenarios.find(
    (candidate) => candidate.id === 'main-story-22-autumn-letters',
  );
  assert.ok(scenario);
  const controllerStep = scenario.steps.find(
    (step) => step.command === 'run-main-story-controller',
  );
  assert.deepEqual(
    {
      task: controllerStep.untilTaskId,
      status: controllerStep.untilStatus,
      completed: scenario.expectedCompletedTaskIds,
      active: scenario.expectedActiveTaskIds,
    },
    {
      task: '秋风鸿雁',
      status: '已完成',
      completed: ['玉剑青桐', '魔种初踪', '黄金玲珑', '太湖妖怪', '秋风鸿雁'],
      active: [],
    },
  );
});

test('仁心之祸 unlocks its three main-story child tasks in parent-step order', () => {
  const run = buildPersonaRun(catalogue, 'immortal');
  const parentIndex = run.findIndex((task) => task.id === '仁心之祸');
  const completedPrefix = run.slice(0, parentIndex).map((task) => ({
    title: task.id, status: '已完成', step_index: task.completion_steps, objectives: [],
  }));
  const actionAt = (stepIndex, additionallyCompleted = []) => nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [
        ...completedPrefix,
        ...additionallyCompleted.map((title) => ({
          title, status: '已完成', step_index: 3, objectives: [],
        })),
        { title: '仁心之祸', status: '进行中', step_index: stepIndex, objectives: [] },
      ],
      task_variables: {},
    },
  });

  assert.deepEqual(actionAt(0).allowed_task_ids, ['元元师太']);
  assert.deepEqual(actionAt(1, ['元元师太']).allowed_task_ids, ['红叶剑客']);
  assert.deepEqual(
    actionAt(2, ['元元师太', '红叶剑客']).allowed_task_ids,
    ['奇人丑丑'],
  );
});

test('青炔火玉 automatic start selects the original provider for each actor gender', () => {
  const qing = catalogue.tasks.find((task) => task.id === '青炔火玉');
  const taigong = catalogue.tasks.find((task) => task.id === '太公垂钓');
  const completedBeforeTaigong = buildPersonaRun(catalogue, 'immortal')
    .slice(0, buildPersonaRun(catalogue, 'immortal').findIndex((task) => task.id === '太公垂钓'))
    .map((task) => ({
      title: task.id, status: '已完成', step_index: task.completion_steps, objectives: [],
    }));
  const render = {
    tasks: [
      ...completedBeforeTaigong,
      { title: taigong.id, status: '进行中', step_index: 2, objectives: [] },
      { title: '风花雪月', status: '已完成', step_index: 1, objectives: [] },
    ],
    task_variables: { 太公垂钓: 2 },
  };
  assert.ok(qing);

  const female = nextMainStoryAction({
    catalogue, persona: 'immortal', actorGender: 'female', acquisitionGraph, render,
  });
  assert.equal(female.kind, 'discover-task-start');
  assert.deepEqual(
    female.provider_starts[0].providers.map((provider) => provider.npc_name),
    ['文清'],
  );
  assert.equal(
    female.provider_starts[0].providers[0].automatic_task_start.actor_gender,
    'female',
  );

  const male = nextMainStoryAction({
    catalogue, persona: 'immortal', actorGender: 'male', acquisitionGraph, render,
  });
  assert.equal(male.kind, 'discover-task-offer');
  assert.deepEqual(
    male.provider_offers[0].providers.map((provider) => provider.npc_name),
    ['太公佑'],
  );
  assert.equal(male.provider_offers[0].providers[0].task_offers[0].actor_gender, 'male');
});

test('青炔火玉 team role controller drives both original actor branches', () => {
  const primaryTask = {
    title: '太公垂钓', status: '进行中', step_index: 2, objectives: [],
  };
  const qingTask = {
    title: '青炔火玉', status: '进行中', step_index: 1, objectives: [],
  };
  const actionFor = ({ femaleVar, maleVar, femaleBag = [], maleBag = [], femaleEntities = [] }) =>
    nextMainStoryAction({
      catalogue,
      persona: 'immortal',
      actorGender: 'female',
      acquisitionGraph,
      render: {
        tasks: [primaryTask, qingTask],
        task_variables: { 青炔火玉: femaleVar },
        inventory_state: { bag: femaleBag },
        entities: femaleEntities,
      },
      partnerRender: {
        tasks: [qingTask],
        task_variables: { 青炔火玉: maleVar },
        inventory_state: { bag: maleBag },
        entities: [],
      },
      partnerGender: 'male',
    });

  const startMale = actionFor({ femaleVar: 1, maleVar: 0 });
  assert.equal(startMale.kind, 'team-role-visit-provider');
  assert.equal(startMale.role, 'partner');
  assert.equal(startMale.provider.npc_name, '太公佑');

  const gatherMale = actionFor({ femaleVar: 1, maleVar: 1 });
  assert.equal(gatherMale.kind, 'team-role-acquire-item');
  assert.equal(gatherMale.role, 'partner');
  assert.equal(gatherMale.target, '葛根');
  assert.equal(gatherMale.required, 5);
  assert.equal(gatherMale.source.kind, 'source-gather');
  assert.equal(gatherMale.source.resource, '初级药草');

  const useFemaleItem = actionFor({
    femaleVar: 1,
    maleVar: 2,
    femaleBag: [{ name: '青炔玉', quantity: 1 }],
  });
  assert.equal(useFemaleItem.kind, 'team-role-use-spawn-item');
  assert.equal(useFemaleItem.role, 'primary');
  assert.equal(useFemaleItem.item_name, '青炔玉');
  assert.equal(useFemaleItem.target, '火精');

  const finishTeam = actionFor({ femaleVar: 2, maleVar: 2 });
  assert.equal(finishTeam.kind, 'team-role-visit-provider');
  assert.equal(finishTeam.role, 'primary');
  assert.equal(finishTeam.provider.npc_name, '太公佑');
  assert.equal(finishTeam.provider_policy, 'source-opposite-role-team-finalization');
});

test('月色五香 keeps each original ingredient and handoff branch on its active actor', () => {
  const parentTask = {
    title: '太公垂钓', status: '进行中', step_index: 2, objectives: [],
  };
  const moonTask = {
    title: '月色五香', status: '进行中', step_index: 1, objectives: [],
  };
  const renderFor = (variable, bag = []) => ({
    tasks: [parentTask, moonTask],
    task_variables: { 月色五香: variable },
    inventory_state: { bag },
    entities: [],
  });

  const maleCollection = nextMainStoryAction({
    catalogue,
    persona: 'demon',
    actorGender: 'male',
    acquisitionGraph,
    render: renderFor(1),
    partnerRender: renderFor(1),
    partnerGender: 'female',
  });
  assert.equal(maleCollection.kind, 'team-role-acquire-item');
  assert.equal(maleCollection.role, 'primary');
  assert.equal(maleCollection.target, '闭香草');
  assert.equal(maleCollection.source.kind, 'task-drop');

  const femalePurchase = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    actorGender: 'female',
    acquisitionGraph,
    render: renderFor(1),
    partnerRender: renderFor(2),
    partnerGender: 'male',
  });
  assert.equal(femalePurchase.kind, 'team-role-acquire-script-items');
  assert.equal(femalePurchase.role, 'primary');
  assert.equal(femalePurchase.provider.npc_name, '阴阳书生');
  assert.deepEqual(
    femalePurchase.requirements.map((requirement) => requirement.item_name),
    ['紫罗兰蕊', '幻梦晨露'],
  );
  assert.deepEqual(femalePurchase.cost, { gold: 100 });

  const femaleBlend = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    actorGender: 'female',
    acquisitionGraph,
    render: renderFor(2),
    partnerRender: renderFor(2),
    partnerGender: 'male',
  });
  assert.equal(femaleBlend.kind, 'team-role-visit-provider');
  assert.equal(femaleBlend.role, 'primary');
  assert.equal(femaleBlend.provider.npc_name, '杜十娘');
  assert.equal(femaleBlend.provider_policy, 'source-both-role-variable-gate');

  const femaleTurnIn = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    actorGender: 'female',
    acquisitionGraph,
    render: renderFor(3),
    partnerRender: renderFor(3),
    partnerGender: 'male',
  });
  assert.equal(femaleTurnIn.kind, 'team-role-visit-provider');
  assert.equal(femaleTurnIn.role, 'primary');
  assert.equal(femaleTurnIn.provider.npc_name, '渔翁');
});

test('十方之墓 runs the 乩童 transition before its source-spawned task drop', () => {
  const run = buildPersonaRun(catalogue, 'immortal');
  const tenIndex = run.findIndex((task) => task.id === '十方之墓');
  const completedPrefix = run.slice(0, tenIndex).map((task) => ({
    title: task.id,
    status: '已完成',
    step_index: task.completion_steps,
    objectives: [],
  }));
  const completedChildren = ['天香毛囊', '断龙之石', '采集仙芝'].map((title) => ({
    title,
    status: '已完成',
    step_index: catalogue.tasks.find((task) => task.id === title).completion_steps,
    objectives: [],
  }));
  const stepZero = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: {
      tasks: [
        ...completedPrefix,
        { title: '十方之墓', status: '进行中', step_index: 0, objectives: [] },
      ],
      task_variables: { 十方之墓: 1 },
    },
  });
  assert.equal(stepZero.kind, 'navigate-to-turn-in');
  assert.deepEqual(stepZero.providers.map((provider) => provider.npc_name), ['乩童']);
  assert.equal(stepZero.provider_policy, 'exact-next-source-variable-dialogue-link');

  const renderAtSpawn = (entities = []) => ({
    tasks: [
      ...completedPrefix,
      ...completedChildren,
      {
        title: '十方之墓',
        status: '进行中',
        step_index: 1,
        objectives: [{
          kind: 'item', target: '封印的元神', progress: 0, required: 1, complete: false,
        }],
      },
    ],
    task_variables: { 十方之墓: 2 },
    inventory_state: { bag: [] },
    entities,
  });
  const spawn = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: renderAtSpawn(),
  });
  assert.equal(spawn.kind, 'spawn-scripted-task-drop');
  assert.equal(spawn.monster, '变异的慧清');
  assert.deepEqual(spawn.providers.map((provider) => provider.npc_name), ['乩童']);

  const fight = nextMainStoryAction({
    catalogue,
    persona: 'immortal',
    acquisitionGraph,
    render: renderAtSpawn([{
      id: 'entity/npc-spawn/source-script/ten-tombs/001',
      name: '变异的慧清',
      hp: 100,
    }]),
  });
  assert.equal(fight.kind, 'acquire-item-objective');
  assert.equal(fight.source.kind, 'task-drop');
  assert.equal(fight.source.targets[0].monster, '变异的慧清');
});

test('scripted provider routing never reuses a spawn relocated by RandomNpcPos', () => {
  const route = [
    { x: 100, y: 200, targetId: 'entity/npc-spawn/游客/0001' },
    { x: 300, y: 400, targetId: 'entity/npc-spawn/游客/0002' },
    { x: 500, y: 600, targetId: 'entity/npc-spawn/游客/0003' },
  ];
  const relocated = new Set();
  const first = selectUnrelocatedScriptedProviderPoint(route, relocated, '太湖', '游客');
  assert.deepEqual(first, route[0]);
  relocated.add(scriptedProviderRouteKey('太湖', '游客', first));
  assert.deepEqual(
    selectUnrelocatedScriptedProviderPoint(route, relocated, '太湖', '游客'),
    route[1],
  );
  relocated.add(scriptedProviderRouteKey('太湖', '游客', route[1]));
  relocated.add(scriptedProviderRouteKey('太湖', '游客', route[2]));
  assert.equal(
    selectUnrelocatedScriptedProviderPoint(route, relocated, '太湖', '游客'),
    null,
  );
});
