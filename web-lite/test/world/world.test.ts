import { describe, expect, test } from 'vitest';
import { inView, makeCamera, toScreen, toWorld } from '../../src/world/camera';
import { buildQueue } from '../../src/world/queue';
import { headingOf, step } from '../../src/world/motion';
import { StickRun, STICK_REACH, STICK_REPEAT_MS, STICK_STOP } from '../../src/world/stick';
import { tapAction } from '../../src/world/pick';

describe('camera', () => {
  test('a portrait phone shows 720 world px of height', () => {
    // Arrange / Act
    const camera = makeCamera(390, 844, 5000, 5000, 20000, 20000);

    // Assert
    expect(camera.halfH * 2).toBeCloseTo(720);
    expect(camera.halfW * 2).toBeCloseTo(390 / (844 / 720));
  });

  test('screen and world mapping invert each other', () => {
    // Arrange
    const camera = makeCamera(390, 844, 5000, 5000, 20000, 20000);

    // Act
    const [sx, sy] = toScreen(camera, 5100, 4900);
    const [wx, wy] = toWorld(camera, sx, sy);

    // Assert
    expect(wx).toBeCloseTo(5100);
    expect(wy).toBeCloseTo(4900);
  });

  test('the view stops at the map edge', () => {
    // Arrange / Act
    const camera = makeCamera(390, 844, 10, 10, 20000, 20000);

    // Assert
    expect(camera.cx).toBeCloseTo(camera.halfW);
    expect(camera.cy).toBeCloseTo(360);
    expect(inView(camera, 0, 0, 5, 5)).toBe(true);
    expect(inView(camera, 3000, 3000, 3100, 3100)).toBe(false);
  });
});

describe('draw queue', () => {
  test('objects and actors interleave by sort Y', () => {
    // Arrange
    const objects = [
      { kind: 'object' as const, index: 0, sortY: 300 },
      { kind: 'object' as const, index: 1, sortY: 100 },
    ];
    const actors = [{ kind: 'actor' as const, id: 'hero', sortY: 200 }];

    // Act
    const queue = buildQueue(objects, actors);

    // Assert
    expect(queue.map((item) => (item.kind === 'object' ? `o${item.index}` : item.id))).toEqual(['o1', 'hero', 'o0']);
  });
});

describe('motion', () => {
  test('a glide moves toward the target and walks', () => {
    // Arrange
    const glide = step(undefined, 0, 0, 16);

    // Act
    const next = step(glide, 100, 0, 50);

    // Assert
    expect(next.moving).toBe(true);
    expect(next.x).toBeGreaterThan(0);
    expect(next.x).toBeLessThan(100);
    expect(next.heading).toBe(6);
  });

  test('a far jump snaps', () => {
    // Arrange / Act
    const next = step({ x: 0, y: 0, moving: false, heading: 0 }, 2000, 0, 16);

    // Assert
    expect(next).toMatchObject({ x: 2000, y: 0, moving: false });
  });

  test('headings follow the source eight-way codes', () => {
    // Arrange / Act
    const codes = [[0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1], [1, 0], [1, 1]].map(([x, y]) => headingOf(x, y));

    // Assert
    expect(codes).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
  });
});

describe('stick', () => {
  test('a push aims ahead, holding waits for the repeat interval, release runs on', () => {
    // Arrange
    const run = new StickRun();

    // Act
    const first = run.step([1, 0], 1000);
    const held = run.step([1, 0], 1000 + STICK_REPEAT_MS - 1);
    const again = run.step([1, 0], 1000 + STICK_REPEAT_MS);
    const released = run.step(null, 1500);

    // Assert
    expect(first).toEqual({ kind: 'aim', dx: STICK_REACH, dy: 0 });
    expect(held).toEqual({ kind: 'idle' });
    expect(again).toEqual({ kind: 'aim', dx: STICK_REACH, dy: 0 });
    expect(released).toEqual({ kind: 'stop', dx: STICK_STOP, dy: 0 });
  });
});

