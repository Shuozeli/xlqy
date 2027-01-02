// 地图巡游: walk an existing character to several NPCs across 杭州城 and
// take a shot at each, so the map (buildings, walls, river, paving, trees)
// can be compared with the original without playing.
import { wait } from './phone.mjs';
import { login } from './player.mjs';

export const title = '地图巡游（杭州城）';
const STOPS = ['城门守卫长', '东施', '钟步庭', '颜碧玉', '故事老人', '新手指导员'];

export async function run(phone) {
  await login(phone, process.env.XLQY_ACCOUNT ?? 'mtouch01', process.env.XLQY_PASSWORD ?? 'mtouch01pw', process.env.XLQY_CHARACTER ?? '触屏侠');
  const first = await phone.state();
  await phone.step(`起点：${first.map} (${first.pos})`);
  let reached = 0;
  for (const npc of STOPS) {
    const index = await phone.page.evaluate((n) => window.xlqyPhone.snapshot.view.play.navigation.map_npcs.findIndex((x) => x.name === n), npc);
    if (index < 0) continue;
    await phone.page.evaluate((i) => window.xlqyPhone.act((f) => f.travel_to_map_npc(i, false)), index);
    const ok = await phone.page.waitForFunction(() => {
      const nav = window.xlqyPhone.snapshot.view.play.navigation;
      return !nav.active && /已到达/.test(nav.status);
    }, null, { timeout: 90000, polling: 500 }).then(() => true, () => false);
    await wait(1200);
    if (ok) reached++;
    const s = await phone.state();
    const drawn = await phone.page.evaluate(() => window.xlqyFrameStats);
    await phone.step(`${ok ? '到达' : '未到达'} ${npc}（${s.pos}）· 地面格 ${drawn.tiles} · 物件 ${drawn.objects} · 角色 ${drawn.actors}`);
  }
  phone.check('walked to every tour stop', reached === STOPS.length, { reached, of: STOPS.length });
}
