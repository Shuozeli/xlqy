const routeDefaults = {
  command: 'advance-until-npc-visible',
  maxAdvanceMs: 1_200_000,
  advanceEveryMs: 1_000,
  allowMountFallback: true,
  navigationRecovery: true,
};

function talkNpc(name, x, y, label, choiceText = null) {
  return [
    { command: 'mount-for-navigation', context: name },
    { command: 'walk-to', x, y },
    { ...routeDefaults, name },
    { command: 'approach-npc', name },
    { command: 'advance-until-dialogue-open', maxAdvanceMs: 180_000, advanceEveryMs: 250 },
    ...(choiceText == null ? [] : [
      { command: 'choose-option', text: choiceText, match: 'exact', maxResponses: 24 },
    ]),
    { command: 'complete-dialogue', maxResponses: 48, choiceIndex: 0 },
    { capture: label },
  ];
}

function completeItemDrop(taskId, name, target, x, y, options = {}) {
  return {
    command: 'complete-combat-objectives',
    taskId,
    name,
    route: [{ x, y }],
    objectives: [{ kind: 'item', target, progress: 1 }],
    maxRouteAdvanceMs: 1_200_000,
    routeAdvanceMs: 1_000,
    maxCombatMs: options.maxCombatMs ?? 900_000,
    combatAdvanceMs: 500,
    combatTraceEveryMs: 10_000,
    basicAttackCycleMs: 1_400,
    minimumAttackWindowMs: 1_800,
    minimumRetryAttackWindowMs: 4_000,
    recoveryIntervalMs: 1_000,
    recoveryAdvanceMs: 1_000,
    recoveryItem: '益元丹',
    recoveryAmount: 0,
    recoveryTriggerLife: 10_000,
    pickupRetryMs: 1_400,
    navigationRecovery: true,
  };
}

const spiritNames = [
  '铁拐李元神',
  '汉钟离元神',
  '张果老元神',
  '吕洞宾元神',
  '何仙姑元神',
  '蓝采和元神',
  '韩湘子元神',
  '曹国舅元神',
];

const completedTaskIds = [
  '【八仙】八仙元神',
  '【八仙】手足情深',
  '【八仙】寻找蓝迦',
  '【八仙】罪魁木魈',
  '【八仙】寻找钟兴',
  '【八仙】断水流',
  '【八仙】杀死猪精',
  '【八仙】拜访无师通',
  '【八仙】无师自通',
  '【八仙】白牡丹',
  '【八仙】洞宾指剑',
  '【八仙】古岩精',
  '【八仙】少林叛僧',
  '【八仙】贪婪的叛僧',
  '【八仙】尚书大人',
  '【八仙】缉捕凶徒',
  '【八仙】帮助赵大妈',
  '【八仙】回复尚书',
  '【八仙】金仆一',
  '【八仙】采和归元',
];

