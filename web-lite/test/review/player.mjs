// Player routines shared by scenarios: account, character, quest following.
import { wait } from './phone.mjs';

export async function registerAndCreate(phone, account, name) {
  await phone.page.waitForSelector('[data-screen=login]');
  await phone.step('登录界面');
  await phone.tap('[data-action=register]');
  await phone.type('input[name=reg-account]', account);
  await phone.type('input[name=reg-qq]', '10001');
  await phone.type('input[name=reg-password]', `${account}pw`);
  await phone.type('input[name=reg-password2]', `${account}pw`);
  await phone.step('注册账号');
  await phone.tap('[data-action=register-submit]');
  await phone.page.waitForSelector('[data-screen=character-select]', { timeout: 20000 });
  await phone.tap('[data-action=create]');
  await phone.page.waitForSelector('[data-screen=character-create]');
  await phone.type('input[name=character-name]', name);
  await phone.step('创建角色');
  await phone.tap('[data-action=create-submit]');
  await phone.page.waitForSelector('[data-screen=world]', { timeout: 40000 }).catch(async () => {
    await phone.page.waitForSelector('[data-action=enter]', { timeout: 10000 });
    await phone.tap('[data-action=enter]');
    await phone.page.waitForSelector('[data-screen=world]', { timeout: 40000 });
  });
  await phone.page.waitForFunction(() => window.xlqyPhone.readMapScene() !== null, null, { timeout: 30000 });
  await wait(1500);
}

export async function login(phone, account, password, character) {
  await phone.page.waitForSelector('[data-screen=login]');
  await phone.type('input[name=account]', account);
  await phone.type('input[name=password]', password);
  await phone.tap('[data-action=login]');
  await phone.page.waitForSelector('[data-screen=character-select]', { timeout: 20000 });
  await phone.tap(`[data-character="${character}"]`);
  await phone.tap('[data-action=enter]');
  await phone.page.waitForSelector('[data-screen=world]', { timeout: 40000 });
  await phone.page.waitForFunction(() => window.xlqyPhone.readMapScene() !== null, null, { timeout: 30000 });
  await wait(1500);
}

const ACCEPT = /接受|领取|好的|好吧|完成|交付|愿意|没问题|是的|当然|知道了|多谢|谢谢|确定|任务/;
const AVOID = /帮助|查询|离开|再见|不了|算了|取消|没事|别人|不行|没空|下次|改天|不敢|怕/;

/** Memory of one player's quest decisions (so it never loops on a menu). */
export function questMemory() {
  return { picked: new Map(), visits: new Map(), turn: 0 };
}

async function dialogueTurn(phone, memory) {
  const text = (await phone.page.locator('[data-sheet=dialogue] .dialogue-text').textContent()) ?? '';
  const choices = await phone.page.locator('[data-sheet=dialogue] [data-choice]').allTextContents();
  const speaker = (await phone.page.locator('[data-sheet=dialogue] header b').textContent()) ?? '';
  const key = `${speaker}|${text}|${choices.join('|')}`;
  const tried = memory.picked.get(key) ?? new Set();
  memory.picked.set(key, tried);
  if (choices.length === 0) {
    if (!tried.has('continue') && (await phone.visible('[data-action=dialogue-continue]'))) {
      tried.add('continue');
      await phone.tap('[data-action=dialogue-continue]').catch(() => {});
      return `dialogue:「${text.slice(0, 50)}」→ 继续`;
    }
    await phone.tap('[data-action=dialogue-end]').catch(() => {});
    return 'dialogue:结束对话';
  }
  const offers = await phone.page.evaluate(() => {
    const t = window.xlqyPhone.snapshot.view.play.tasks;
    return t.query_tasks.filter((_, i) => !t.query_taken[i]).concat(t.titles);
  });
  const score = (c) => (offers.some((o) => o && (c.includes(o) || o.includes(c.replace(/^\d+\.\s*/, '')))) ? 3 : 0)
    + (ACCEPT.test(c) ? 2 : 0) - (AVOID.test(c) ? 3 : 0);
  const order = choices.map((c, i) => [i, score(c)]).filter(([i]) => !tried.has(i)).sort((a, b) => b[1] - a[1]);
  if (order.length === 0) {
    await phone.tap('[data-action=dialogue-end]');
    return 'dialogue:结束对话';
  }
  const [pick] = order[0];
  tried.add(pick);
  if (!(await phone.tap(`[data-sheet=dialogue] [data-choice="${pick}"]`).then(() => true, () => false))) return 'dialogue:stale';
  return `dialogue:「${text.slice(0, 36)}」→ ${choices[pick]}（共 ${choices.length} 项：${choices.join(' / ').slice(0, 80)}）`;
}

