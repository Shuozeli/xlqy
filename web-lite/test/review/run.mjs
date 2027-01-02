// Review recordings of the phone client on a real server.
//
//   XLQY_PHONE_URL=http://<host>:<port>/ node test/review/run.mjs [scenario ...]
//
// Each scenario plays through the UI like a player and leaves, under
// test-artifacts/review/<scenario>/: step screenshots, the session video
// (webm) and a GIF; test-artifacts/review/index.html shows them all with the
// checks, so a reviewer never has to play.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { launch, openPhone } from './phone.mjs';
import * as mainQuest from './main_quest.mjs';
import * as combat from './combat.mjs';
import * as cycle from './cycle.mjs';
import * as mapTour from './map_tour.mjs';
import { scenario as afkDungeon } from './afk_dungeon.mjs';
import * as buttons from './buttons.mjs';
import * as firstHour from './first_hour.mjs';
import * as features from './features.mjs';
import { report } from './report.mjs';

const SCENARIOS = {
  'first-hour': firstHour, features, buttons, 'map-tour': mapTour, 'main-quest': mainQuest, combat, cycle,
  'afk-trial': afkDungeon('afk-trial'), 'afk-qixing': afkDungeon('afk-qixing'), 'afk-huayu': afkDungeon('afk-huayu'),
};
const base = process.env.XLQY_PHONE_URL;
if (!base) throw new Error('XLQY_PHONE_URL is required');
// A seeded test world: point the page at its socket (`?ws-url=`).
const url = process.env.XLQY_PHONE_WS ? `${base}${base.includes('?') ? '&' : '?'}ws-url=${encodeURIComponent(process.env.XLQY_PHONE_WS)}` : base;
const out = path.resolve(process.env.XLQY_REVIEW_OUTPUT ?? 'test-artifacts/review');
const DEFAULT = ['first-hour', 'buttons', 'map-tour', 'main-quest', 'combat', 'cycle'];
const names = process.argv.slice(2).length ? process.argv.slice(2) : DEFAULT;
const browser = await launch();
const results = [];
for (const name of names) {
  const scenario = SCENARIOS[name];
  console.log(`▶ ${name}: ${scenario.title}`);
  const dir = path.join(out, name);
  const phone = await openPhone(browser, dir, url);
  let crash = '';
  try {
    await scenario.run(phone, {});
  } catch (error) {
    crash = String(error?.stack ?? error);
    console.log(`  ✗ ${crash.split('\n')[0]}`);
    await phone.step(`中断：${crash.split('\n')[0].slice(0, 80)}`).catch(() => {});
  }
  phone.check('no page errors', phone.errors.length === 0, phone.errors.slice(0, 3));
  const video = await phone.close();
  let gif = '';
  if (video) {
    renameSync(video, path.join(dir, 'session.webm'));
    gif = 'session.gif';
    // A time-lapse GIF (x4) so a 6-minute session reviews in 90 s and stays small.
    execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-i', path.join(dir, 'session.webm'), '-vf',
      'setpts=PTS/4,fps=4,scale=240:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=64[p];[b][p]paletteuse=dither=bayer:bayer_scale=3', path.join(dir, gif)]);
  }
  const result = { name, title: scenario.title, steps: phone.steps, checks: phone.checks, crash, gif, video: video ? 'session.webm' : '', at: new Date().toISOString() };
  writeFileSync(path.join(dir, 'result.json'), JSON.stringify(result));
  results.push(result);
}
await browser.close();
// The review page shows every scenario ever recorded here (latest run each),
// in catalogue order, not just this run's.
const order = Object.keys(SCENARIOS);
const all = readdirSync(out)
  .filter((d) => existsSync(path.join(out, d, 'result.json')))
  .map((d) => JSON.parse(readFileSync(path.join(out, d, 'result.json'), 'utf8')))
  .sort((a, b) => order.indexOf(a.name) - order.indexOf(b.name));
writeFileSync(path.join(out, 'index.html'), report(all));
const failed = results.flatMap((r) => r.checks).filter((c) => !c.ok).length + results.filter((r) => r.crash).length;
console.log(`report: ${path.join(out, 'index.html')} (${failed ? `${failed} failing` : 'all passing'})`);
process.exit(failed ? 1 : 0);