describe('taps', () => {
  const entities = [
    { id: 'npc1', kind: 'npc', interaction: 1, x: 100, y: 100 },
    { id: 'wolf', kind: 'enemy', interaction: 3, x: 300, y: 100 },
    { id: 'coin', kind: 'drop', interaction: 0, x: 500, y: 100 },
  ];

  test('a tap on an actor talks, attacks or picks up', () => {
    // Arrange / Act
    const actions = [tapAction(entities, 100, 60), tapAction(entities, 300, 60), tapAction(entities, 500, 92)];

    // Assert
    expect(actions).toEqual([{ kind: 'talk', id: 'npc1' }, { kind: 'attack', id: 'wolf' }, { kind: 'pickup', id: 'coin' }]);
  });

  test('a tap on open ground walks there', () => {
    // Arrange / Act
    const action = tapAction(entities, 200.4, 400.6);

    // Assert
    expect(action).toEqual({ kind: 'walk', x: 200, y: 401 });
  });
});

import { actorSheet, animatedFrame, packagePath, tilePath } from '../../src/world/paths';

describe('paths', () => {
  test('source references map to package paths', () => {
    // Arrange / Act
    const paths = [
      packagePath('/static/png/source/image/树木/侧柏/001_f000.png'),
      tilePath('png/source/tile/七星洞/', '0085_f000'),
      animatedFrame('img/动画/灯笼/003_f000.png', 4),
      actorSheet('art/e/abc123.webp'),
    ];

    // Assert
    expect(paths).toEqual(['img/树木/侧柏/001_f000.png', 'tiles/七星洞/0085_f000.png', 'img/动画/灯笼/003_f004.png', ['enemies', 'abc123']]);
  });
});

import { mapNpcIndex, npcNames, offerRows, questRows, trackedQuest } from '../../src/world/quests';

function taskLog(overrides: Record<string, unknown> = {}) {
  return {
    titles: [], categories: [], statuses: [], steps: [], npcs: [], objectives: [], rewards: [], descriptions: [],
    finished: new Uint8Array(), done: 0,
    query_tasks: ['【启缘篇】'], query_npcs: ['新手指导员'], query_levels: new Uint32Array([1]), query_taken: new Uint8Array([0]),
    ...overrides,
  } as never;
}

describe('quests', () => {
  test('npc names split on the source separators and drop places', () => {
    // Arrange / Act
    const names = npcNames('东施、程仁（杭州城）');

    // Assert
    expect(names).toEqual(['东施', '程仁']);
  });

  test('with no task taken the tracker points at the first offer', () => {
    // Arrange
    const tasks = taskLog();

    // Act
    const tracked = trackedQuest(tasks);

    // Assert
    expect(tracked).toEqual({ title: '【启缘篇】', step: '找新手指导员接取', npcs: ['新手指导员'] });
    expect(offerRows(tasks)[0]).toEqual({ npc: '新手指导员', task: '【启缘篇】', level: 1, taken: false });
  });

  test('an unfinished task wins over offers', () => {
    // Arrange
    const tasks = taskLog({ titles: ['东施借镜'], steps: ['去找东施'], npcs: ['东施'], objectives: ['借镜 0/1'], finished: new Uint8Array([0]) });

    // Act
    const tracked = trackedQuest(tasks);

    // Assert
    expect(tracked).toEqual({ title: '东施借镜', step: '去找东施', npcs: ['东施'] });
    expect(questRows(tasks)[0].objectives).toEqual(['借镜 0/1']);
  });

  test('travel targets the npc in the current map list', () => {
    // Arrange
    const nav = { map_npcs: [{ name: '铁铺掌柜' }, { name: '新手指导员' }] } as never;

    // Act / Assert
    expect(mapNpcIndex(nav, '新手指导员')).toBe(1);
    expect(mapNpcIndex(nav, '无名')).toBe(-1);
  });
});

import { parseMarkup, plainText } from '../../src/ui/world/markup';

describe('markup', () => {
  test('colour runs and line breaks parse; plain text drops tags', () => {
    // Arrange
    const source = '欢迎<color=255,128,0>仙侣</color>!<BR>找<color=10,250,200>新手指导员</color>';

    // Act
    const runs = parseMarkup(source);

    // Assert
    expect(runs.map((r) => [r.text, r.color, r.br])).toEqual([
      ['欢迎', null, false], ['仙侣', 'rgb(255,128,0)', false], ['!', null, false], ['', null, true], ['找', null, false], ['新手指导员', 'rgb(10,250,200)', false],
    ]);
    expect(plainText(source)).toBe('欢迎仙侣!\n找新手指导员');
  });
});

import { newer, newerHeroNotices } from '../../src/ui/world/Services';
import { canCloseDialogue, findExitChoiceIndex } from '../../src/ui/world/Sheets';

