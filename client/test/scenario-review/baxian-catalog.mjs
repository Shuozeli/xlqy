export const baxianScenarios = [
  {
    id: 'baxian-01-eight-spirits-and-brothers',
    arc: '八仙/铁拐李元神',
    title: '接取八仙元神、化解莫氏兄弟误会并自然接取寻找蓝迦',
    expectedTaskId: '【八仙】八仙元神',
    expectedObjectives: [
      { kind: 'item', target: '铁拐李元神', required: 1 },
      { kind: 'item', target: '汉钟离元神', required: 1 },
      { kind: 'item', target: '张果老元神', required: 1 },
      { kind: 'item', target: '吕洞宾元神', required: 1 },
      { kind: 'item', target: '何仙姑元神', required: 1 },
      { kind: 'item', target: '蓝采和元神', required: 1 },
      { kind: 'item', target: '韩湘子元神', required: 1 },
      { kind: 'item', target: '曹国舅元神', required: 1 },
    ],
    expectedCompletedTaskIds: ['【八仙】手足情深'],
    expectedActiveTaskIds: ['【八仙】八仙元神', '【八仙】寻找蓝迦'],
    steps: [
      { command: 'walk-to', x: 11433, y: 5496 },
      {
        command: 'advance-until-npc-visible', name: '启缘使者',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000,
      },
      {
        command: 'advance-until-server-motion-stopped',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000, captureEveryMs: 30_000,
      },
      { command: 'talk-npc-in-range', name: '启缘使者' },
      { command: 'advance-until-dialogue-open', maxAdvanceMs: 120_000, advanceEveryMs: 250 },
      { command: 'choose-option', text: '八仙任务', maxResponses: 4, match: 'exact' },
      { command: 'choose-option', text: '答应帮忙', maxResponses: 12, match: 'exact' },
      { command: 'complete-dialogue', maxResponses: 8, choiceIndex: 0 },
      {
        command: 'advance-until-task-state', taskId: '【八仙】八仙元神', status: '进行中',
        maxAdvanceMs: 10_000, advanceEveryMs: 50,
      },
      { command: 'open-task-window' },
      { capture: 'eight-spirits-task-accepted' },

      { command: 'walk-to', x: 4428, y: 9392 },
      {
        command: 'advance-until-npc-visible', name: '莫再提',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000,
      },
      {
        command: 'advance-until-server-motion-stopped',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000, captureEveryMs: 30_000,
      },
      { command: 'talk-npc-in-range', name: '莫再提' },
      { command: 'advance-until-dialogue-open', maxAdvanceMs: 120_000, advanceEveryMs: 250 },
      { command: 'complete-dialogue', maxResponses: 30, choiceIndex: 0 },
      {
        command: 'advance-until-task-state', taskId: '【八仙】手足情深', stepIndex: 0,
        maxAdvanceMs: 10_000, advanceEveryMs: 50,
      },
      { capture: 'brothers-task-accepted' },

      { command: 'walk-to', x: 15794, y: 12897 },
      {
        command: 'advance-until-npc-visible', name: '莫再讲',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000,
      },
      {
        command: 'advance-until-server-motion-stopped',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000, captureEveryMs: 30_000,
      },
      { command: 'talk-npc-in-range', name: '莫再讲' },
      { command: 'complete-dialogue', maxResponses: 30, choiceIndex: 0 },
      {
        command: 'advance-until-task-state', taskId: '【八仙】手足情深', stepIndex: 1,
        maxAdvanceMs: 10_000, advanceEveryMs: 50,
      },

      { command: 'walk-to', x: 4428, y: 9392 },
      {
        command: 'advance-until-npc-visible', name: '莫再提',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000,
      },
      {
        command: 'advance-until-server-motion-stopped',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000, captureEveryMs: 30_000,
      },
      { command: 'talk-npc-in-range', name: '莫再提' },
      { command: 'complete-dialogue', maxResponses: 30, choiceIndex: 0 },
      {
        command: 'advance-until-task-state', taskId: '【八仙】手足情深', stepIndex: 2,
        maxAdvanceMs: 10_000, advanceEveryMs: 50,
      },

      { command: 'walk-to', x: 10978, y: 6060 },
      {
        command: 'advance-until-npc-visible', name: '金仆一',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000,
      },
      {
        command: 'advance-until-server-motion-stopped',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000, captureEveryMs: 30_000,
      },
      { command: 'talk-npc-in-range', name: '金仆一' },
      { command: 'complete-dialogue', maxResponses: 30, choiceIndex: 0 },
      {
        command: 'advance-until-task-state', taskId: '【八仙】手足情深', stepIndex: 3,
        maxAdvanceMs: 10_000, advanceEveryMs: 50,
      },

      { command: 'walk-to', x: 4428, y: 9392 },
      {
        command: 'advance-until-npc-visible', name: '莫再提',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000,
      },
      {
        command: 'advance-until-server-motion-stopped',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000, captureEveryMs: 30_000,
      },
      { command: 'talk-npc-in-range', name: '莫再提' },
      { command: 'complete-dialogue', maxResponses: 30, choiceIndex: 0 },
      {
        command: 'advance-until-task-state', taskId: '【八仙】手足情深', stepIndex: 4,
        maxAdvanceMs: 10_000, advanceEveryMs: 50,
      },

      { command: 'walk-to', x: 15794, y: 12897 },
      {
        command: 'advance-until-npc-visible', name: '莫再讲',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000,
      },
      {
        command: 'advance-until-server-motion-stopped',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000, captureEveryMs: 30_000,
      },
      { command: 'talk-npc-in-range', name: '莫再讲' },
      { command: 'complete-dialogue', maxResponses: 30, choiceIndex: 0 },
      {
        command: 'advance-until-task-state', taskId: '【八仙】手足情深', stepIndex: 5,
        maxAdvanceMs: 10_000, advanceEveryMs: 50,
      },

      { command: 'walk-to', x: 4428, y: 9392 },
      {
        command: 'advance-until-npc-visible', name: '莫再提',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000,
      },
      {
        command: 'advance-until-server-motion-stopped',
        maxAdvanceMs: 600_000, advanceEveryMs: 1_000, captureEveryMs: 30_000,
      },
      { command: 'talk-npc-in-range', name: '莫再提' },
      { command: 'complete-dialogue', maxResponses: 30, choiceIndex: 0 },
      {
        command: 'advance-until-task-state', taskId: '【八仙】手足情深', status: '已完成',
        maxAdvanceMs: 10_000, advanceEveryMs: 50,
      },
      { capture: 'brothers-reconciled' },
      { command: 'talk-npc-in-range', name: '莫再提' },
      { command: 'advance-until-dialogue-open', maxAdvanceMs: 120_000, advanceEveryMs: 250 },
      { command: 'complete-dialogue', maxResponses: 20, choiceIndex: 0 },
      {
        command: 'advance-until-task-state', taskId: '【八仙】寻找蓝迦', status: '进行中',
        maxAdvanceMs: 10_000, advanceEveryMs: 50,
      },
      { command: 'open-task-window' },
      { capture: 'find-lanjia-active' },
      { command: 'reconnect' },
      { command: 'open-task-window' },
      { capture: 'baxian-state-after-reconnect' },
    ],
    assertions: [
      'dialogue-rendered',
      'task-absent-initially',
      'expected-task-visible',
      'expected-objectives-visible',
      'expected-completed-tasks',
      'expected-active-tasks',
      'typed-command-only',
      'clock-exact',
    ],
  },
];
