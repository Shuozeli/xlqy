// 自动战斗 (仙侣助手挂机) from the 挂机 panel, and a manual fight: tap a
// monster, 攻击 and 施放, watching its HP.
import { wait } from './phone.mjs';
import { login, tapActor } from './player.mjs';

export const title = '打怪 · 自动战斗挂机';

export async function run(phone) {
  await login(phone, process.env.XLQY_ACCOUNT ?? 'mtouch01', process.env.XLQY_PASSWORD ?? 'mtouch01pw', process.env.XLQY_CHARACTER ?? '触屏侠');
  await phone.step('进入世界');
  const startEnemies = await phone.page.evaluate(() => window.xlqyPhone.snapshot.scene.entities.filter((e) => e.kind === 'enemy').length);
  await phone.tap('[data-menu=afk]');
  await phone.page.waitForSelector('[data-sheet=afk]');
  await phone.tap('[data-action=battle-start]');
  const runningSoon = await phone.page.waitForFunction(() => window.xlqyPhone.snapshot.view.play.assistant.running, null, { timeout: 10000 }).then(() => true, () => false);
  const mid0Running = () => runningSoon;
  const started = await phone.page.evaluate(() => window.xlqyPhone.snapshot.view.play.assistant);
  await phone.step(`自动战斗：${started.status}`);
  phone.check('开始挂机 starts the assistant', started.running || mid0Running(), started.status);
  await phone.tap('[data-action=close-sheet]');
  await wait(20000);
  const mid = await phone.page.evaluate(() => {
    const a = window.xlqyPhone.snapshot.view.play.assistant;
    return { running: a.running, status: a.status, stats: a.statistics.map((r) => `${r.label}${r.value}`).join(' '), enemies: window.xlqyPhone.snapshot.scene.entities.filter((e) => e.kind === 'enemy').length };
  });
  await phone.step(`挂机 20 秒：${mid.status} · ${mid.stats}`);
  await phone.tap('[data-menu=afk]');
  await phone.tap('[data-action=battle-stop]');
  await wait(1500);
  const stopped = await phone.page.evaluate(() => window.xlqyPhone.snapshot.view.play.assistant.running);
  phone.check('停止挂机 stops it', !stopped);
  await phone.tap('[data-action=close-sheet]');
  // Manual fight when a monster is on screen.
  const enemy = await phone.page.evaluate(() => window.xlqyPhone.snapshot.scene.entities.find((e) => e.kind === 'enemy' && e.hp > 0)?.name ?? '');
  if (enemy && (await tapActor(phone, enemy))) {
    await wait(3000);
    await phone.tap('[data-action=cast]');
    await wait(3000);
    await phone.step(`手动攻击 ${enemy}`);
  }
  phone.check('monsters nearby to fight', startEnemies > 0 || mid.enemies > 0 || Boolean(enemy) || /击杀[1-9]/.test(mid.stats), { startEnemies, mid });
  phone.check('自动战斗 kills a monster within 20 s', /击杀[1-9]/.test(mid.stats), mid.stats);
}
