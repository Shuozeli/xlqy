import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { DRAWN, MobileDeviceHarness, sleep } from './harness';

// Suite 34 · the round keys, the stick and the maps stay drawn however long the
// game runs (docs/mobile-redesign.md §32). Needs a client that draws without a
// phone: `XLQY_E2E_HEADLESS=draw`. `XLQY_KEYS_MINUTES=60` plays for an hour.

const MINUTES = Number(process.env.XLQY_KEYS_MINUTES ?? 1);
/** `idle`: 仙侣助手 alone; else the player also turns pages, opens windows and walks. */
const IDLE = process.env.XLQY_KEYS_PLAYER === 'idle';

const SKILLS = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => `道家/符术/${String(n).padStart(3, '0')}`);

const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/keys-stay-drawn',
  random_seed: 261230,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'keys-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'keys-hero',
          name: '圆键侠甲',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 50,
          ascension: 0,
          attributes: { strength: 260, celerity: 260, body: 3000, soul: 600 },
          currencies: { gold: 5_000_000 },
          location: { map: '仙霞岭', x: 22112, y: 4240 },
          equipment: [{ slot: 'weapon', item: '青霜剑' }],
          bag: [{ slot: 0, item: '金创药', quantity: 200 }],
          quick_items: [{ slot: 0, item: '金创药', quantity: 50 }],
          skills: SKILLS.map((skill) => ({ skill, level: 1 })),
          quick_skills: SKILLS.map((skill, slot) => ({ slot, skill })),
        },
      ],
    },
  ],
  guilds: [],
};

describe.runIf(DRAWN)('34 · A picture stays as long as something shows it', () => {
  const harness = new MobileDeviceHarness();
  let found: Record<string, unknown> = {};

  beforeAll(async () => {
    const log = await harness.runDrawn('drawn_checks.gd');
    found = Object.fromEntries(
      [...log.matchAll(/^\[check\] (.*)$/gm)].map((line) => JSON.parse(line[1])).map((c) => [c.name, c.found]),
    );
  });
  afterAll(async () => {
    await harness.stop();
  });

  it.each([
    ['a key nobody draws anew is white after 120 other looks', false],
    ['pictures held after 120 looks are too many', false],
    ['looks of two icons shown in turn', 2],
    ['looks of an amount that counts', 1],
    ['MinimapCanvas is white while nobody draws it anew', false],
    ['BigMapCanvas is white while nobody draws it anew', false],
    ['WorldMapCanvas is white while nobody draws it anew', false],
    ['empty, white and round pictures are sound', [false, false, true]],
  ])('TC-34.1: %s: %j', (name, wanted) => {
    expect(found[name]).toEqual(wanted);
  });
});

describe.runIf(DRAWN)('34 · Keys, stick and maps stay drawn', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'keys-account' });
  });
  afterAll(async () => {
    await harness.stop();
  });

  const openAndClose = async (key: string, sheet: string) => {
    await harness.tapHud('menu.more');
    await harness.tapHud(key);
    await harness.waitForHud(sheet, 8_000);
    await sleep(1_500);
    await harness.tapHud(`${sheet}.close`);
    await sleep(500);
  };
  /** What a player does beside 仙侣助手, every minute and a half. */
  const play = async (round: number) => {
    for (let page = 0; page < 3; page++) {
      await harness.tapHud('hud.skill_page');
      await sleep(1_200);
    }
    if (round % 3 === 0) await openAndClose('more.assistant', 'sheet.assistant');
    if (round % 3 === 1) await harness.swipeHud('hud.joystick', 48, 0, 1_500);
    if (round % 3 === 2) await harness.tapHud('hud.item.0');
  };

  it(
    `TC-34.2: ${MINUTES} min of ${IDLE ? '仙侣助手' : '仙侣助手 and play'} leave no white square`,
    async () => {
      // Arrange
      await harness.tapHud('hud.autoplay');
      const until = Date.now() + MINUTES * 60_000;

      // Act
      let told = 0;
      for (let round = 0; Date.now() < until; round++) {
        const next = Date.now() + 90_000;
        if (!IDLE) {
          await play(round).catch((err) => process.stdout.write(`round ${round}: ${String(err).slice(0, 160)}\n`));
        }
        await sleep(Math.max(1_000, Math.min(next, until) - Date.now()));
        const looks = harness.watched();
        const now = looks.at(-1)!;
        if (now.at - told >= 290 || Date.now() >= until) {
          told = now.at;
          const white = looks.filter((look) => look.white.length > 0);
          process.stdout.write(
            `${JSON.stringify({ ...now, whiteLooks: white.length, firstWhite: white[0] ?? null, running: (await harness.snap())?.hero?.autoplay })}\n`,
          );
        }
      }

      // Assert
      const looks = harness.watched();
      expect(looks.length).toBeGreaterThan(MINUTES * 60);
      expect(looks.at(-1)!.seen).toBeGreaterThan(8);
      expect(looks.flatMap((look) => look.white)).toEqual([]);
    },
    (MINUTES + 3) * 60_000,
  );
});
