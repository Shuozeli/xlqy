// A new player's first steps, in a fixed order: take and hand in 【手足情深】,
// kill monsters until something drops, pick it up, then lose the connection.
import { wait } from './phone.mjs';
import { registerAndCreate, tapActor } from './player.mjs';

export const title = '交任务 · 打怪拾取 · 断线重连';

const read = (phone) => phone.page.evaluate(() => {
  const { scene: s, view: v } = window.xlqyPhone.snapshot;
  return {
    screen: v.screen, status: v.status, map: v.sheet?.map, exp: s?.player.exp_text, level: s?.player.level,
    bag: v.sheet?.bag.reduce((n, i) => n + i.quantity, 0) ?? 0, items: v.sheet?.bag.map((i) => `${i.name}×${i.quantity}`) ?? [],
    tasks: v.play?.tasks.titles.map((t, i) => `${t}${v.play.tasks.finished[i] ? '✓' : ''}`) ?? [], done: v.play?.tasks.done ?? 0,
    drops: s?.entities.filter((e) => e.kind === 'item' || e.kind === 'drop' || e.interaction === 4).map((e) => ({ name: e.name, x: e.x, y: e.y })) ?? [],
    x: s?.player.x, y: s?.player.y, gold: s?.player.gold_text,
  };
});

async function talkThrough(phone, npc) {
  await phone.tap('[data-hud=map]');
  await phone.page.waitForSelector('[data-sheet=map]');
  await phone.type('input[name=map-filter]', npc);
  await phone.tap(`[data-map-npc="${npc}"] [data-action=go-npc]`);
  await phone.page.waitForSelector('[data-sheet=dialogue]', { timeout: 180000 });
  const lines = [];
  for (let i = 0; i < 12 && (await phone.visible('[data-sheet=dialogue]')); i++) {
    lines.push(await phone.page.locator('.dialogue-text').innerText());
    if (i === 1) await phone.step(`与${npc}对话`);
    const next = (await phone.visible('[data-choice="0"]')) ? '[data-choice="0"]' : (await phone.visible('[data-action=dialogue-continue]')) ? '[data-action=dialogue-continue]' : '[data-action=dialogue-end]';
    await phone.tap(next).catch(() => {});
    await wait(900);
  }
  return lines;
}

export async function run(phone) {
  const account = `fh${Date.now().toString(36).slice(-6)}`;
  await registerAndCreate(phone, account, `新${account.slice(-4)}`);
  await phone.step('进入世界');
  await phone.tap('[data-action=dismiss-notice]');
  const start = await read(phone);

  await talkThrough(phone, '程仁');
  const taken = await read(phone);
  phone.check('程仁给任务「手足情深」', taken.tasks.some((t) => t.includes('手足情深')), taken.tasks);
  await phone.tap('[data-menu=tasks]');
  await phone.page.waitForSelector('[data-sheet=tasks]');
  await phone.step('任务面板');
  await phone.tap('[data-action=close-sheet]');
  await talkThrough(phone, '程义');
  await wait(1500);
  const handed = await read(phone);
  await phone.step('交任务');
  phone.check('程义收下，任务完成并给经验', handed.done > start.done || handed.exp !== taken.exp, { tasks: handed.tasks, done: [start.done, handed.done], exp: [taken.exp, handed.exp] });

  await phone.page.evaluate(() => window.xlqyPhone.act((f) => f.walk_to_pos(7100, 12950)));
  await phone.page.waitForFunction(() => { const p = window.xlqyPhone.snapshot.scene.player; return Math.hypot(p.x - 7100, p.y - 12950) < 300; }, null, { timeout: 240000, polling: 1000 }).catch(() => {});
  let kills = 0;
  let picked = null;
  const seen = [];
  const until = Date.now() + 240000;
  while (Date.now() < until && !picked) {
    const now = await read(phone);
    if (now.drops.length) {
      const drop = now.drops[0];
      await phone.step(`掉落：${drop.name}`);
      seen.push(drop.name);
      await phone.page.evaluate(({ x, y }) => window.xlqyPhone.act((f) => f.walk_to_pos(x + 40, y)), drop);
      await wait(2000);
      const at = await phone.page.evaluate(({ x, y }) => { const c = window.xlqyCamera; return { x: (x - c.cx) * c.scale + c.width / 2, y: (y - 8 - c.cy) * c.scale + c.height / 2 }; }, drop);
      await phone.page.touchscreen.tap(at.x, at.y);
      await wait(2500);
      const after = await read(phone);
      if (after.bag > now.bag || after.gold !== now.gold) picked = { drop: drop.name, bag: [now.bag, after.bag], gold: [now.gold, after.gold] };
      continue;
    }
    const enemy = await phone.page.evaluate(() => {
      const s = window.xlqyPhone.snapshot.scene;
      return s.entities.filter((e) => e.kind === 'enemy' && e.hp > 0).map((e) => ({ name: e.name, x: e.x, y: e.y, d: Math.hypot(e.x - s.player.x, e.y - s.player.y) })).sort((a, b) => a.d - b.d)[0] ?? null;
    });
    if (!enemy) { await wait(1500); continue; }
    if (!(await tapActor(phone, enemy.name))) {
      await phone.page.evaluate(({ x, y }) => window.xlqyPhone.act((f) => f.walk_to_pos(x, y)), enemy);
      await wait(2500);
      continue;
    }
    for (let i = 0; i < 10; i++) { await wait(1000); if ((await read(phone)).exp !== now.exp) { kills++; break; } }
    if (kills === 1) await phone.step(`打死第一只 ${enemy.name}`);
  }
  phone.check('打怪', kills > 0, { kills });
  phone.check('掉落点一下就捡进背包', Boolean(picked), picked ?? { seen });
  await phone.step('拾取后');

  const before = await read(phone);
  await phone.page.evaluate(() => window.xlqyPhone.ws.close());
  await wait(600);
  await phone.step('连接断开的瞬间');
  const back = await phone.page.waitForFunction(() => { const d = window.xlqyPhone.snapshot; return d.connected && d.view.screen === 4 && d.scene; }, null, { timeout: 60000 }).then(() => true, () => false);
  await wait(2500);
  const after = await read(phone);
  await phone.step('重连之后');
  phone.check('断线后自动回到原地', back && after.map === before.map && Math.hypot(after.x - before.x, after.y - before.y) < 400, { screen: [before.screen, after.screen], status: after.status, map: after.map });
  const moved = await phone.page.evaluate(() => { const p = window.xlqyPhone.snapshot.scene.player; window.xlqyPhone.act((f) => f.walk_to_pos(p.x + 120, p.y)); return [p.x, p.y]; });
  await wait(2500);
  const walked = await read(phone);
  phone.check('重连后还能走', Math.hypot(walked.x - moved[0], walked.y - moved[1]) > 40, [moved, [walked.x, walked.y]]);
}
