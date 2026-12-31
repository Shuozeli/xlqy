import { readFileSync } from 'node:fs';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

/**
 * A name in a quest's text is tapped, and the character goes there. World and
 * plan are those of the desktop suite `quest_links_pwright_e2e`;
 * `XLQY_QUEST_LINKS_DIR` names the output of its test over every step of every
 * main quest, to play all of them here too.
 */
const REPO = path.resolve(import.meta.dirname, '..', '..', '..');
const ALL = process.env.XLQY_QUEST_LINKS_DIR;
const read = (file: string) => JSON.parse(readFileSync(file, 'utf8'));
const WORLD = read(
  ALL
    ? path.join(ALL, 'world.json')
    : path.join(REPO, 'server/crates/test-world/tests/fixtures/quest-links.world.json'),
);
const PLAN = read(ALL ? path.join(ALL, 'plan.json') : path.join(REPO, 'client/test/quest-links-plan.json'));

type Item = { title: string; step: number; link?: string; map?: string; expect: string[] };
type Row = { name: string; x: number; y: number };
type Run = [text: string, color: string, link: number];

const FIXED: Record<string, Row[]> = read(path.join(REPO, 'data/monsters/by_map.json'));
/** As close as the walk brings a character to somebody behind a counter. */
const BESIDE = 400;

describe('31 · Links in quest texts', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, defaultPassword: 'dev', recordSlug: 'e2e_31_quest_links' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  const guide = async () => (await harness.snap()).guide;

  async function acceptPrologue(): Promise<void> {
    await harness.act('guide_find', '故事老人');
    await harness.waitUntil(async () => ((await harness.snap()).convo ? true : null), 30_000, '故事老人 talks');
    for (let page = 0; page < 80; page++) {
      const convo = (await harness.snap()).convo;
      if (!convo) break;
      const choice = convo.choices?.[0];
      if (convo.requiresResponse) {
        if (choice) await harness.act('dialogue_choose', '', choice.idx);
        else await harness.act('dialogue_continue');
      }
      await sleep(200);
    }
    await harness.waitUntil(
      async () => ((await harness.snap()).tasks.quests.some((quest: any) => quest.title === '序言') ? true : null),
      8_000,
      '序言 accepted',
    );
  }

  /** The system lines after number `from`. */
  const said = async (from: number): Promise<string[]> =>
    ((await harness.snap()).hud.log.system as { n: number; text: string }[])
      .filter((line) => line.n > from)
      .map((line) => line.text);

  /** Tap over the lines of the quest until the wanted link answers. */
  async function tapLink(item: Item): Promise<{ link: string; status: string } | null> {
    await harness.tapHud('menu.task');
    await harness.waitForHud('sheet.tasks', 5_000);
    const linked = (one: any) => [...one.textRuns, ...one.descRuns].flat().some(([, , link]: Run) => link >= 0);
    const quest: any = await harness.waitUntil(
      async () =>
        (await harness.snap()).tasks.quests.find((one: any) => one.title === item.title && linked(one)) ?? null,
      6_000,
      `${item.title} with a link`,
    );
    await harness.tapHud(`tasks.row.${quest.idx}`);
    await sleep(300);
    for (const [id, lines] of [
      ['tasks.text', quest.textRuns],
      ['tasks.desc', quest.descRuns],
    ] as [string, Run[][]][]) {
      const runs = lines.flat().filter(([text, , link]) => link >= 0 && text.startsWith(item.link ?? ''));
      if (runs.length === 0) continue;
      await harness.waitForHud(id, 4_000);
      await sleep(400);
      const [x, y, width, height] = (await harness.hudMap())[id];
      for (let row = y + 12; row < y + height; row += 14) {
        for (let at = x + 8; at < x + width; at += 18) {
          harness.adb('shell', 'input', 'swipe', `${at}`, `${row}`, `${at}`, `${row}`, '35');
          await sleep(60);
          // A tap on a link closes the window.
          if ((await harness.hudMap())['sheet.tasks']) continue;
          const status = String((await guide()).status);
          if (!item.link || !(await guide()).active || status.includes(item.link)) return { link: runs[0][0], status };
          await harness.act('guide_stop');
          return tapLink(item);
        }
      }
    }
    await harness.tapHud('sheet.tasks.close');
    return null;
  }

  async function follow(item: Item): Promise<Record<string, unknown>> {
    const before = await harness.snap();
    const started = before.hero;
    const tapped = await tapLink(item);
    if (!tapped) return { ...item, result: 'no link' };
    let hero = started;
    for (let tick = 0; tick < 1800; tick++) {
      const snap = await harness.snap();
      hero = snap.hero;
      if (!snap.guide.active) break;
      await sleep(500);
    }
    await sleep(600);
    hero = (await harness.snap()).hero;
    const lines = await said(before.hud.log.n);
    const words = lines.join(' ') + tapped.status;
    const name = tapped.status.split('找')[1] ?? item.link ?? '';
    const near = (FIXED[hero.map] ?? []).some(
      (row) => row.name === name && Math.hypot(row.x - hero.x, row.y - hero.y) <= BESIDE,
    );
    const onMap = tapped.status.includes(hero.map) && (!item.map || item.map === hero.map);
    let result = 'lost';
    if (/说话前往/.test(words)) result = 'ferry';
    else if (/没有步行的路|你已经在|四处走动/.test(words)) result = 'told';
    else if (onMap && (near || !(FIXED[hero.map] ?? []).some((row) => row.name === name))) result = 'reached';
    return {
      quest: item.title,
      step: item.step,
      ...tapped,
      from: [started.map, Math.round(started.x), Math.round(started.y)],
      to: [hero.map, Math.round(hero.x), Math.round(hero.y)],
      said: lines,
      result,
    };
  }

  it.each(PLAN.characters as { account: string; accept_prologue?: boolean; quests: Item[] }[])(
    '$account goes where the text says',
    async (character) => {
      // Arrange
      await harness.launchApp({ clearData: true });
      await harness.loginExisting({ account: character.account, password: 'dev', charIndex: 0 });
      if (character.accept_prologue) await acceptPrologue();

      // Act
      const results = [];
      for (const item of character.quests) {
        results.push(await follow(item));
        console.log(JSON.stringify(results.at(-1)));
      }

      // Assert
      results.forEach((result, at) => {
        expect(character.quests[at].expect, JSON.stringify(result)).toContain(result.result);
      });
      harness.assertNoJsExceptions();
    },
    ALL ? 3_600_000 : 1_800_000,
  );
});
