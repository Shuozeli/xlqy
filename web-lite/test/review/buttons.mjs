// 按钮巡检: tap every visible button on every screen and panel of the world
// UI, one at a time, and record for each: page errors / console errors (wasm
// panics surface there), the notices it produced, and whether anything
// changed (a sheet opened, the facade revision moved). Destructive actions
// (logout, drop) are skipped.
import { wait } from './phone.mjs';
import { login } from './player.mjs';

export const title = '按钮巡检（每个按钮点一遍）';
const SKIP = /logout|返回|退出|切换角色|丢弃|放生|解散|drop|create|register|login|enter/;
const CLOSE = /close-sheet|close-dialogue|dialogue-end|关闭|✕/;
/** Server or facade answers that mean the tap failed. */
const FAILURE = /失败|错误|异常|未知|无效|invalid|error|stale|panic/i;
/** Game rules saying no (等级不足, 请先…): correct answers, reported separately. */
const REFUSAL = /无法|不能|不足|请先|请至少|没有|尚未|暂未/;

async function buttons(phone, scope) {
  return phone.page.evaluate((scope) => {
    const root = document.querySelector(scope) ?? document;
    return [...root.querySelectorAll('button, [role=radio], select')]
      .filter((el) => el.offsetParent !== null && !el.disabled)
      .map((el, i) => {
        if (!el.dataset.probe) el.dataset.probe = `${scope.replace(/\W+/g, '')}-${i}`;
        const key = Object.entries(el.dataset).filter(([k]) => k !== 'probe').map(([k, v]) => `${k}=${v}`).join(' ');
        return { probe: el.dataset.probe, selected: el.classList.contains('on') || el.classList.contains('current') || el.getAttribute('aria-checked') === 'true', label: (el.textContent || el.getAttribute('aria-label') || '').trim().slice(0, 24), key, tag: el.tagName };
      });
  }, scope);
}

async function state(phone) {
  return phone.page.evaluate(() => {
    const v = window.xlqyPhone.snapshot.view;
    const s = window.xlqyPhone.snapshot.scene;
    const p = v.play;
    const hud = document.querySelector('.hud')?.textContent ?? '';
    return {
      sheets: [...document.querySelectorAll('[data-sheet]')].map((x) => x.dataset.sheet).join(','),
      notices: p?.notices ?? [],
      chat: p?.chat ?? [],
      // What a player could notice (not the tick revision).
      look: JSON.stringify([[...document.querySelectorAll('[data-toast]')].map((t) => t.dataset.toast + t.textContent).join('|'), hud.replace(/\d+\/\d+/g, '#'), document.querySelector('.slot.current')?.dataset.skillSlot, s?.player.mounted, p?.dialogue?.text,
        p?.assistant.running, p?.afk.quest_running, p?.navigation.status, v.sheet?.bag.map((i) => `${i.slot}:${i.quantity}`).join(','), v.sheet?.equipment.length, document.activeElement?.tagName]),
    };
  });
}

/** Undo lasting side effects of a probe tap (挂机 started, travel, mount). */
async function settle(phone) {
  await phone.page.evaluate(() => {
    const { view, scene } = window.xlqyPhone.snapshot;
    const p = view.play;
    const d = p?.dialogue;
    const closable = d && (!d.awaiting_reply || d.can_cancel || (d.choices.length === 0 && !d.wants_input));
    window.xlqyPhone.act((f) => {
      if (p?.assistant.running) f.assistant_stop();
      if (p?.afk.quest_running) f.afk_stop_quest();
      if (p?.navigation.active) f.stop_travel();
      if (scene?.player.mounted) f.set_mount(false);
      if (closable) f.dialogue_close();
    });
  });
  await wait(400);
}

async function closeAll(phone) {
  for (let i = 0; i < 4; i++) {
    const close = await phone.page.$('[data-action=close-sheet], [data-action=dialogue-end], [data-action=close-dialogue]');
    if (!close) return;
    await close.click().catch(() => {});
    await wait(300);
  }
}

