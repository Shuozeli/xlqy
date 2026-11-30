import assert from 'node:assert/strict';
import test from 'node:test';

import { scenarios } from './daily-loop-catalog.mjs';

test('first daily loop scenario preserves the complete source contract', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-01-clear-blood-butterflies');

  // Act
  const choices = scenario.steps
    .filter((step) => step.command === 'choose-option')
    .map((step) => step.text);
  const combat = scenario.steps.find((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(choices, [
    '开始下一步',
    '需要.',
    '清除赤血蝶',
    '愿意.',
    '开始下一步',
    '提交.',
  ]);
  assert.deepEqual(scenario.debugCombatShowcase, {
    map: '杭州城',
    name: '赤血蝶',
    x: 17200,
    y: 6309,
    count: 30,
  });
  assert.equal(combat.productionPopulation, undefined);
  assert.deepEqual(combat.route, [{ x: 17200, y: 6309 }]);
  assert.deepEqual(combat.objectives, [
    { kind: 'kill', target: '赤血蝶', progress: 30 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 40,
    exp: 450,
    numen: 0,
    fame: 0,
    items: [],
  });
  assert.ok(scenario.assertions.includes('task-cleared-after-reconnect'));
  assert.ok(!scenario.assertions.includes('task-persists-after-reconnect'));
});

test('second daily loop scenario preserves all four original flower objectives', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-02-clear-flower-demons');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');
  const choices = scenario.steps
    .filter((step) => step.command === 'choose-option')
    .map((step) => step.text);

  // Assert
  assert.ok(scenario);
  assert.deepEqual(choices, [
    '开始下一步',
    '需要.',
    '清除花妖',
    '接受',
    '开始下一步',
    '提交.',
  ]);
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '食人草', required: 10 },
    { kind: 'kill', target: '毒刺兰', required: 10 },
    { kind: 'kill', target: '食人花', required: 10 },
    { kind: 'kill', target: '血祭葵', required: 10 },
  ]);
  assert.deepEqual(
    combatSteps.map((step) => step.objectives[0]),
    [
      { kind: 'kill', target: '食人草', progress: 10 },
      { kind: 'kill', target: '毒刺兰', progress: 10 },
      { kind: 'kill', target: '食人花', progress: 10 },
      { kind: 'kill', target: '血祭葵', progress: 10 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 40,
    exp: 900,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('third daily loop scenario preserves all three original evil bee gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-03-eliminate-evil-bees');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');
  const choices = scenario.steps
    .filter((step) => step.command === 'choose-option')
    .map((step) => step.text);

  // Assert
  assert.ok(scenario);
  assert.deepEqual(choices, [
    '开始下一步',
    '需要.',
    '消灭恶蜂',
    '接受',
    '开始下一步',
    '提交.',
  ]);
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '毒蜂', required: 17 },
    { kind: 'kill', target: '剧毒蜂', required: 17 },
    { kind: 'kill', target: '杀人蜂', required: 17 },
  ]);
  assert.deepEqual(
    combatSteps.map((step) => step.objectives[0]),
    [
      { kind: 'kill', target: '毒蜂', progress: 17 },
      { kind: 'kill', target: '剧毒蜂', progress: 17 },
      { kind: 'kill', target: '杀人蜂', progress: 17 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 50,
    exp: 1_350,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('fourth daily loop scenario mirrors the source provider beside both ant gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-04-ant-infestation');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');
  const mapNavigation = scenario.steps.filter((step) =>
    step.command === 'navigate-to-map');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '杭州城',
    map: '天目山',
    name: '钟步庭',
    x: 4_384,
    y: 5_008,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '白蚂蚁', required: 25 },
    { kind: 'kill', target: '黑蚂蚁', required: 25 },
  ]);
  assert.deepEqual(
    combatSteps.map((step) => step.objectives[0]),
    [
      { kind: 'kill', target: '白蚂蚁', progress: 25 },
      { kind: 'kill', target: '黑蚂蚁', progress: 25 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 50,
    exp: 1_800,
    numen: 0,
    fame: 0,
    items: [],
  });
  assert.deepEqual(mapNavigation, []);
});

