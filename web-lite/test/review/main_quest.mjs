// 新手主线: a brand-new character follows 【启缘篇】 through the tracker and
// NPC dialogue only, for a time budget, recording every decision.
import { wait } from './phone.mjs';
import { questMemory, questTurn, registerAndCreate } from './player.mjs';

export const title = '新手主线任务（启缘篇）';

export async function run(phone, { budgetMs = 360000 } = {}) {
  const account = `pq${Date.now().toString(36).slice(-6)}`;
  await registerAndCreate(phone, account, `启${account.slice(-4)}`);
  const start = await phone.state();
  await phone.step(`进入世界：${start.map}，${start.level}级，任务 ${start.tasks.length} 个`);
  phone.check('new character starts with the 启缘篇 offer on the tracker', await phone.visible('[data-hud=tracker]'));
  const deadline = Date.now() + budgetMs;
  let last = '';
  let accepted = false;
  const memory = questMemory();
  while (Date.now() < deadline) {
    const did = await questTurn(phone, memory);
    const state = await phone.state();
    if (state.tasks.length > 0) accepted = true;
    const summary = `${did} | ${state.tasks.join(' ')} | ${state.level}级 ${state.exp}`;
    if (did !== 'walking' && did !== 'idle' && summary !== last) {
      await phone.step(did.startsWith('dialogue') ? `对话：${did.slice(9)}` : did.startsWith('go:') ? `任务面板 前往 ${did.slice(3)}` : did);
      last = summary;
    }
    await wait(did === 'walking' ? 1500 : 900);
  }
  const end = await phone.state();
  await phone.step(`结束：${end.level}级，任务 ${end.tasks.join(' ') || '无'}，完成 ${end.done}`);
  phone.check('the main quest was accepted from the NPC', accepted, end.tasks);
  phone.check('at least one quest was completed', end.done > 0 || end.tasks.some((t) => t.endsWith('✓')), { done: end.done, tasks: end.tasks });
}
