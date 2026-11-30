export const scenarios = [
  {
    id: 'monster-siege-multiplayer-source-flow',
    arc: '日常活动/怪物攻城',
    title: '周日怪物攻城：两波定时刷怪、代理变身与双人奖励',
    expectedMapName: '杭州城',
    partner: {
      account: 'monster-siege-member-account',
      character: '攻城队员',
      profession: '0',
    },
    expectedEntitySprites: [
      { name: '鬼兵头目', kind: 'enemy' },
      { name: '鬼兵精锐', kind: 'enemy' },
      { name: '幽冥鬼王分身', kind: 'npc' },
      { name: '鬼王分身', kind: 'enemy' },
      { name: '鬼王援兵', kind: 'npc' },
      { name: '鬼王刀兵', kind: 'enemy' },
    ],
    expectedEntityCountsAtCaptures: [
      { label: 'first-four-gate-wave', name: '鬼兵头目', kind: 'enemy', count: 1 },
      { label: 'first-four-gate-wave', name: '鬼兵精锐', kind: 'enemy', count: 9 },
      { label: 'second-proxy-wave', name: '鬼兵头目', kind: 'enemy', count: 1 },
      { label: 'second-proxy-wave', name: '鬼兵精锐', kind: 'enemy', count: 9 },
    ],
    expectedDialogueAtCaptures: [
      { label: 'ghost-king-proxy-dialogue', text: '幽冥鬼王！哪里跑！！' },
      { label: 'reinforcement-proxy-dialogue', text: '杀！！' },
    ],
    expectedChatAtCaptures: [
      { label: 'first-four-gate-wave', text: '『怪物攻城』活动开始' },
      { label: 'first-four-gate-wave', text: '杭州城北门出现大批鬼王精锐' },
      { label: 'second-proxy-wave', text: '幽冥鬼王分身带领援兵出现在杭州城外' },
      { label: 'head-reward-after', text: '打败鬼兵头目' },
      { label: 'ghost-king-reward-after', text: '打败鬼王分身' },
      { label: 'knife-reward-after', text: '打败鬼王刀兵' },
    ],
    expectedRewardDeltas: [
      {
        beforeCapture: 'head-reward-before',
        afterCapture: 'head-reward-after',
        primary: { exp: 800001, numen: 1000 },
        partner: { exp: 160000, numen: 0 },
      },
      {
        beforeCapture: 'ghost-king-reward-before',
        afterCapture: 'ghost-king-reward-after',
        primary: { exp: 1000509, numen: 1001 },
        partner: { exp: 200025, numen: 0 },
      },
      {
        beforeCapture: 'knife-reward-before',
        afterCapture: 'knife-reward-after',
        primary: { exp: 500404, numen: 1001 },
        partner: { exp: 100020, numen: 0 },
      },
    ],
    steps: [
      // The fixture starts on Sunday at 08:59 local time. One source uptime
      // minute reaches the 09:00 branch, emits the start notice, and
      // introduces the real first population at all four gates.
      { command: 'advance-clock', milliseconds: 61000 },
      {
        command: 'advance-until-enemy-visible',
        name: '鬼兵头目',
        maxAdvanceMs: 10000,
        advanceEveryMs: 100,
        captureEveryMs: 2000,
      },
      { capture: 'first-four-gate-wave' },

      // Preserve a real, bounded representative fight while removing the
      // other 39 guards so the next source minute can exercise gqnpc.
      {
        command: 'debug-combat-showcase',
        map: '杭州城',
        name: '鬼兵头目',
        x: 20096,
        y: 5152,
        count: 1,
        reset: true,
      },
      {
        command: 'advance-until-enemy-visible',
        name: '鬼兵头目',
        maxAdvanceMs: 10000,
        advanceEveryMs: 100,
      },
      { capture: 'head-reward-before' },
      {
        command: 'defeat-enemy',
        name: '鬼兵头目',
        maxAdvanceMs: 60000,
        advanceEveryMs: 500,
        retryEveryMs: 2000,
      },
      { command: 'advance-clock', milliseconds: 500 },
      { capture: 'head-reward-after' },

      // Remove the ordinary respawnable review actor. The authoritative
      // activity state remains one, so crossing 09:05 emits the 10/130 proxy
      // population and repeats the exact four-gate guard wave.
      {
        command: 'debug-combat-showcase',
        map: '杭州城',
        name: '赤血蝶',
        x: 21000,
        y: 5600,
        count: 1,
        reset: true,
      },
      { command: 'advance-clock', milliseconds: 300000 },
      {
        command: 'advance-until-enemy-visible',
        name: '鬼兵头目',
        maxAdvanceMs: 10000,
        advanceEveryMs: 100,
      },
      { capture: 'second-proxy-wave' },

      // Retain the full scheduled-wave snapshot above, then isolate the
      // proxy transformations so overlapping siege actors cannot force the
      // renderer to use its crowd dot fallback for the combat sprites.
      {
        command: 'debug-combat-showcase',
        map: '杭州城',
        name: '赤血蝶',
        x: 21000,
        y: 5600,
        count: 1,
        reset: true,
      },

      // The source proxy is a talk NPC. Its client script hands off to the
      // Sunday/time-gated server script, hides the proxy, and AddNpc-spawns
      // the actual combat form around the authenticated player.
      {
        command: 'debug-dialogue-showcase',
        sourceMap: '杭州城',
        map: '杭州城',
        name: '幽冥鬼王分身',
        x: 19904,
        y: 5184,
      },
      {
        command: 'advance-until-npc-visible',
        name: '幽冥鬼王分身',
        maxAdvanceMs: 30000,
        advanceEveryMs: 100,
      },
      { command: 'approach-npc', name: '幽冥鬼王分身' },
      { command: 'advance-until-dialogue-open', maxAdvanceMs: 30000, advanceEveryMs: 100 },
      { capture: 'ghost-king-proxy-dialogue' },
      { command: 'say' },
      {
        command: 'advance-until-enemy-visible',
        name: '鬼王分身',
        maxAdvanceMs: 30000,
        advanceEveryMs: 100,
        captureEveryMs: 5000,
      },
      { command: 'advance-clock', milliseconds: 500 },
      { capture: 'ghost-king-reward-before' },
      {
        command: 'defeat-enemy',
        name: '鬼王分身',
        maxAdvanceMs: 75000,
        advanceEveryMs: 500,
        retryEveryMs: 2000,
      },
      { command: 'advance-clock', milliseconds: 500 },
      { capture: 'ghost-king-reward-after' },

      // Level 80 follows the original >60 branch and must produce a knife
      // soldier, not a hammer/spear/basic ghost soldier.
      {
        command: 'debug-dialogue-showcase',
        sourceMap: '杭州城',
        map: '杭州城',
        name: '鬼王援兵',
        x: 19904,
        y: 5248,
      },
      {
        command: 'advance-until-npc-visible',
        name: '鬼王援兵',
        maxAdvanceMs: 30000,
        advanceEveryMs: 100,
      },
      { command: 'approach-npc', name: '鬼王援兵' },
      { command: 'advance-until-dialogue-open', maxAdvanceMs: 30000, advanceEveryMs: 100 },
      { capture: 'reinforcement-proxy-dialogue' },
      { command: 'say' },
      {
        command: 'advance-until-enemy-visible',
        name: '鬼王刀兵',
        maxAdvanceMs: 30000,
        advanceEveryMs: 100,
        captureEveryMs: 5000,
      },
      { command: 'advance-clock', milliseconds: 500 },
      { capture: 'knife-reward-before' },
      {
        command: 'defeat-enemy',
        name: '鬼王刀兵',
        maxAdvanceMs: 60000,
        advanceEveryMs: 500,
        retryEveryMs: 2000,
      },
      { command: 'advance-clock', milliseconds: 500 },
      { capture: 'knife-reward-after' },
    ],
    assertions: [
      'expected-map-visible',
      'two-player-team',
      'dialogue-rendered',
      'expected-dialogues-at-captures',
      'expected-chat-at-captures',
      'expected-entity-sprites',
      'expected-entity-counts-at-captures',
      'expected-reward-deltas',
      'typed-command-only',
      'clock-exact',
    ],
  },
];