test('fifth daily loop scenario preserves the three original wolf gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-05-ecological-balance');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '土狼', required: 18 },
    { kind: 'kill', target: '影狼', required: 18 },
    { kind: 'kill', target: '白狼', required: 18 },
  ]);
  assert.deepEqual(
    combatSteps.map((step) => step.objectives[0]),
    [
      { kind: 'kill', target: '土狼', progress: 18 },
      { kind: 'kill', target: '影狼', progress: 18 },
      { kind: 'kill', target: '白狼', progress: 18 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 60,
    exp: 2_250,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('sixth daily loop scenario requires every original thief species', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-06-eliminate-thieves');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '杭州城',
    map: '仙霞岭秘道',
    name: '钟步庭',
    x: 10_500,
    y: 16_400,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '金匙盗贼', required: 15 },
    { kind: 'kill', target: '独眼盗贼', required: 15 },
    { kind: 'kill', target: '石锤盗贼', required: 15 },
    { kind: 'kill', target: '金锤盗贼', required: 15 },
  ]);
  assert.deepEqual(
    combatSteps.map((step) => step.objectives[0]),
    [
      { kind: 'kill', target: '金匙盗贼', progress: 15 },
      { kind: 'kill', target: '独眼盗贼', progress: 15 },
      { kind: 'kill', target: '石锤盗贼', progress: 15 },
      { kind: 'kill', target: '金锤盗贼', progress: 15 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 60,
    exp: 4_500,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('seventh daily loop scenario preserves all four original bat gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-07-bat-infestation');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '蝙蝠', required: 17 },
    { kind: 'kill', target: '飞天蝙蝠', required: 17 },
    { kind: 'kill', target: '吸血蝙蝠', required: 17 },
    { kind: 'kill', target: '幻影蝙蝠', required: 17 },
  ]);
  assert.deepEqual(
    combatSteps.map((step) => step.objectives[0]),
    [
      { kind: 'kill', target: '蝙蝠', progress: 17 },
      { kind: 'kill', target: '飞天蝙蝠', progress: 17 },
      { kind: 'kill', target: '吸血蝙蝠', progress: 17 },
      { kind: 'kill', target: '幻影蝙蝠', progress: 17 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 70,
    exp: 6_525,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('eighth daily loop scenario preserves all four original spider gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-08-herbalists-request');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '黑寡妇', required: 18 },
    { kind: 'kill', target: '多目狼蛛', required: 18 },
    { kind: 'kill', target: '水蓝妖蛛', required: 18 },
    { kind: 'kill', target: '金甲魔蛛', required: 18 },
  ]);
  assert.deepEqual(
    combatSteps.map((step) => step.objectives[0]),
    [
      { kind: 'kill', target: '黑寡妇', progress: 18 },
      { kind: 'kill', target: '多目狼蛛', progress: 18 },
      { kind: 'kill', target: '水蓝妖蛛', progress: 18 },
      { kind: 'kill', target: '金甲魔蛛', progress: 18 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 70,
    exp: 8_550,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('ninth daily loop scenario preserves all four original stone monster gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-09-stone-monsters-rampant');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '石藤怪', required: 20 },
    { kind: 'kill', target: '山妖', required: 20 },
    { kind: 'kill', target: '岩魔', required: 20 },
    { kind: 'kill', target: '火岩精', required: 20 },
  ]);
  assert.deepEqual(
    combatSteps.map((step) => step.objectives[0]),
    [
      { kind: 'kill', target: '石藤怪', progress: 20 },
      { kind: 'kill', target: '山妖', progress: 20 },
      { kind: 'kill', target: '岩魔', progress: 20 },
      { kind: 'kill', target: '火岩精', progress: 20 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 80,
    exp: 12_375,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('tenth daily loop scenario preserves both original poison frog gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-10-clear-poison-frogs');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '绿毒蛙', required: 35 },
    { kind: 'kill', target: '蓝毒蛙', required: 35 },
  ]);
  assert.deepEqual(
    combatSteps.map((step) => step.objectives[0]),
    [
      { kind: 'kill', target: '绿毒蛙', progress: 35 },
      { kind: 'kill', target: '蓝毒蛙', progress: 35 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 80,
    exp: 17_100,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('eleventh daily loop scenario preserves the original water-grass gate', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-11-fishermens-hardship');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '杭州城',
    map: '太湖湖底',
    name: '钟步庭',
    x: 9_568,
    y: 240,
  });
  assert.deepEqual(scenario.debugCombatShowcases, [{
    map: '太湖湖底',
    name: '水草',
    x: 9_952,
    y: 432,
    count: 50,
  }]);
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '水草', required: 50 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.objectives[0]), [
    { kind: 'kill', target: '水草', progress: 50 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 90,
    exp: 22_500,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('twelfth daily loop scenario preserves all four original snake gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-12-snake-calamity');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '眼镜蛇', required: 23 },
    { kind: 'kill', target: '蝮蛇', required: 23 },
    { kind: 'kill', target: '竹叶青', required: 23 },
    { kind: 'kill', target: '蟒蛇王', required: 23 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.objectives[0]), [
    { kind: 'kill', target: '眼镜蛇', progress: 23 },
    { kind: 'kill', target: '蝮蛇', progress: 23 },
    { kind: 'kill', target: '竹叶青', progress: 23 },
    { kind: 'kill', target: '蟒蛇王', progress: 23 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 90,
    exp: 29_250,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('thirteenth daily loop scenario preserves all four original skeleton gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-13-haunted-ruins');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '杭州城',
    map: '武夷山秘道',
    name: '钟步庭',
    x: 7_968,
    y: 3_344,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '拾骨骷髅', required: 25 },
    { kind: 'kill', target: '流星骷髅', required: 25 },
    { kind: 'kill', target: '鬼火骷髅', required: 25 },
    { kind: 'kill', target: '暗灵恶骨', required: 25 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.objectives[0]), [
    { kind: 'kill', target: '拾骨骷髅', progress: 25 },
    { kind: 'kill', target: '流星骷髅', progress: 25 },
    { kind: 'kill', target: '鬼火骷髅', progress: 25 },
    { kind: 'kill', target: '暗灵恶骨', progress: 25 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 100,
    exp: 36_900,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('fourteenth daily loop scenario starts the original Jiangling provider contract', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-14-dog-demons');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');
  const acceptedChoice = scenario.steps.find((step) => step.text === '愿意.');
  const providerWalks = scenario.steps.filter((step) =>
    step.command === 'walk-to' && step.x === 18_983 && step.y === 15_718);

  // Assert
  assert.ok(scenario);
  assert.equal(
    scenario.debugDialogueShowcase,
    undefined,
    'a provider already on its source map must not be duplicated because CheckNpcPos uses the first exact-name row',
  );
  assert.equal(providerWalks.length, 2, 'offer and turn-in use the original source NPC anchor');
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '狼犬妖', required: 13 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.objectives[0]), [
    { kind: 'kill', target: '狼犬妖', progress: 13 },
  ]);
  assert.deepEqual(acceptedChoice, {
    command: 'choose-option',
    text: '愿意.',
    match: 'exact',
    maxResponses: 24,
  });
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 620,
    exp: 41_850,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('fifteenth daily loop scenario preserves the original Wuling scorpion contract', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-15-scorpion-trouble');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');
  const acceptedChoice = scenario.steps.find((step) => step.text === '接受');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '武陵源',
    name: '钟步修',
    x: 13_664,
    y: 5_808,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '野蝎子', required: 14 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.objectives[0]), [
    { kind: 'kill', target: '野蝎子', progress: 14 },
  ]);
  assert.deepEqual(acceptedChoice, {
    command: 'choose-option',
    text: '接受',
    match: 'exact',
    maxResponses: 24,
  });
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 650,
    exp: 43_550,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('sixteenth daily loop scenario preserves every original Tongbai leopard gate', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-16-leopard-bandits');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '桐柏山',
    name: '钟步修',
    x: 9_280,
    y: 14_928,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '白豹', required: 4 },
    { kind: 'kill', target: '黑豹', required: 4 },
    { kind: 'kill', target: '影豹', required: 4 },
    { kind: 'kill', target: '花斑豹', required: 4 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.objectives[0]), [
    { kind: 'kill', target: '白豹', progress: 4 },
    { kind: 'kill', target: '黑豹', progress: 4 },
    { kind: 'kill', target: '影豹', progress: 4 },
    { kind: 'kill', target: '花斑豹', progress: 4 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 9_056, y: 14_608 },
    { x: 10_144, y: 14_608 },
    { x: 9_056, y: 15_216 },
    { x: 10_144, y: 15_088 },
  ]);
  assert.deepEqual(
    scenario.debugCombatShowcases.map(({ name, x, y, count }) => ({ name, x, y, count })),
    [
      { name: '白豹', x: 9_056, y: 14_608, count: 4 },
      { name: '黑豹', x: 10_144, y: 14_608, count: 4 },
      { name: '影豹', x: 9_056, y: 15_216, count: 4 },
      { name: '花斑豹', x: 10_144, y: 15_088, count: 4 },
    ],
  );
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 700,
    exp: 47_250,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('seventeenth daily loop scenario preserves every original Wushan bear gate', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-17-bear-trouble');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '巫山',
    name: '钟步修',
    x: 15_136,
    y: 7_120,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '黑熊', required: 5 },
    { kind: 'kill', target: '白熊', required: 5 },
    { kind: 'kill', target: '灰熊', required: 5 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 15_200, y: 6_736 },
    { x: 16_544, y: 6_736 },
    { x: 15_904, y: 7_440 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 730,
    exp: 49_500,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('eighteenth daily loop scenario preserves every original Dongting crocodile gate', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-18-crocodile-plague');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '洞庭湖',
    name: '钟步修',
    x: 11_872,
    y: 9_424,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '猛鳄', required: 4 },
    { kind: 'kill', target: '食人鳄', required: 4 },
    { kind: 'kill', target: '绿皮鳄', required: 4 },
    { kind: 'kill', target: '独角妖鳄', required: 4 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 16_608, y: 9_392 },
    { x: 17_312, y: 9_392 },
    { x: 16_608, y: 9_744 },
    { x: 17_312, y: 9_744 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 840,
    exp: 65_250,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('nineteenth daily loop scenario preserves every original Wudang plant gate', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-19-wudang-weeding');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '武当山',
    name: '钟步修',
    x: 12_064,
    y: 2_288,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '古木精', required: 4 },
    { kind: 'kill', target: '走路草', required: 4 },
    { kind: 'kill', target: '麦草精', required: 4 },
    { kind: 'kill', target: '野菊精', required: 4 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 12_640, y: 2_320 },
    { x: 13_536, y: 2_320 },
    { x: 12_640, y: 2_992 },
    { x: 13_536, y: 2_992 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 810,
    exp: 61_650,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('twentieth daily loop scenario preserves both original Hengshan kill gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-20-tiger-clan-confusion');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '衡山',
    name: '钟步修',
    x: 3_200,
    y: 11_392,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '羊头妖人', required: 8 },
    { kind: 'kill', target: '土匪', required: 8 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 3_776, y: 11_616 },
    { x: 4_608, y: 12_000 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 800,
    exp: 59_850,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('twenty-first daily loop scenario preserves every original cave monster gate', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-21-traveller-path');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '桐柏山秘道',
    name: '钟步修',
    x: 12_544,
    y: 10_048,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '狼牙猪妖', required: 3 },
    { kind: 'kill', target: '白猪妖', required: 3 },
    { kind: 'kill', target: '黑猪妖', required: 3 },
    { kind: 'kill', target: '黑狼妖', required: 3 },
    { kind: 'kill', target: '双斧猪妖', required: 3 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 11_520, y: 9_856 },
    { x: 13_696, y: 9_920 },
    { x: 12_160, y: 10_560 },
    { x: 14_592, y: 10_240 },
    { x: 10_752, y: 10_304 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 0,
    exp: 68_400,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('twenty-second daily loop scenario preserves both original elephant gates', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-22-wushan-elephant-extermination');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '巫山秘道',
    name: '钟步修',
    x: 12_301,
    y: 5_673,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '石锤象魔', required: 7 },
    { kind: 'kill', target: '大力象魔', required: 7 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 11_894, y: 5_490 },
    { x: 12_725, y: 5_929 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 810,
    exp: 61_650,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('twenty-third daily loop scenario preserves every original lake monster gate', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-23-dongting-lake-monsters');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '洞庭湖底',
    name: '钟步修',
    x: 13_152,
    y: 9_712,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '金鱼妖', required: 4 },
    { kind: 'kill', target: '青鱼妖', required: 4 },
    { kind: 'kill', target: '巡湖虾兵', required: 4 },
    { kind: 'kill', target: '绿毛水龟', required: 4 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 14_048, y: 10_160 },
    { x: 16_224, y: 11_184 },
    { x: 13_600, y: 12_528 },
    { x: 11_424, y: 11_440 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 790,
    exp: 60_300,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('twenty-fourth daily loop scenario preserves every original wandering-dead gate', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-24-release-the-dead');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '武当山洞',
    name: '钟步修',
    x: 12_832,
    y: 9_616,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '游魂', required: 5 },
    { kind: 'kill', target: '无头行尸', required: 5 },
    { kind: 'kill', target: '石化僵尸', required: 5 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 11_808, y: 9_328 },
    { x: 9_632, y: 10_352 },
    { x: 7_456, y: 11_376 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 810,
    exp: 61_650,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('twenty-fifth daily loop scenario preserves every original bone-tempering gate', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-25-temper-the-bones');

  // Act
  const combatSteps = scenario.steps.filter((step) =>
    step.command === 'complete-combat-objectives');

  // Assert
  assert.ok(scenario);
  assert.deepEqual(scenario.debugDialogueShowcase, {
    sourceMap: '江陵府',
    map: '衡山山洞',
    name: '钟步修',
    x: 12_832,
    y: 9_616,
  });
  assert.deepEqual(scenario.expectedObjectives, [
    { kind: 'kill', target: '无头战甲魔', required: 4 },
    { kind: 'kill', target: '白骨女妖', required: 4 },
    { kind: 'kill', target: '石皮鬼煞', required: 4 },
    { kind: 'kill', target: '凶鬼屠魔', required: 4 },
  ]);
  assert.deepEqual(combatSteps.map((step) => step.route[0]), [
    { x: 13_728, y: 10_064 },
    { x: 11_296, y: 9_776 },
    { x: 8_928, y: 9_264 },
    { x: 6_624, y: 10_096 },
  ]);
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 860,
    exp: 68_400,
    numen: 0,
    fame: 0,
    items: [],
  });
});

test('shared daily loop scenario earns the tenth completion before reward and next-day reset', () => {
  // Arrange
  const scenario = scenarios.find((candidate) =>
    candidate.id === 'daily-loop-shared-limit-special-reset');

  // Act
  const choices = scenario.steps
    .filter((step) => step.command === 'choose-option')
    .map((step) => step.text);
  const clockSteps = scenario.steps.filter((step) =>
    step.command === 'advance-clock' || step.command === 'set-unix-ms');

  // Assert
  assert.equal(scenario.expectedTaskId, '犬妖为祸');
  assert.equal(scenario.objectiveReachedCapture, 'shared-limit-tenth-ready');
  assert.deepEqual(scenario.expectedTurnInReward, {
    gold: 0,
    exp: 100_000,
    numen: 0,
    fame: 0,
    items: [{ name: '强化宝石', quantity: 2 }],
  });
  assert.equal(
    choices.filter((choice) => choice === '我是来领取每天10次的特殊奖励').length,
    2,
    'the browser must prove both the exact tenth claim and duplicate rejection',
  );
  assert.equal(
    choices.filter((choice) => choice === '犬妖为祸').length,
    2,
    'the same original task must be accepted before and after calendar reset',
  );
  assert.deepEqual(clockSteps, [
    { command: 'advance-clock', milliseconds: 60_000 },
    { command: 'set-unix-ms', unixMs: 1_788_451_200_000 },
    { command: 'advance-clock', milliseconds: 60_000 },
  ]);
  assert.ok(scenario.assertions.includes('expected-dialogues-at-captures'));
  assert.ok(scenario.assertions.includes('expected-chat-at-captures'));
});