export const scenarios = [
  {
    id: 'baxian-full-01-all-spirits-and-ring',
    arc: '八仙/完整任务',
    title: '完成全部二十个八仙任务、取得八元神并兑换缘启银戒',
    routePolicy: 'fewest-hops',
    expectedTaskId: '【八仙】八仙元神',
    expectedCompletedTaskIds: completedTaskIds,
    expectedActiveTaskIds: [],
    expectedMilestoneInventory: {
      label: 'all-eight-spirits-collected',
      items: spiritNames.map((name) => ({ name, quantity: 1 })),
    },
    // The character is level 90: silver from level 58 (data/operations/quest_ring.json).
    expectedFinalInventory: [{ name: '缘启银戒', quantity: 1 }],
    expectedFinalAbsentItems: spiritNames,
    steps: [
      // 铁拐李：莫氏兄弟线索 -> 武夷山蓝迦 -> 木魈头颅。
      ...talkNpc('蓝迦', 6107, 897, 'lan-jia-revenge-task-active'),
      {
        command: 'advance-until-task-state',
        taskId: '【八仙】罪魁木魈',
        status: '进行中',
        maxAdvanceMs: 10_000,
        advanceEveryMs: 50,
      },
      completeItemDrop('【八仙】罪魁木魈', '木魈', '木魈头颅', 439, 1265),
      ...talkNpc('蓝迦', 6107, 897, 'tieguaili-spirit-collected'),
      {
        command: 'advance-until-task-state',
        taskId: '【八仙】罪魁木魈',
        status: '已完成',
        maxAdvanceMs: 10_000,
        advanceEveryMs: 50,
      },

      // 汉钟离：钟兴比武、归还五香扇、满足断水流的三段交换。
      { command: 'navigate-to-map', destinationMap: '杭州城' },
      ...talkNpc('钟兴', 15494, 8926, 'zhong-xing-duel-started'),
      { command: 'advance-until-enemy-visible', name: '钟兴', maxAdvanceMs: 180_000, advanceEveryMs: 250 },
      { command: 'defeat-enemy', name: '钟兴', maxAdvanceMs: 300_000, advanceEveryMs: 500 },
      ...talkNpc('钟兴', 15494, 8926, 'five-fragrance-fan-received'),
      ...talkNpc('钟兴', 15494, 8926, 'duan-shuiliu-task-active'),
      ...talkNpc('断水流', 9642, 7838, 'duan-shuiliu-materials-requested'),
      ...talkNpc('断水流', 9642, 7838, 'duan-shuiliu-fire-sword-requested'),
      ...talkNpc('断水流', 9642, 7838, 'hanzhongli-spirit-collected'),

      // 韩湘子：太湖猪精掉落被禁锢的元神，再用黑曜石解除禁锢。
      { command: 'navigate-to-map', destinationMap: '太湖' },
      completeItemDrop('【八仙】杀死猪精', '猪精', '被禁锢的元神', 11586, 6640),
      {
        command: 'use-inventory-item',
        name: '被禁锢的元神',
        terminalTaskId: '【八仙】杀死猪精',
        terminalStatus: '已完成',
      },
      { capture: 'hanxiangzi-spirit-collected' },

      // 无师通：交齐三种材料，展开其余五条元神支线。
      { command: 'navigate-to-map', destinationMap: '天目山' },
      ...talkNpc(
        '无师通',
        1004,
        583,
        'wushitong-material-task-active',
        '看来也只有如此了，我答应你！',
      ),
      ...talkNpc('无师通', 1004, 583, 'five-spirit-branches-unlocked'),
      { command: 'navigate-to-map', destinationMap: '杭州城' },

      // 吕洞宾：白牡丹 -> 李长生 -> 五种材料。
      ...talkNpc('白牡丹', 16400, 9600, 'lv-dongbin-branch-active'),
      ...talkNpc('李长生', 15502, 8092, 'lv-dongbin-materials-requested'),
      ...talkNpc('白牡丹', 16400, 9600, 'lvdongbin-spirit-collected'),

      // 何仙姑：找到少林叛僧并完成二十份材料交换。
      ...talkNpc(
        '少林叛僧',
        1335,
        18080,
        'shaolin-material-task-active',
        '好的,我去找找看。',
      ),
      ...talkNpc('少林叛僧', 1335, 18080, 'hexiangu-spirit-collected'),

      // 蓝采和：金仆一 -> 无名道士 -> 三种材料。
      ...talkNpc('金仆一', 10978, 6060, 'lan-caihe-extraction-active'),
      ...talkNpc('无名道士', 9888, 8055, 'lan-caihe-ritual-known'),
      ...talkNpc('金仆一', 10978, 6060, 'lancaihe-spirit-collected'),

      // 曹国舅前置：尚书委托缉捕四凶徒。
      ...talkNpc('刑部尚书', 12694, 9315, 'four-bandits-task-active', '接受'),
      {
        command: 'advance-until-task-state',
        taskId: '【八仙】缉捕凶徒',
        status: '进行中',
        maxAdvanceMs: 10_000,
        advanceEveryMs: 50,
      },

      // 张果老与曹国舅共用一次奇石洞行程：古岩精钥匙、宝箱和四颗头颅。
      { command: 'navigate-to-map', destinationMap: '奇石洞' },
      completeItemDrop('【八仙】古岩精', '古岩精', '炙热的金钥匙', 1527, 1027),
      { command: 'mount-for-navigation', context: '古岩精的宝箱' },
      { command: 'walk-to', x: 8352, y: 5328 },
      { ...routeDefaults, name: '古岩精的宝箱' },
      { command: 'approach-npc', name: '古岩精的宝箱' },
      {
        command: 'advance-until-task-state',
        taskId: '【八仙】古岩精',
        status: '已完成',
        maxAdvanceMs: 30_000,
        advanceEveryMs: 250,
      },
      { capture: 'zhangguolao-spirit-collected' },
      completeItemDrop('【八仙】缉捕凶徒', '大凶徒', '大凶徒头颅', 10738, 8992),
      completeItemDrop('【八仙】缉捕凶徒', '二凶徒', '二凶徒头颅', 6053, 9279),
      completeItemDrop('【八仙】缉捕凶徒', '三凶徒', '三凶徒头颅', 13474, 10236),
      completeItemDrop('【八仙】缉捕凶徒', '四凶徒', '四凶徒头颅', 8487, 10105),
      { command: 'navigate-to-map', destinationMap: '杭州城' },

      // 尚书 -> 赵大妈两段药材 -> 回复尚书，取得曹国舅元神。
      ...talkNpc('刑部尚书', 12694, 9315, 'help-zhao-task-active'),
      ...talkNpc('赵大妈', 11475, 6377, 'zhao-herbs-requested'),
      ...talkNpc('赵大妈', 11475, 6377, 'reply-to-minister-active'),
      ...talkNpc('刑部尚书', 12694, 9315, 'caoguojiu-spirit-collected'),

      { command: 'open-task-window' },
      { capture: 'all-eight-spirits-collected' },

      // 八个元神必须由启缘使者一次性收走，并产生原版女性戒指。
      ...talkNpc('启缘使者', 11433, 5496, 'baxian-final-reward-granted'),
      {
        command: 'advance-until-task-state',
        taskId: '【八仙】八仙元神',
        status: '已完成',
        maxAdvanceMs: 10_000,
        advanceEveryMs: 50,
      },
      { command: 'open-task-window' },
      { capture: 'task-before-reconnect' },
      { command: 'reconnect' },
      { command: 'open-task-window' },
      { capture: 'task-after-reconnect' },
    ],
    assertions: [
      'dialogue-rendered',
      'expected-task-visible',
      'expected-completed-tasks',
      'expected-active-tasks',
      'expected-milestone-inventory',
      'expected-final-inventory',
      'expected-final-absent-items',
      'task-persists-after-reconnect',
      'typed-command-only',
      'clock-exact',
    ],
  },
];