describe('notice log', () => {
  test('new lines are found even when the capped log shifted', () => {
    // Arrange
    const before = ['a', 'b', 'c'];
    const after = ['b', 'c', 'd', 'e'];

    // Act / Assert
    expect(newer(before, after)).toEqual(['d', 'e']);
    expect(newer(after, after)).toEqual([]);
  });

  test('hero action refusal notices advance by seq and handle reconnect reset', () => {
    // Arrange / Act / Assert
    expect(newerHeroNotices(2, [{ seq: 1, text: 'a' }, { seq: 2, text: 'b' }, { seq: 3, text: 'c' }])).toEqual({
      fresh: ['c'],
      nextSeq: 3,
    });
    expect(newerHeroNotices(5, [{ seq: 1, text: 'new' }])).toEqual({
      fresh: ['new'],
      nextSeq: 1,
    });
    expect(newerHeroNotices(3, [])).toEqual({ fresh: [], nextSeq: 0 });
  });
});

describe('dialogue close rule', () => {
  test('only informational lines, waiting lines and cancellable prompts can close', () => {
    expect(canCloseDialogue({ awaiting_reply: false, can_cancel: false, choices: ['a'], wants_input: false })).toBe(true);
    expect(canCloseDialogue({ awaiting_reply: true, can_cancel: false, choices: [], wants_input: false })).toBe(true);
    expect(canCloseDialogue({ awaiting_reply: true, can_cancel: true, choices: ['a'], wants_input: false })).toBe(true);
    expect(canCloseDialogue({ awaiting_reply: true, can_cancel: true, choices: [], wants_input: true })).toBe(true);
    expect(canCloseDialogue({ awaiting_reply: true, can_cancel: false, choices: ['a', 'b'], wants_input: false })).toBe(false);
    expect(canCloseDialogue({ awaiting_reply: true, can_cancel: false, choices: [], wants_input: true })).toBe(false);
  });

  test('findExitChoiceIndex matches explicit leave/cancel options including numbered or colored ones', () => {
    expect(findExitChoiceIndex(['购买', '离开'])).toBe(1);
    expect(findExitChoiceIndex(['1. 接任务', '2. 下次再说'])).toBe(1);
    expect(findExitChoiceIndex(['<color=255,255,0>我只是随便看看</color>'])).toBe(0);
    expect(findExitChoiceIndex(['购买装备', '修理装备'])).toBe(-1);
  });
});

import { GIVE_UP_MS, Pursuit, REATTACK_MS } from '../../src/world/pursuit';

describe('pursuit (追击)', () => {
  test('an unhurt live target is attacked again after the re-attack delay', () => {
    // Arrange
    const p = new Pursuit();
    p.start('wolf', 50, 1000);

    // Act
    const early = p.step(1000 + REATTACK_MS - 1, { hp: 50 }, false);
    const later = p.step(1000 + REATTACK_MS, { hp: 50 }, false);

    // Assert
    expect([early, later]).toEqual(['idle', 'attack']);
  });

  test('losing HP counts as fighting, so no extra attack is sent', () => {
    // Arrange
    const p = new Pursuit();
    p.start('wolf', 50, 1000);

    // Act
    const hit = p.step(1000 + REATTACK_MS, { hp: 36 }, false);
    const soon = p.step(1000 + REATTACK_MS + 100, { hp: 36 }, false);

    // Assert
    expect([hit, soon]).toEqual(['idle', 'idle']);
  });

  test('a dead or vanished target ends the pursuit', () => {
    // Arrange
    const dead = new Pursuit();
    dead.start('wolf', 50, 0);
    const gone = new Pursuit();
    gone.start('wolf', 50, 0);

    // Act / Assert
    expect(dead.step(10, { hp: 0 }, false)).toBe('stop');
    expect(gone.step(10, undefined, false)).toBe('stop');
    expect(dead.targetId).toBe('');
  });

  test('busy (挂机, dialogue) pauses re-attacks and a long stall gives up', () => {
    // Arrange
    const p = new Pursuit();
    p.start('wolf', 50, 0);

    // Act / Assert
    expect(p.step(REATTACK_MS * 2, { hp: 50 }, true)).toBe('idle');
    expect(p.step(GIVE_UP_MS + 1, { hp: 50 }, false)).toBe('stop');
  });
});
