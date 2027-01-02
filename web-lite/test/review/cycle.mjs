// 循环任务 through the original 任务挂机: open 挂机, keep only 循环任务 on,
// start, and watch the server's run go 接任务 -> 去目标 -> 打怪 -> 交任务.
import { wait } from './phone.mjs';
import { registerAndCreate } from './player.mjs';

export const title = '循环任务（钟步庭）· 任务挂机';
const PHASES = ['空闲', '选任务', '去接任务', '接任务', '去目标', '打怪', '去交任务', '交任务', '等待'];

const afk = (phone) => phone.page.evaluate(() => {
  const f = window.xlqyPhone.snapshot.view.play.afk;
  const a = window.xlqyPhone.snapshot.view.play.assistant;
  return { phase: f.quest_phase, task: f.quest_task, target: f.quest_target, done: f.quest_done, cycle: f.cycle_done_today, log: f.quest_log.slice(-3), battle: a.running, stats: a.statistics.map((r) => `${r.label}${r.value}`).join(' ') };
});

export async function run(phone, { budgetMs = Number(process.env.XLQY_CYCLE_BUDGET_MS ?? 180000) } = {}) {
  const account = `pc${Date.now().toString(36).slice(-6)}`;
  await registerAndCreate(phone, account, `环${account.slice(-4)}`);
  await phone.tap('[data-menu=afk]');
  await phone.page.waitForSelector('[data-sheet=afk]');
  if (await phone.visible('[data-action=afk-open]')) await phone.tap('[data-action=afk-open]');
  await wait(1500);
  for (const [key, want] of [['cycle', true], ['side', false], ['commissions', false]]) {
    const on = await phone.page.locator(`[data-afk-toggle=${key}]`).getAttribute('class');
    if (on.includes('on') !== want) {
      await phone.tap(`[data-afk-toggle=${key}]`);
      await wait(800);
    }
  }
  await phone.step('挂机面板：只开循环任务');
  await phone.tap('[data-action=quest-start]');
  await wait(2000);
  let state = await afk(phone);
  phone.check('任务挂机 starts with 循环任务（钟步庭）', /循环任务/.test(state.task), state);
  await phone.tap('[data-action=close-sheet]');
  const seen = new Set();
  const deadline = Date.now() + budgetMs;
  while (Date.now() < deadline) {
    state = await afk(phone);
    if (!seen.has(state.phase)) {
      seen.add(state.phase);
      await phone.step(`任务挂机阶段：${PHASES[state.phase] ?? state.phase}（${state.task} → ${state.target}）`);
    }
    if (state.done > 0) break;
    await wait(3000);
  }
  await phone.tap('[data-menu=afk]');
  await wait(800);
  await phone.step(`挂机面板：${state.log.join(' / ')}`);
  phone.check('the cycle quest was accepted (run reached 去目标/打怪)', [...seen].some((p) => p >= 4), [...seen].map((p) => PHASES[p]));
  phone.check('monsters were fought (自动战斗 ran or kills counted)', state.battle || /击杀[1-9]/.test(state.stats), state.stats);
  phone.check('a cycle quest was handed in', state.done > 0 || state.cycle > 0, { done: state.done, cycle: state.cycle, log: state.log });
}
