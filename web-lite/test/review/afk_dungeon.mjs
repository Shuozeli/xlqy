// 三飞挂机 in 试炼幻境 / 七星洞二层 / 花雨洞二层 on a seeded test world
// (server/crates/test-world/tests/fixtures/afk-three-ascension.world.json):
// log in through the phone UI, start 自动战斗 from the 挂机 panel, and watch
// the server's kills, experience/元神 and the assistant's phases.
import { wait } from './phone.mjs';
import { login } from './player.mjs';

const FIXTURES = {
  'afk-trial': { title: '三飞挂机 · 试炼幻境（神犬）', account: 'afk-trial-account', character: '试炼挂机甲', map: '试炼幻境', target: '神犬' },
  'afk-qixing': { title: '三飞挂机 · 七星洞二层（暗翼蝠王）', account: 'afk-qixing-account', character: '七星挂机甲', map: '七星洞二层', target: '暗翼蝠王' },
  'afk-huayu': { title: '三飞挂机 · 花雨洞二层（羊头卫士）', account: 'afk-huayu-account', character: '花雨挂机甲', map: '花雨洞二层', target: '羊头卫士' },
};

const read = (phone) => phone.page.evaluate(() => {
  const v = window.xlqyPhone.snapshot.view;
  const s = window.xlqyPhone.snapshot.scene;
  const a = v.play.assistant;
  return {
    map: v.sheet?.map ?? '',
    level: v.sheet?.level ?? 0,
    exp: s?.player.exp_text ?? '',
    numen: s?.player.numen_text ?? '',
    hp: s ? `${s.player.life}/${s.player.life_max}` : '',
    running: a.running,
    status: a.status,
    stats: Object.fromEntries(a.statistics.map((r) => [r.label, r.value])),
    enemies: s ? s.entities.filter((e) => e.kind === 'enemy').map((e) => e.name) : [],
  };
});

export function scenario(id) {
  const f = FIXTURES[id];
  return {
    title: f.title,
    async run(phone, { budgetMs = Number(process.env.XLQY_AFK_BUDGET_MS ?? 180000) } = {}) {
      // Arrange with the world clock paused (as the PC AFK E2E does): monsters
      // must not kill the character while the settings are being entered.
      await clock('pause');
      await login(phone, f.account, process.env.XLQY_FIXTURE_PASSWORD ?? 'dev', f.character);
      const start = await read(phone);
      await phone.step(`进入 ${start.map}：${start.level}级 · 附近怪物 ${[...new Set(start.enemies)].join('、') || '无'}`);
      phone.check(`the character stands in ${f.map}`, start.map === f.map, start.map);
      phone.check(`${f.target} is in sight`, start.enemies.includes(f.target), [...new Set(start.enemies)]);
      await phone.tap('[data-menu=afk]');
      await phone.page.waitForSelector('[data-sheet=afk]');
      await configure(phone, f.target);
      await clock('resume');
      await phone.tap('[data-action=battle-start]');
      await phone.page.waitForFunction(() => window.xlqyPhone.snapshot.view.play.assistant.running, null, { timeout: 10000 }).catch(() => {});
      const notice = await phone.page.evaluate(() => window.xlqyPhone.snapshot.view.play.notices.slice(-2).join(' / '));
      await phone.step(`挂机面板：开始挂机（${notice}）`);
      await phone.tap('[data-action=close-sheet]');
      const statuses = new Set();
      const deadline = Date.now() + budgetMs;
      let now = await read(phone);
      let shots = 0;
      while (Date.now() < deadline) {
        now = await read(phone);
        statuses.add(now.status);
        if (Date.now() > deadline - budgetMs + shots * 20000) {
          shots++;
          await phone.step(`挂机 ${shots * 20 - 20}s：${now.status} · 击杀${now.stats['击杀'] ?? '?'} · 经验${now.stats['经验'] ?? '?'} · HP ${now.hp}`);
        }
        if (Number(now.stats['击杀'] ?? 0) >= 3) break;
        await wait(2000);
      }
      await phone.step(`结果：${now.status} · ${Object.entries(now.stats).map(([k, v]) => `${k}${v}`).join(' ')}`);
      phone.check('自动战斗 kills monsters', Number(now.stats['击杀'] ?? 0) > 0, { statuses: [...statuses], stats: now.stats });
      phone.check('the character survived', !now.hp.startsWith('0/'), now.hp);
    },
  };
}

async function clock(action) {
  const base = process.env.XLQY_SERVER_HTTP;
  if (!base) return;
  const res = await fetch(`${base}/debug/simulation/${action}`, { method: 'POST' });
  if (!res.ok) throw new Error(`clock ${action}: ${res.status}`);
}

/** Set the assistant up like the PC AFK E2E, through the phone 挂机设置 UI. */
async function configure(phone, target) {
  await phone.page.waitForSelector('[data-action=settings-toggle]', { timeout: 15000 });
  await phone.tap('[data-action=settings-toggle]');
  const config = await phone.page.evaluate(() => {
    const c = window.xlqyPhone.snapshot.view.play.assistant.config;
    const s = window.xlqyPhone.snapshot.scene;
    return {
      activities: c.activities.map((a) => [a.label, a.on]),
      escape: c.escape_enabled,
      filters: c.pages.filters.map((g) => [g.activity, g.title, g.enabled, g.lines]),
      fuQuick: s.quick_skills.findIndex((id) => id === '道家/符术/001'),
    };
  });
  console.log('    assistant config', JSON.stringify(config));
  for (const [label, on] of config.activities) {
    const want = /战斗|打怪|攻击|拾取/.test(label);
    if (on !== want) await phone.tap(`[data-activity="${label}"]`);
  }
  if (config.escape) await phone.tap('[data-action=escape]');
  const combat = config.filters.find(([, title]) => /战斗|打怪|攻击|怪/.test(title)) ?? config.filters[0];
  if (combat) {
    if (!combat[2]) {
      await phone.tap(`[data-filter-enabled="${combat[0]}"]`);
      await wait(500);
      console.log('    filter after enable', JSON.stringify(await phone.page.evaluate(() => {
        const c = window.xlqyPhone.snapshot.view.play.assistant.config;
        return { filters: c.pages.filters.map((g) => [g.activity, g.enabled, g.lines]), problem: c.problem, feedback: c.feedback, editable: c.editable, dirty: c.dirty };
      })));
    }
    if (!String(combat[3]).split('\n').includes(target)) {
      const chip = `[data-filter="${combat[0]}"] [data-filter-name="${target}"]`;
      if (await phone.visible(chip)) await phone.tap(chip);
      else {
        await phone.type(`input[name="filter-add-${combat[0]}"]`, target);
        await phone.tap(`[data-filter-add="${combat[0]}"]`);
      }
    }
  }
  if (config.fuQuick >= 0) {
    await phone.page.selectOption('[data-attack-quick="0"]', String(config.fuQuick));
    await phone.page.selectOption('[data-attack-interval="0"]', '3');
  }
  await phone.step('挂机设置：只打' + target + '，攻击技能 符术，关闭逃跑');
  await phone.tap('[data-action=settings-save]');
  const saved = await phone.page.waitForFunction(() => {
    const c = window.xlqyPhone.snapshot.view.play.assistant.config;
    return !c.dirty && !c.saving;
  }, null, { timeout: 15000 }).then(() => true, () => false);
  phone.check('挂机设置 saves to the server', saved, await phone.page.evaluate(() => window.xlqyPhone.snapshot.view.play.assistant.config.feedback));
}
