// Gameplay flows of the mobile client end to end (docs/mobile-redesign.md
// §6.7): the account screens, a fight, a task from an NPC and, on a phone,
// the Android back key and leaving the app, all against a live local server.
// Taps are real (mouse in a desktop Chrome, touches through `adb shell input`
// on the device tier); pass/fail reads what the server sent back (monster HP,
// mana, experience, the task list, the character list), never a local guess.
//
//   XLQY_E2E_SCRIPT=$PWD/test/review/flows-review.mjs XLQY_PAGE=<page origin> \
//   XLQY_WEB_ORIGINS=<page origin> ../web-companion/test/e2e/facade/run.sh
//
// test/review/run-android.sh runs it on a phone (XLQY_ANDROID_SERIAL).
// Needs a server started with --debug-simulation (run.sh does): the
// /debug/simulation/{combat,dialogue}/showcase routes place a monster and the
// starter task NPC next to the hero. The account and its password are made
// up for this run on the throwaway server.
import { execFileSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { enter, loadFacade, unionNames } from '../../../web-companion/test/e2e/facade/harness.mjs';
import { openReview } from './kit.mjs';

const mobileDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');

const HTTP = process.env.XLQY_E2E_HTTP;
if (!HTTP) throw new Error('run through web-companion/test/e2e/facade/run.sh');
const MONSTER = '红蝴蝶'; // level 1, 50 HP: a fresh hero kills it in a few hits
const TASK_NPC = '新手指导员';
const TASK = '启缘篇';
const SCREEN = { login: 0, select: 2, world: 4, create: 5 };
// XLQY_FLOW_PARTS picks parts (default: all). Without `account` the hero
// enters with the seeded resume-token account instead.
const PARTS = new Set((process.env.XLQY_FLOW_PARTS || 'account,others,combat,task,field,background,back-key').split(','));

const r = await openReview('test-artifacts/flows-review');
const { evaluate, until, shot, tap, tapPoint, typeInto, check, boot, enterSeeded, finish, device, sleep } = r;
const part = (name, fn) => (PARTS.has(name) ? r.part(name, fn) : Promise.resolve());
const snap = (expr) => evaluate(`(() => { const d = window.xlqyPhone.snapshot; return ${expr}; })()`);
const debug = async (route, params) => {
  const response = await fetch(`${HTTP}/debug/simulation/${route}?${new URLSearchParams(params)}`, { method: 'POST' });
  if (!response.ok) throw new Error(`${route}: ${response.status} ${await response.text()}`);
};
/** The on-screen point of an actor's body, and whether a tap there reaches the world (not the HUD). */
const actorPoint = (id) => evaluate(`(() => {
  const x = window.__xlqy; const a = x.frames.actors(performance.now()).find((a) => a.id === ${JSON.stringify(id)});
  const layer = document.querySelector('[data-world-overlay]'); if (!a || !layer) return null;
  const c = x.renderer.camera; const box = layer.getBoundingClientRect();
  const px = box.left + (a.x - c.x) * c.scale; const py = box.top + (a.y - 30 - c.y) * c.scale;
  const inside = px > 0 && py > 0 && px < innerWidth && py < innerHeight;
  return { x: px, y: py, world: inside && document.elementFromPoint(px, py) === layer };
})()`);
/** Wait for an actor named `name` drawn on screen where a tap reaches it, nearest to the hero first. */
const findActor = async (name, ms) => {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const ids = await snap(`(() => { const p = d.scene.player; const near = d.scene.entities.filter((e) => e.name === ${JSON.stringify(name)} && !(e.hp_max > 0 && e.hp <= 0))
      .sort((a, b) => Math.hypot(a.x - p.x, a.y - p.y) - Math.hypot(b.x - p.x, b.y - p.y));
      const drawn = new Set(window.__xlqy.frames.actors(performance.now()).map((a) => a.id));
      return near.filter((e) => drawn.has(e.id)).map((e) => e.id); })()`).catch(() => []);
    for (const id of ids) if ((await actorPoint(id).catch(() => null))?.world) return id;
    await sleep(250);
  }
  throw new Error(`no ${name} drawn on screen near the hero`);
};
/** Tap the actor where it is drawn (real touch), after checking nothing covers it. */
const tapActor = async (id) => {
  const p = await actorPoint(id);
  if (!p) throw new Error(`${id} is not drawn`);
  if (!p.world) throw new Error(`${id} is covered by the HUD or off screen at (${p.x.toFixed(0)}, ${p.y.toFixed(0)})`);
  await tapPoint(p.x, p.y);
};
const screen = () => snap('d.view.screen');
const status = () => snap('d.view.status ?? ""').catch(() => '');