export async function run(phone) {
  await login(phone, process.env.XLQY_ACCOUNT ?? 'mtouch01', process.env.XLQY_PASSWORD ?? 'mtouch01pw', process.env.XLQY_CHARACTER ?? '触屏侠');
  const results = [];
  const visited = new Set();
  const consoleErrors = [];
  phone.page.on('console', (m) => m.type() === 'error' && consoleErrors.push(m.text()));
  const probe = async (scope, depth) => {
    const all = await buttons(phone, scope);
    // Everything else first; the sheet's close button last.
    const ordered = [...all.filter((b) => !CLOSE.test(`${b.key} ${b.label}`)), ...all.filter((b) => CLOSE.test(`${b.key} ${b.label}`))];
    for (const b of ordered) {
      // A dialogue page that changed under us: never tap a stale choice.
      if (scope.includes('dialogue')) await wait(600);
      const id = `${scope}|${b.key || b.label}`;
      if (visited.has(id) || SKIP.test(`${b.key} ${b.label}`)) continue;
      visited.add(id);
      const before = await state(phone);
      const errorsBefore = phone.errors.length + consoleErrors.length;
      const el = await phone.page.$(`[data-probe="${b.probe}"]`);
      if (!el) continue;
      if (b.tag === 'SELECT') {
        const values = await el.evaluate((s) => [...s.options].map((o) => o.value));
        if (values.length > 1) await el.selectOption(values[1]).catch(() => {});
      } else {
        await el.scrollIntoViewIfNeeded().catch(() => {});
        await el.click({ timeout: 3000 }).catch((e) => phone.errors.push(`click ${b.label}: ${e.message.split('\n')[0]}`));
      }
      await wait(900);
      const after = await state(phone);
      await settle(phone);
      const answers = [...after.notices.slice(before.notices.length), ...after.chat.slice(before.chat.length)];
      const failures = answers.filter((line) => FAILURE.test(line));
      const newErrors = [...[...phone.errors, ...consoleErrors].slice(errorsBefore), ...failures.map((f) => `提示：${f}`)];
      const opened = after.sheets !== before.sheets ? after.sheets : '';
      results.push({ where: scope, button: b.label || b.key, key: b.key, selected: b.selected, errors: newErrors, refused: answers.filter((l) => REFUSAL.test(l) && !FAILURE.test(l)), notice: answers.join(' / '), opened, changed: after.look !== before.look || answers.length > 0 });
      if (newErrors.length) await phone.step(`✗ ${scope} 「${b.label || b.key}」：${newErrors[0].slice(0, 80)}`);
      if (opened && after.sheets.split(',').length > before.sheets.split(',').filter(Boolean).length && depth < 2) {
        const sheet = opened.split(',').filter(Boolean).pop();
        await phone.step(`${scope} 「${b.label || b.key}」→ 打开 ${opened}`);
        await probe(`[data-sheet="${sheet}"]`, depth + 1);
        await closeAll(phone);
      } else if (opened && depth === 0) {
        await closeAll(phone);
      }
    }
  };
  await settle(phone);
  await phone.step('世界界面：开始巡检');
  await probe('[data-screen=world]', 0);
  // NPC 对话: every first-level choice of service NPCs, and the panels they open.
  for (const npc of (process.env.XLQY_PROBE_NPCS ?? '药铺郎中,杂货铺掌柜,仓库管理员,铁铺掌柜,新手指导员,活动大使,钟步庭,当铺掌柜').split(',')) {
    const index = await phone.page.evaluate((n) => window.xlqyPhone.snapshot.view.play.navigation.map_npcs.findIndex((x) => x.name === n), npc);
    if (index < 0) continue;
    const talk = async () => {
      await closeAll(phone);
      await settle(phone);
      const prevText = await phone.page.evaluate(() => window.xlqyPhone.snapshot.view.play?.dialogue?.text ?? '');
      await phone.page.evaluate((i) => window.xlqyPhone.act((f) => f.travel_to_map_npc(i, true)), index);
      if (prevText) {
        // Wait for the server's new dialogue to replace an unclosable Choice node.
        await phone.page.waitForFunction((t) => {
          const d = window.xlqyPhone.snapshot.view.play?.dialogue;
          return !d || d.text !== t;
        }, prevText, { timeout: 15000 }).catch(() => {});
      }
      return phone.page.waitForSelector('[data-sheet=dialogue] [data-choice], [data-sheet=dialogue] [data-action=dialogue-continue]', { timeout: 150000 }).then(() => true, () => false);
    };
    if (!(await talk())) {
      results.push({ where: `NPC ${npc}`, button: '对话', key: '', errors: ['走到后没有打开对话'], notice: '', opened: '', changed: false });
      continue;
    }
    // Step through 继续 pages to the first menu.
    for (let k = 0; k < 6 && (await phone.visible('[data-action=dialogue-continue]')) && !(await phone.visible('[data-sheet=dialogue] [data-choice]')); k++) {
      await phone.tap('[data-action=dialogue-continue]').catch(() => {});
      await wait(700);
    }
    const choices = await phone.page.locator('[data-sheet=dialogue] [data-choice]').allTextContents();
    await phone.step(`NPC ${npc}：${choices.length} 个选项`);
    for (let c = 0; c < choices.length; c++) {
      if (c > 0 && !(await talk())) break;
      for (let k = 0; k < 6 && (await phone.visible('[data-action=dialogue-continue]')) && !(await phone.visible('[data-sheet=dialogue] [data-choice]')); k++) {
        await phone.tap('[data-action=dialogue-continue]').catch(() => {});
        await wait(700);
      }
      if (!(await phone.visible(`[data-sheet=dialogue] [data-choice="${c}"]`))) continue;
      const before = await state(phone);
      const errorsBefore = phone.errors.length + consoleErrors.length;
      if (!(await phone.tap(`[data-sheet=dialogue] [data-choice="${c}"]`).then(() => true, () => false))) continue;
      await wait(1500);
      const after = await state(phone);
      const answers = [...after.notices.slice(before.notices.length), ...after.chat.slice(before.chat.length)];
      const errors = [...[...phone.errors, ...consoleErrors].slice(errorsBefore), ...answers.filter((l) => FAILURE.test(l)).map((l) => `提示：${l}`)];
      const opened = after.sheets !== before.sheets ? after.sheets : '';
      results.push({ where: `NPC ${npc}`, button: choices[c].slice(0, 20), key: '', errors, refused: answers.filter((l) => REFUSAL.test(l) && !FAILURE.test(l)), notice: answers.join(' / '), opened, changed: after.look !== before.look || answers.length > 0 });
      if (errors.length) await phone.step(`✗ ${npc}「${choices[c].slice(0, 16)}」：${errors[0].slice(0, 80)}`);
      const panel = ['shop', 'warehouse'].find((p) => after.sheets.includes(p));
      if (panel) {
        await phone.step(`${npc}「${choices[c].slice(0, 16)}」→ 打开 ${panel}`);
        await probe(`[data-sheet="${panel}"]`, 2);
      }
    }
    await closeAll(phone);
  }
  const bad = results.filter((r) => r.errors.length);
  const inert = results.filter((r) => !r.errors.length && !r.changed && !r.opened && !r.selected);
  console.log(`  buttons: ${results.length}, errors: ${bad.length}, no visible effect: ${inert.length}`);
  for (const r of results) console.log(`    ${r.errors.length ? '✗' : r.changed || r.opened || r.notice ? '✓' : '·'} ${r.where} 「${r.button}」 ${r.errors[0] ?? r.notice ?? ''}`.slice(0, 220));
  phone.check(`all ${results.length} buttons tap without errors`, bad.length === 0, bad.map((r) => `${r.where}「${r.button}」: ${r.errors[0]}`).slice(0, 12));
  phone.check('every button does something visible', inert.length === 0, inert.map((r) => `${r.where}「${r.button}」`).slice(0, 20));
  phone.buttonResults = results;
}