/** Next NPC to walk to: an open offer first, else the tracked task's NPCs in turn. */
async function goTurn(phone, memory) {
  const target = await phone.page.evaluate(() => {
    const v = window.xlqyPhone.snapshot.view;
    const t = v.play.tasks;
    const nav = v.play.navigation;
    const here = new Set(nav.map_npcs.map((n) => n.name));
    const offers = t.query_tasks.map((task, i) => ({ task, npc: t.query_npcs[i], level: t.query_levels[i], taken: t.query_taken[i] }))
      .filter((o) => !o.taken && o.level <= (v.sheet?.level ?? 1) && here.has(o.npc));
    const open = t.titles.map((title, i) => ({ title, npcs: t.npcs[i], done: t.finished[i] })).filter((q) => !q.done);
    return { offers: offers.map((o) => o.npc), open: open.flatMap((q) => q.npcs.split(/[、,，\s]+/).filter((n) => here.has(n))) };
  });
  // In-progress quests first, then open offers; least visited first.
  const pool = [...new Set([...target.open, ...target.offers])];
  if (pool.length === 0) return 'idle';
  const rank = (npc) => (memory.visits.get(npc) ?? 0) * 2 + (target.open.includes(npc) ? 0 : 1);
  pool.sort((a, b) => rank(a) - rank(b));
  const npc = pool[0];
  memory.visits.set(npc, (memory.visits.get(npc) ?? 0) + 1);
  if (!(await phone.visible('[data-sheet=tasks]'))) await phone.tap('[data-menu=tasks]');
  const tab = target.offers.includes(npc) ? 'offers' : 'log';
  await phone.tap(`[data-sheet=tasks] [data-tab=${tab}]`);
  const go = `[data-sheet=tasks] [data-go="${npc}"]`;
  if (!(await phone.visible(go))) {
    await phone.tap('[data-action=close-sheet]');
    return 'idle';
  }
  await phone.tap(go);
  // Walk there: wait for the facade's arrival (it then talks) or a dialogue.
  const arrived = await phone.page.waitForFunction(() => {
    const play = window.xlqyPhone.snapshot.view.play;
    return Boolean(play.dialogue) || /已到达/.test(play.navigation.status) && !play.navigation.active;
  }, null, { timeout: 90000, polling: 300 }).then(() => true, () => false);
  if (arrived) await phone.page.waitForSelector('[data-sheet=dialogue]', { timeout: 4000 }).catch(() => {});
  if (arrived && !(await phone.visible('[data-sheet=dialogue]'))) {
    // A wandering NPC is not at its table spot: tap it on screen, as a player would.
    if (await tapActor(phone, npc)) {
      await phone.page.waitForSelector('[data-sheet=dialogue]', { timeout: 20000 }).catch(() => {});
      return `go:${npc}（点击NPC）`;
    }
  }
  return `go:${npc}${arrived ? '' : '（未到达）'}`;
}

/**
 * One player decision for following quests, through the visible UI only:
 * answer an open dialogue, wait while walking, else walk to the next NPC.
 */
export async function questTurn(phone, memory = questMemory()) {
  memory.turn++;
  if (await phone.visible('[data-sheet=dialogue]')) return dialogueTurn(phone, memory);
  const state = await phone.state();
  if (state.nav && !/已到达/.test(state.nav)) return 'walking';
  return goTurn(phone, memory);
}

/** Tap the named actor's body on screen; false when it is not in view. */
export async function tapActor(phone, name) {
  const at = await phone.page.evaluate((name) => {
    const cam = window.xlqyCamera;
    const e = window.xlqyPhone.snapshot.scene.entities.find((x) => x.name === name);
    if (!cam || !e) return null;
    const x = (e.x - cam.cx) * cam.scale + cam.width / 2;
    const y = (e.y - 40 - cam.cy) * cam.scale + cam.height / 2;
    return x > 70 && x < cam.width - 70 && y > 200 && y < cam.height - 200 ? { x, y } : null;
  }, name);
  if (!at) return false;
  await phone.page.touchscreen.tap(at.x, at.y);
  return true;
}
