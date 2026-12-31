import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { APP_ACTIVITY, APP_PKG, HEADLESS, MobileDeviceHarness, sleep } from './harness';

// What only a real Android has: its keyboard over the game, its file page, its
// clipboard, and the Back key all the way out of the app.
const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/keyboard-file-page-clipboard-back',
  random_seed: 261223,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'system-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'system-hero',
          name: '系统页面甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 50,
          ascension: 0,
          attributes: { strength: 60, celerity: 120, body: 500, soul: 200 },
          currencies: { gold: 50_000 },
          location: { map: '杭州城', x: 8142, y: 7777 },
          bag: [{ slot: 0, item: '金创药', quantity: 20 }],
          skills: [{ skill: '道家/剑术/001', level: 1 }],
          quick_skills: [{ slot: 0, skill: '道家/剑术/001' }],
        },
      ],
    },
  ],
  guilds: [],
};

type Rect = [number, number, number, number];

describe.skipIf(HEADLESS)('23 · The phone itself: keyboard, file page, clipboard and Back', () => {
  const harness = new MobileDeviceHarness();

  // `uiautomator dump` pins the rotation the phone has at that moment.
  let rotation = '';

  beforeAll(async () => {
    rotation = harness.adb('shell', 'settings', 'get', 'system', 'user_rotation').trim();
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_23_keyboard_file_page_clipboard_back' });
    await harness.launchApp({ clearData: true });
  });

  afterAll(async () => {
    harness.adb('shell', 'rm', '-f', '/data/local/tmp/xlqy-ui.xml');
    if (/^[0-3]$/.test(rotation)) harness.adb('shell', 'settings', 'put', 'system', 'user_rotation', rotation);
    await harness.stop();
  });

  /** Top edge of the open keyboard in device pixels, or `null`. */
  const keyboardTop = (): number | null => {
    const insets = harness.adb('shell', 'dumpsys window | grep "InsetsSource.*type=ime"');
    for (const line of insets.split('\n')) {
      const frame = /frame=\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\].*visible=true/.exec(line);
      if (frame && Number(frame[4]) > Number(frame[2])) return Number(frame[2]);
    }
    return null;
  };

  const keyboard = (open: boolean) =>
    harness.waitUntil(
      async () => ((keyboardTop() !== null) === open ? true : null),
      6_000,
      open ? 'the keyboard is up' : 'the keyboard is gone',
      250,
    );

  const bottom = ([, y, , h]: Rect) => y + h;

  /** Tap the box `input`; it and the keys beside it stay above the keyboard. */
  const typeInto = async (input: string, beside: string[]) => {
    const before = await harness.tapHud(input);
    await keyboard(true);
    await harness.waitUntil(
      async () => {
        const [hud, top] = [await harness.hudMap(), keyboardTop()];
        return top !== null && [input, ...beside].every((id) => hud[id] && bottom(hud[id]) <= top) ? true : null;
      },
      5_000,
      `${[input, ...beside].join(', ')} above the keyboard`,
    );
    harness.adb('shell', 'input', 'text', '12');
    await harness.waitUntil(
      async () => ((await harness.hudTexts())[input]?.includes('12') ? true : null),
      4_000,
      `what is typed arrives in ${input}`,
    );
    harness.pressBack(); // Android closes its keyboard first
    await keyboard(false);
    await harness.waitUntil(
      async () => (Math.abs(((await harness.hudMap())[input]?.[1] ?? -1) - before[1]) < 2 ? true : null),
      4_000,
      `${input} back in its place`,
    );
  };

  const enter = async () => {
    await harness.loginExisting({ account: 'system-account' });
  };

  it('TC-23.1: the boxes of the login page stay above the keyboard', async () => {
    await typeInto('login.account', []);
    await typeInto('login.password', []);
  });

  it('TC-23.2: the chat line, the search box and a question stay above the keyboard', async () => {
    await enter();

    await harness.tapHud('hud.chat_pill');
    await typeInto('chat.input', ['chat.send']);
    await harness.tapHud('sheet.chat.close');

    await harness.tapHud('hud.minimap');
    await typeInto('map.filter', []);
    await harness.tapHud('sheet.map.close');

    await harness.tapHud('menu.inventory');
    await harness.tapHud('bag.slot.0');
    await harness.tapHud('bag.split_btn');
    await typeInto('prompt.input', ['prompt.cancel', 'prompt.confirm']);
    await harness.tapHud('prompt.cancel');
    await harness.tapHud('sheet.bag.close');
  });

  const nodeAt = (want: RegExp): [number, number] | null => {
    harness.adb('shell', 'uiautomator', 'dump', '/data/local/tmp/xlqy-ui.xml');
    const xml = harness.adb('shell', 'cat', '/data/local/tmp/xlqy-ui.xml');
    for (const [node] of xml.matchAll(/<node [^>]*>/g)) {
      const attr = (name: string) => new RegExp(` ${name}="([^"]*)"`).exec(node)?.[1] ?? '';
      if (!want.test(attr('text')) && !want.test(attr('content-desc'))) continue;
      const b = /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(attr('bounds'))!.slice(1).map(Number);
      return [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];
    }
    return null;
  };

  /** Centre of the first node of the page in front whose text or description
   * fits `want`, once the page has finished turning upright. */
  const onPage = async (want: RegExp, what: string): Promise<[number, number]> => {
    let last = '';
    return harness.waitUntil(
      async () => {
        const at = nodeAt(want);
        const same = at !== null && String(at) === last;
        last = String(at);
        return same ? at : null;
      },
      15_000,
      what,
      400,
    );
  };
  const press = ([x, y]: [number, number]) =>
    harness.adb('shell', 'input', 'tap', String(Math.round(x)), String(Math.round(y)));
  const front = () => harness.adb('shell', 'dumpsys window | grep mCurrentFocus');
  const inFront = (pkg: RegExp, what: string) =>
    harness.waitUntil(async () => (pkg.test(front()) ? true : null), 10_000, what, 250);
  const FILE = 'config.cfg';
  const copies = () =>
    harness
      .adb('shell', `find /sdcard/Download /sdcard/Documents -name '${FILE.replace('.', '*.')}' 2>/dev/null; true`)
      .split('\n')
      .filter(Boolean);

  it('TC-23.3: 仙侣助手 settings go to a file and come back', async () => {
    // Arrange: a setting that differs from what is loaded later.
    expect(copies()).toEqual([]); // never touch a file of the phone's owner
    const open = async () => {
      await harness.tapHud('menu.more');
      await harness.tapHud('more.assistant');
      await harness.waitForHud('sheet.assistant', 5_000);
    };
    const gather = async () => Boolean((await harness.snap()).assistant.autoGather);
    await open();
    const saved = !(await gather());
    await harness.tapHud('assistant.opt.gather');
    await harness.applyAssistant();

    try {
      // Act: save
      await harness.tapHud('assistant.file.save');
      await inFront(/documentsui/, 'the file page');
      press(await onPage(/^(保存|SAVE|Save)$/, 'the key that saves'));
      await inFront(new RegExp(APP_PKG), 'the game again');
      await harness.waitUntil(
        async () => ((await harness.hudTexts())['assistant.file.message']?.includes('已保存') ? true : null),
        8_000,
        'the page says the file is saved',
      );
      expect(copies()).toHaveLength(1);

      // Act: change the setting, then load the file
      await harness.tapHud('assistant.opt.gather');
      await harness.applyAssistant();
      expect(await gather()).toBe(!saved);
      await harness.tapHud('assistant.file.load');
      await inFront(/documentsui/, 'the file page');
      press(await onPage(/^config\.cfg/, 'the saved file'));
      await inFront(new RegExp(APP_PKG), 'the game again');

      // Assert
      await harness.waitUntil(async () => ((await gather()) === saved ? true : null), 8_000, 'the setting of the file');
      await harness.waitUntil(
        async () => ((await harness.hudTexts())['assistant.file.message']?.includes('已读取') ? true : null),
        3_000,
        'the page says the file is read',
      );

      // Act, Assert: leaving the file page without a choice changes nothing
      await harness.tapHud('assistant.file.load');
      await inFront(/documentsui/, 'the file page');
      await sleep(500);
      harness.pressBack();
      await inFront(new RegExp(APP_PKG), 'the game again');
      await sleep(800);
      expect((await harness.snap()).inGame).toBe(true);
      expect(await gather()).toBe(saved);
    } finally {
      for (const file of copies()) harness.adb('shell', 'rm', '-f', file);
    }
    await harness.tapHud('sheet.assistant.close');
  });

  it('TC-23.4: 复制日志 puts the log on the clipboard, without the account', async () => {
    // Act
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.tapHud('settings.copy_log');
    await harness.tapHud('sheet.settings.close');

    // Assert: pasted into the search box, which keeps one line of it
    await harness.tapHud('hud.minimap');
    await harness.tapHud('map.filter');
    await keyboard(true);
    harness.adb('shell', 'input', 'keyevent', 'KEYCODE_PASTE');
    const pasted = await harness.waitUntil(
      async () => {
        const text = (await harness.hudTexts())['map.filter'] ?? '';
        return text.includes('仙侣奇缘2 安卓版') ? text : null;
      },
      4_000,
      'the log in the box',
    );
    expect(pasted).not.toContain('system-account');
    expect(pasted).not.toContain('pass1234');
    expect(pasted).not.toContain('127.0.0.1');
    harness.pressBack();
    await keyboard(false);
    await harness.fillInput('map.filter', '');
    await harness.tapHud('sheet.map.close');
  });

  /** The guide addresses that Android was asked to open, newest last. */
  const asked = () =>
    [...harness.adb('shell', 'dumpsys', 'activity', 'intents').matchAll(/dat=(https:\/\/xlqy\.koevol\.com\S*)/g)].map(
      ([, url]) => decodeURIComponent(url),
    );
  const guide = (page: string) => `https://xlqy.koevol.com/guide/${page}`;

  it('TC-23.5: the 「?」 of a window opens its tutorial in the browser, and the game is still there after it', async () => {
    // Arrange
    await harness.tapHud('menu.more');
    await harness.tapHud('more.assistant');
    const { hero } = await harness.snap();

    // Act
    await harness.tapHud('sheet.assistant.guide');

    // Assert
    try {
      await harness.waitUntil(async () => (front().includes(APP_PKG) ? null : true), 10_000, 'another app in front', 250);
      const want = guide('systems/#仙侣助手-挂机');
      await harness.waitUntil(async () => (asked().includes(want) ? true : null), 10_000, want, 500);
      await sleep(3_000);
    } finally {
      harness.adb('shell', 'am', 'start', '-n', APP_ACTIVITY);
    }
    await inFront(new RegExp(APP_PKG), 'the game again');
    await harness.waitForHud('sheet.assistant', 8_000);
    const back = await harness.snap();
    expect(back.inGame).toBe(true);
    expect(back.hero.name).toBe(hero.name);
    await harness.tapHud('sheet.assistant.close');
  });

  it('TC-23.6: 设置 → 教程 lists every tutorial; without a network a tap says so', async () => {
    // Arrange
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.tapHud('settings.guide');
    await harness.waitForHud('sheet.guide', 5_000);
    const listed = Object.keys(await harness.hudMap()).filter((id) => id.startsWith('guide.'));
    harness.adb('shell', 'cmd', 'connectivity', 'airplane-mode', 'enable');
    await sleep(1_500);

    try {
      // Act
      await harness.tapHud('guide.alchemy');

      // Assert
      await harness.waitForNotice('现在没有网络', 15_000);
      expect(front()).toContain(APP_PKG);
      expect((await harness.snap()).inGame).toBe(true);
    } finally {
      harness.adb('shell', 'cmd', 'connectivity', 'airplane-mode', 'disable');
    }
    expect(listed.length).toBeGreaterThan(30);
    await harness.tapHud('sheet.guide.close');
  });

  it('TC-23.7: Back leaves the aiming, then the window, then asks; 退出游戏 ends the app', async () => {
    // A held key waits for a place: Back gives it up and nothing else.
    const [x, y, w, h] = await harness.waitForHud('hud.attack');
    const at = [String(Math.round(x + w / 2)), String(Math.round(y + h / 2))];
    harness.adb('shell', 'input', 'swipe', ...at, ...at, '600');
    await harness.waitForHud('hud.aim', 3_000);
    const gone = (id: string) =>
      harness.waitUntil(async () => ((await harness.hudMap())[id] ? null : true), 4_000, `${id} is gone`);
    harness.pressBack();
    await gone('hud.aim');
    expect((await harness.hudMap())['sheet.exit']).toBeUndefined();

    // A window, closed by Back
    await harness.tapHud('menu.inventory');
    await harness.waitForHud('sheet.bag', 4_000);
    harness.pressBack();
    await gone('sheet.bag');

    // Nothing open: the exit menu, and out
    await sleep(300);
    harness.pressBack();
    await harness.tapHud('exit.quit');
    await harness.waitUntil(
      async () => (front().includes(APP_PKG) ? null : true),
      15_000,
      'the game has left the screen',
      300,
    );
    // Godot cannot start twice in one process: it must be gone, and the next
    // tap on the icon must bring the game back.
    await harness.waitUntil(
      async () => (harness.adb('shell', `pidof ${APP_PKG} || true`).trim() ? null : true),
      3_000,
      'the process has ended',
      200,
    );
    await harness.launchApp({ reopen: true, skipWaitLogin: true });
  });
});