const account = `e2e${randomBytes(4).toString('hex')}`;
const password = randomBytes(12).toString('hex');
const hero = '真机测试';

try {
  await boot();
  await until(`window.xlqyPhone.snapshot.view.screen === ${SCREEN.login}`, 20_000, 'login screen');
  await shot('00-login');

  // 1. Register, create a character, enter, log out, log back in: every step through the screens.
  await part('account', async () => {
    await typeInto('[data-screen="login"] input[name="account"]', account);
    await typeInto('[data-screen="login"] input[name="password"]', password);
    await tap('[data-action="register"]');
    // Registration signs in; with no character yet the client opens 创建角色 directly.
    await until(`[${SCREEN.select}, ${SCREEN.create}].includes(window.xlqyPhone.snapshot.view.screen)`, 15_000, `signed in after 注册 (status: ${await status()})`);
    check('注册新账号 makes an account on the server and signs in', true, account.replace(/.{4}$/, '****'));

    if ((await screen()) === SCREEN.select) await tap('[data-action="create"]');
    await until(`window.xlqyPhone.snapshot.view.screen === ${SCREEN.create}`, 5_000, 'create screen');
    await typeInto('[data-screen="character-create"] input[name="character-name"]', hero);
    await tap('[data-choices="profession"] [role="radio"]');
    await tap('[data-choices="gender"] [role="radio"]');
    await shot('01-create');
    await tap('[data-action="create-submit"]');
    await until(`window.xlqyPhone.snapshot.view.characters?.some((c) => c.name === ${JSON.stringify(hero)})
      || window.xlqyPhone.snapshot.view.screen === ${SCREEN.world}`, 15_000, `the new character (status: ${await status()})`);
    if ((await screen()) !== SCREEN.world) {
      await tap(`[data-character="${hero}"]`);
      await tap('[data-action="enter"]');
    }
    await until(`window.xlqyPhone.snapshot.view.screen === ${SCREEN.world} && Boolean(window.xlqyPhone.snapshot.scene)`, 30_000, 'the world');
    await until('Boolean(window.__xlqy) && window.__xlqy.stats().counters.instances > 0', 30_000, 'first frame');
    const sheet = await snap('({ name: d.view.sheet?.name, level: d.scene.player.level, map: d.view.sheet?.map })');
    check('创建角色 then 进入游戏 enters the world as the new character', sheet.name === hero, JSON.stringify(sheet));
    await sleep(1500);
    await shot('02-world');

    await tap('[data-menu="settings"]');
    await tap('[data-action="logout"]');
    await until(`window.xlqyPhone.snapshot.view.screen === ${SCREEN.login}`, 15_000, 'login screen after 退出登录');
    check('退出登录 returns to the login screen', true);

    await typeInto('[data-screen="login"] input[name="account"]', account);
    await typeInto('[data-screen="login"] input[name="password"]', password);
    await tap('[data-action="login"]');
    await until(`window.xlqyPhone.snapshot.view.screen === ${SCREEN.select}`, 15_000, `character list after 登录 (status: ${await status()})`);
    const listed = await snap(`d.view.characters.map((c) => \`\${c.name} \${c.level}级\`)`);
    check('登录 with the password lists the character the server saved', listed.some((c) => c.startsWith(hero)), JSON.stringify(listed));
    await tap(`[data-character="${hero}"]`);
    await tap('[data-action="enter"]');
    await until(`window.xlqyPhone.snapshot.view.screen === ${SCREEN.world} && Boolean(window.xlqyPhone.snapshot.scene)`, 30_000, 'the world again');
    await until('Boolean(window.__xlqy) && window.__xlqy.stats().counters.instances > 0', 30_000, 'first frame again');
    check('进入游戏 after a fresh login enters the world again', (await snap('d.view.sheet?.name')) === hero);
  });

  if (!PARTS.has('account')) await enterSeeded('真机流程');
  if ((await screen()) !== SCREEN.world) throw new Error('not in the world: the fight and the task need a hero');
  await sleep(1500);

  // 2. Another player: a 儒家 (mage) character run from Node next to the hero
  // is drawn with the mage body and faces where it runs.
  await part('others', async () => {
    const tokens = Object.fromEntries(readFileSync(process.env.XLQY_E2E_TOKENS, 'utf8').trim().split('\n').map((l) => l.split(' ')));
    const schema = process.env.XLQY_E2E_SCHEMA;
    const mod = await loadFacade(path.join(mobileDir, 'src', 'generated', 'facade'));
    const options = { url: process.env.XLQY_E2E_WS, c2sNames: unionNames(schema, 'AnyC2s'), s2cNames: unionNames(schema, 'AnyS2c'),
      latencyMs: 0, navDir: path.join(mobileDir, 'dist', 'nav') };
    const name = '儒家同伴';
    const account = { account: 'e2eobs1', token: tokens.e2eobs1, character: name, profession: 1 };
    (await enter(mod, options, account)).close();
    await sleep(1500);
    const at = await snap('({ x: d.scene.player.x, y: d.scene.player.y })');
    const key = `xlqy3:char:e2eobs1:${name}`;
    const redis = (...args) => execFileSync('redis-cli', ['-p', process.env.XLQY_E2E_REDIS_PORT, ...args], { encoding: 'utf8' });
    const record = JSON.parse(redis('HGET', key, 'data'));
    record.player.x = at.x - 96;
    record.player.y = at.y;
    redis('HSET', key, 'data', JSON.stringify(record));
    const other = await enter(mod, options, account);
    try {
      const find = `window.__xlqy.frames.actors(performance.now()).find((a) => a.name === ${JSON.stringify(name)})`;
      await until(`Boolean(${find})`, 10_000, `${name} drawn next to the hero`);
      const look = await evaluate(`${find}.look`);
      check('another 儒家 player is drawn with the mage body', /^player\/mage-/.test(look), look);
      // Run it east for 2 s; while the phone draws it running, its facing must
      // be the other client's own (the walker's, a path may bend).
      const seen = [];
      const end = Date.now() + 2000;
      while (Date.now() < end) {
        other.act((f) => f.stick(1, 0, Date.now()));
        const own = other.combat().direction;
        const a = await evaluate(`(() => { const a = ${find}; return a ? [a.action, a.direction] : null; })()`);
        if (a) seen.push([...a, own]);
        await sleep(100);
      }
      other.act((f) => f.stick_release());
      // Its own facing is the stick's aim; a path that bends round an obstacle
      // runs an octant off it, so one octant either way counts as facing
      // where it runs (the old bug drew its last stop's facing all along).
      const running = seen.filter(([action]) => action === 1);
      const octant = (a, b) => Math.min((a - b + 8) % 8, (b - a + 8) % 8);
      const agree = running.filter(([, drawn, own]) => octant(drawn, own) <= 1).length;
      check('another running player faces where it runs (its own facing, within an octant)', running.length > 0 && agree >= running.length * 0.8,
        `${agree}/${running.length} running samples agree; drawn:own ${JSON.stringify([...new Set(running.map(([, d, o]) => `${d}:${o}`))])}`);
      await shot('03-other-player');
    } finally {
      other.close();
    }
  });

  // 3. A fight: tap a monster, cast a skill at it, kill it.
  await part('combat', async () => {
    const at = await snap('({ x: d.scene.player.x, y: d.scene.player.y, map: d.view.sheet.map })');
    await debug('combat/showcase', { map: at.map, name: MONSTER, x: at.x + 160, y: at.y + 40, count: 1, reset: true });
    const id = await findActor(MONSTER, 10_000);
    const before = await snap(`({ hp: d.scene.entities.find((e) => e.id === ${JSON.stringify(id)}).hp, exp: d.scene.player.exp_text, mana: d.scene.player.mana })`);
    await shot('03-monster');
    await tapActor(id);
    await until(`document.querySelector('[data-hud="target"]')?.dataset.targetId === ${JSON.stringify(id)}`, 5_000, 'the target card');
    await until(`(() => { const e = window.xlqyPhone.snapshot.scene.entities.find((e) => e.id === ${JSON.stringify(id)}); return !e || e.hp < ${before.hp}; })()`, 15_000, 'the monster losing HP');
    const hpAfterHit = await snap(`d.scene.entities.find((e) => e.id === ${JSON.stringify(id)})?.hp ?? 0`);
    check('tapping a monster locks it and the server reports its HP falling', true, `${MONSTER} ${before.hp} -> ${hpAfterHit}`);

    // F-key: the first of F1..F4 (the HUD's) holding an attack skill the hero has learned.
    const slot = await snap(`d.scene.quick_skills.slice(0, 4).findIndex((sid) => { const k = d.scene.skills.find((s) => s.id === sid);
      return k && k.offensive && !k.passive && k.level > 0 && !k.pick_refusal; })`);
    const alive = await snap(`Boolean(d.scene.entities.find((e) => e.id === ${JSON.stringify(id)} && e.hp > 0))`);
    if (slot < 0) {
      check('the hero has an attack skill on the quick bar', false, await snap('JSON.stringify(d.scene.quick_skills)'));
    } else if (alive) {
      const skill = await snap(`(() => { const id = d.scene.quick_skills[${slot}]; const k = d.scene.skills.find((s) => s.id === id);
        return { id, name: k.name, cost: k.mana_cost, level: k.level }; })()`);
      const was = await snap(`({ mana: d.scene.player.mana, hp: d.scene.entities.find((e) => e.id === ${JSON.stringify(id)})?.hp ?? 0 })`);
      await tap(`[data-skill-slot="${slot}"]`);
      // Server truth: the cast spends its mana (when it costs any) and the server's monster HP falls.
      const spent = skill.cost > 0 ? `window.xlqyPhone.snapshot.scene.player.mana < ${was.mana}` : 'true';
      const name = `F${slot + 1} casts ${skill.name} at the target: the server takes its cost and the monster's HP falls`;
      await until(`(${spent}) && (() => { const e = window.xlqyPhone.snapshot.scene.entities.find((e) => e.id === ${JSON.stringify(id)}); return !e || e.hp < ${was.hp}; })()`, 8_000, `${skill.name} landing`)
        .then(async () => check(name, true, `mana ${was.mana} -> ${await snap('d.scene.player.mana')} (cost ${skill.cost}), HP ${was.hp} -> ${await snap(`d.scene.entities.find((e) => e.id === ${JSON.stringify(id)})?.hp ?? 0`)}`))
        .catch(async (e) => check(name, false, `${e.message}; cost ${skill.cost}, mana ${was.mana} -> ${await snap('d.scene.player.mana')}, toast: ${await evaluate(`[...document.querySelectorAll('.toast')].map((t) => t.textContent).join(' | ')`).catch(() => '')}`));
    }

    // One 攻击 press fights on alone (F1..F4 in turn, swings between) until the server reports the kill.
    if (await snap(`Boolean(d.scene.entities.find((e) => e.id === ${JSON.stringify(id)} && e.hp > 0))`)) {
      await tap('[data-hud="attack"]');
      await until(`document.querySelector('[data-hud="attack"]')?.dataset.autoAttack === '1'
        || !window.xlqyPhone.snapshot.scene.entities.some((e) => e.id === ${JSON.stringify(id)} && e.hp > 0)`, 3_000, '攻击 lighting up');
      check('one 攻击 press starts the auto attack (the button lights)', true);
      await until(`!window.xlqyPhone.snapshot.scene.entities.some((e) => e.id === ${JSON.stringify(id)} && e.hp > 0)`, 40_000, 'the auto attack finishing the monster')
        .catch((e) => check('the auto attack fights on without more taps', false, e.message));
    }
    const after = await snap(`({ gone: !d.scene.entities.some((e) => e.id === ${JSON.stringify(id)} && e.hp > 0), exp: d.scene.player.exp_text })`);
    check('the monster dies on the server and the hero gains experience', after.gone && after.exp !== before.exp, `exp ${before.exp} -> ${after.exp}`);
    await shot('04-after-fight');
  });

  // 4. A task: tap the starter NPC, answer its dialogue, the server lists the task.
  await part('task', async () => {
    const at = await snap('({ x: d.scene.player.x, y: d.scene.player.y, map: d.view.sheet.map })');
    await debug('dialogue/showcase', { source_map: at.map, map: at.map, name: TASK_NPC, x: at.x - 160, y: at.y + 40 });
    const id = await findActor(TASK_NPC, 10_000);
    // 对话 on the HUD, not a tap on the NPC: ⇄ steps through the NPCs in
    // reach until 对话 names this one, then a press walks there and talks.
    await until(`Boolean(document.querySelector('[data-action="talk"]'))`, 5_000, 'the 对话 button');
    const named = [];
    for (let i = 0; i < 8; i++) {
      const target = await evaluate(`document.querySelector('[data-action="talk"]')?.dataset.talkTarget ?? ''`);
      named.push(await evaluate(`document.querySelector('[data-action="talk"] small')?.textContent ?? ''`));
      if (target === id) break;
      if (!(await evaluate(`Boolean(document.querySelector('[data-action="talk-next"]'))`))) break;
      await tap('[data-action="talk-next"]');
    }
    const chosen = await evaluate(`document.querySelector('[data-action="talk"]')?.dataset.talkTarget ?? ''`);
    check(`对话 names the NPCs in reach and ⇄ reaches ${TASK_NPC}`, chosen === id, `named in turn: ${JSON.stringify(named)}`);
    await shot('05-talk-button');
    await tap('[data-action="talk"]');
    await until(`Boolean(window.xlqyPhone.snapshot.view.play?.dialogue) && Boolean(document.querySelector('[data-sheet="dialogue"]'))`, 15_000, 'the dialogue');
    check(`对话 walks to ${TASK_NPC} and opens its dialogue`, true);
    await shot('05-dialogue');
    for (let i = 0; i < 10; i++) {
      if (await snap(`(d.view.play?.tasks?.titles ?? []).some((t) => t.includes(${JSON.stringify(TASK)}))`)) break;
      const next = await evaluate(`document.querySelector('[data-sheet="dialogue"] [data-choice="0"]') ? '[data-sheet="dialogue"] [data-choice="0"]'
        : document.querySelector('[data-action="dialogue-continue"]') ? '[data-action="dialogue-continue"]' : ''`);
      if (!next) { await sleep(600); continue; }
      await tap(next);
      await sleep(700);
    }
    const titles = await snap('d.view.play?.tasks?.titles ?? []');
    check(`answering the dialogue accepts 【${TASK}】: the server's task list has it`, titles.some((t) => t.includes(TASK)), JSON.stringify(titles));
    // 结束对话 as a player does, until the server has no dialogue open (a Talk
    // pages through; its 游戏帮助 menu must take 结束对话 as 取消).
    const pages = [];
    for (let i = 0; i < 6 && (await snap('Boolean(d.view.play?.dialogue)')); i++) {
      pages.push(await snap('d.view.play.dialogue.text.replace(/<[^>]*>/g, "").slice(0, 12)'));
      await tap('[data-action="dialogue-end"]');
      await sleep(900);
    }
    const open = await snap('Boolean(d.view.play?.dialogue)');
    check(`结束对话 closes ${TASK_NPC}'s dialogue`, !open, `${pages.length} presses over ${JSON.stringify(pages)}${open ? `; toast: ${await evaluate(`[...document.querySelectorAll('.toast')].map((t) => t.textContent).join(' | ')`)}` : ''}`);
    await sleep(300);
    await tap('[data-menu="tasks"]');
    await sleep(500);
    const shown = await evaluate(`document.querySelector('[data-panel="tasks"]')?.textContent ?? ''`);
    check(`the 任务 panel shows 【${TASK}】`, shown.includes(TASK));
    await shot('06-tasks');
    await evaluate('window.__xlqyHandleBack()');
  });

  // 5. The fields outside 杭州城's walls: the ground has no dark seam lines
  // (the bake used to pull the atlas's transparent padding in at tile edges,
  // every 215 chunk texels) and every monster around the hero is drawn.
  await part('field', async () => {
    // The fight's showcase cleared 杭州城's own monsters: put the population back.
    await debug('map/restore', { map: '杭州城' });
    const who = PARTS.has('account') ? { account, character: hero } : { account: 'e2eactor', character: '真机流程' };
    await tap('[data-menu="settings"]');
    await tap('[data-action="logout"]');
    await until(`window.xlqyPhone.snapshot.view.screen === ${SCREEN.login}`, 15_000, 'login screen');
    const key = `xlqy3:char:${who.account}:${who.character}`;
    const redis = (...args) => execFileSync('redis-cli', ['-p', process.env.XLQY_E2E_REDIS_PORT, ...args], { encoding: 'utf8' });
    const record = JSON.parse(redis('HGET', key, 'data'));
    record.player.x = 16_800; // 山鸡, 红蚂蚁, 花蝴蝶, 野山羊, 赤血蝶 graze here
    record.player.y = 15_696;
    redis('HSET', key, 'data', JSON.stringify(record));
    if (PARTS.has('account')) {
      await typeInto('[data-screen="login"] input[name="account"]', account);
      await typeInto('[data-screen="login"] input[name="password"]', password);
      await tap('[data-action="login"]');
      await until(`window.xlqyPhone.snapshot.view.screen === ${SCREEN.select}`, 15_000, 'character list');
      await tap(`[data-character="${hero}"]`);
      await tap('[data-action="enter"]');
      await until(`window.xlqyPhone.snapshot.view.screen === ${SCREEN.world} && Boolean(window.xlqyPhone.snapshot.scene)`, 30_000, 'the field');
    } else {
      await enterSeeded(who.character);
    }
    await sleep(6000);
    const seams = await evaluate(`new Promise((resolve) => {
      const rd = window.__xlqy.renderer; const gl = rd.gl; const prev = rd.onFrame;
      rd.onFrame = (now) => { prev?.(now); rd.onFrame = prev;
        const w = gl.drawingBufferWidth, h = gl.drawingBufferHeight, px = new Uint8Array(w * h * 4);
        gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
        const col = new Float64Array(w), row = new Float64Array(h);
        for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const i = (y * w + x) * 4; const v = px[i] + px[i + 1] + px[i + 2]; col[x] += v / h; row[y] += v / w; }
        const worst = (a) => { let min = 1, at = -1; for (let i = 3; i < a.length - 3; i++) { const nb = (a[i - 3] + a[i + 3]) / 2; if (nb > 40 && a[i] / nb < min) { min = a[i] / nb; at = i; } } return [Number(min.toFixed(2)), at]; };
        resolve({ col: worst(col), row: worst(row) });
      };
    })`);
    check('the field ground has no dark seam lines (drawn screen, every column and row within 0.8 of its neighbours)',
      seams.col[0] >= 0.8 && seams.row[0] >= 0.8, `darkest column ${seams.col[0]} at ${seams.col[1]}, darkest row ${seams.row[0]} at ${seams.row[1]}`);
    const monsters = await snap(`(() => { const p = d.scene.player; const drawn = new Map(window.__xlqy.frames.actors(performance.now()).map((a) => [a.id, a]));
      const near = d.scene.entities.filter((e) => e.kind === 'enemy' && e.hp > 0 && Math.abs(e.x - p.x) < 600 && Math.abs(e.y - p.y) < 300);
      return near.map((e) => { const a = drawn.get(e.id); return [e.name, Boolean(a && a.look && !Number.isNaN(a.top))]; }); })()`);
    const hidden = monsters.filter(([, shown]) => !shown).map(([n]) => n);
    if (device) {
      check('every monster around the hero in the field is drawn', monsters.length > 0 && hidden.length === 0,
        `${monsters.length - hidden.length}/${monsters.length} drawn${hidden.length ? `; not drawn: ${hidden.join(', ')}` : ''}`);
    } else {
      // The browser build carries a subset atlas; the APK's full atlas has every monster.
      console.log(`note: field monsters drawn ${monsters.length - hidden.length}/${monsters.length} (subset atlas, not checked)`);
    }
    await shot('07-field');
  });

  if (device) {
    // 5. Leaving the app for a while and coming back keeps the game.
    await part('background', async () => {
      await evaluate("window.__e2eMark = 'kept'");
      device.key('KEYCODE_HOME');
      await sleep(10_000);
      const away = device.foreground();
      device.relaunch();
      await sleep(1500);
      const kept = await evaluate('window.__e2eMark').catch(() => 'page gone');
      await until(`window.xlqyPhone.snapshot.connected && window.xlqyPhone.snapshot.view.screen === ${SCREEN.world}`, 15_000, 'in the world after coming back');
      check('after 10 s in the background the game comes back without a reload, still connected', !away && kept === 'kept', `away: ${!away}, page: ${kept}`);
      // The server still moves the hero: tap open ground a little to the right.
      const from = await snap('d.scene.player.x');
      const ground = await evaluate(`(() => { const l = document.querySelector('[data-world-overlay]').getBoundingClientRect();
        return { x: l.left + l.width * 0.62, y: l.top + l.height * 0.5 }; })()`);
      await tapPoint(ground.x, ground.y);
      await until(`Math.abs(window.xlqyPhone.snapshot.scene.player.x - ${from}) > 20`, 8_000, 'the hero walking after coming back')
        .then(() => check('a ground tap after coming back walks the hero', true))
        .catch((e) => check('a ground tap after coming back walks the hero', false, e.message));
    });

    // 6. The Android back key goes through the shell: panels first, then 再按一次退出.
    await part('back-key', async () => {
      // Record what the page's back hook answers (wrapped again before each press: a render may re-install it).
      const wrap = () => evaluate(`(() => { const h = window.__xlqyHandleBack; if (!h || h.__log) return;
        const w = () => { const v = h(); (window.__backLog ||= []).push(v); return v; }; w.__log = 1; window.__xlqyHandleBack = w; })()`);
      const press = async () => { await wrap(); device.key('KEYCODE_BACK'); };
      const why = async () => `hook answered ${JSON.stringify(await evaluate('window.__backLog ?? []').catch(() => 'page gone'))}, dialogue state: ${await snap('Boolean(d.view.play?.dialogue)').catch(() => '?')}`;
      await tap('[data-menu="bag"]');
      await until(`Boolean(document.querySelector('[data-panel="bag"]'))`, 3_000, 'the bag panel');
      await press();
      await until(`document.querySelectorAll('[data-panel]').length === 0`, 3_000, 'the panel closing on back');
      check('the Android back key closes the open panel and keeps the game', device.foreground());
      await sleep(2500);
      await press();
      await sleep(2500); // past the 2 s window: the next back starts a new one
      const answered = await evaluate('window.__backLog ?? []');
      check('one back with nothing open keeps the game (再按一次退出)',
        answered.at(-1) === false && device.foreground() && (await snap('d.view.screen')) === SCREEN.world, await why());
      const before = await why();
      const first = Date.now();
      await press();
      await sleep(400);
      await press();
      const gap = Date.now() - first;
      let closed = false;
      for (let i = 0; i < 15 && !closed; i++) { await sleep(200); closed = !device.foreground(); }
      check('a second back within 2 s closes the game', closed, closed ? `backs ${gap} ms apart` : `backs ${gap} ms apart; ${before}; then ${await why()}`);
    });
  }
} catch (error) {
  await shot('failure').catch(() => {});
  check('review ran to the end', false, error.message);
}
await finish();
