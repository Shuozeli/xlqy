// Browser-tier review of the M3 HUD menu and panels (docs/mobile-redesign.md
// §6.4, §6.7): the mobile page in a Chrome over CDP, emulating a Pixel 10a
// (915x412 CSS, DPR 2.625, touch), against a live local server. It taps
// every menu button at its on-screen position, checks the panel that opens,
// binds a skill to F5 through the 装配 picker and reads the server's quick
// bar back, closes panels with the Android back hook, and saves a
// screenshot of each screen.
//
// Run through the facade-tier harness, which starts a throwaway Redis and
// server and seeds resume-token accounts (no password is ever typed):
//
//   XLQY_E2E_SCRIPT=$PWD/test/review/panels-review.mjs \
//   XLQY_PAGE=http://<host>:5327 XLQY_WEB_ORIGINS=http://<host>:5327 XLQY_REVIEW_OUT=<dir> \
//     ../web-companion/test/e2e/facade/run.sh
//
// The server accepts the page's socket only from an allowed origin, hence
// XLQY_WEB_ORIGINS (the server inherits the environment).
//
// XLQY_CDP_URL picks the browser (default: the headless E2E Chrome,
// tools/e2e/headless-chrome.sh, on http://127.0.0.1:9223).
//
// Device tier: with XLQY_ANDROID_SERIAL set, the same review runs on a phone
// in the E2E APK (XLQY_ANDROID_PACKAGE, default com.xlqy.mobile.v2e2e) with
// real touches; test/review/run-android.sh sets it up (test/review/android.mjs).
import { openReview } from './kit.mjs';

const CHARACTER = process.env.XLQY_REVIEW_CHARACTER || '面板评审';
const { s, evaluate, until, shot, tap, check, frames, frameGate, boot, enterSeeded, finish, device, sleep } = await openReview('test-artifacts/panels-review');

try {
  await boot();

  // Resume the seeded account, then select or create the character.
  await enterSeeded(CHARACTER);
  await sleep(2500);
  await shot('00-world');

  // HUD geometry: every control inside the screen, none on top of another.
  const hud = await evaluate(`(() => {
    const box = (sel) => { const el = document.querySelector(sel); if (!el) return null; const b = el.getBoundingClientRect();
      return b.width && b.height ? { sel, l: b.left, t: b.top, r: b.right, b: b.bottom } : null; };
    const parts = ['[data-hud="status"]', '[data-hud="map"]', '[data-hud="menu"]', '[data-hud="modes"]', '[data-hud="stick"]',
      '[data-hud="skills"]', '[data-hud="attack"]', '[data-hud="chat-log"]', '[data-hud="items"]', '[data-hud="buffs"]'].map(box).filter(Boolean);
    return { parts, w: innerWidth, h: innerHeight };
  })()`);
  const overlaps = [];
  for (const [i, a] of hud.parts.entries()) {
    if (a.l < 0 || a.t < 0 || a.r > hud.w || a.b > hud.h) overlaps.push(`${a.sel} leaves the screen`);
    for (const b of hud.parts.slice(i + 1)) {
      if (a.l < b.r && b.l < a.r && a.t < b.b && b.t < a.b) overlaps.push(`${a.sel} x ${b.sel}`);
    }
  }
  check('HUD controls fit the screen without overlapping', overlaps.length === 0, overlaps.join('; ') || `${hud.parts.length} controls`);

  if (device) {
    // On the phone: frame pacing in the world, and a real finger on the stick.
    frameGate('world, idle', await frames(5000));
    const stick = await evaluate(`(() => { const b = document.querySelector('[data-hud="stick"]').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`);
    const from = await evaluate('({ x: window.xlqyPhone.snapshot.scene.player.x, y: window.xlqyPhone.snapshot.scene.player.y })');
    await device.drag(stick.x, stick.y, stick.x + 50, stick.y, 2500);
    await sleep(800);
    const to = await evaluate('({ x: window.xlqyPhone.snapshot.scene.player.x, y: window.xlqyPhone.snapshot.scene.player.y })');
    check('a finger drag east on the stick walks the hero east', to.x - from.x > 150,
      `(${from.x}, ${from.y}) -> (${to.x}, ${to.y}) in 2.5 s`);
  }

  // Every menu button, tapped where it is drawn, opens its panel (邮箱 last,
  // so the earlier screenshot numbers stay).
  const menu = [['bag', 'bag'], ['character', 'character'], ['tasks', 'tasks'], ['social', 'social'], ['daily', 'daily'], ['settings', 'settings'], ['afk', 'afk'], ['mailbox', 'mailbox']];
  for (const [i, [button, panel]] of menu.entries()) {
    const box = await tap(`[data-menu="${button}"]`);
    check(`${button} button is at least 44 px`, box.w >= 44 && box.h >= 44, `${box.w}x${box.h}`);
    const shown = await evaluate(`[...document.querySelectorAll('[data-panel]')].map((p) => p.dataset.panel)`);
    check(`${button} opens the ${panel} panel`, shown.length === 1 && shown[0] === panel, JSON.stringify(shown));
    const fit = await evaluate(`(() => { const w = document.querySelector('[data-panel] .panel-window'); if (!w) return 'no window';
      const b = w.getBoundingClientRect(); const out = [];
      if (b.left < 0 || b.top < 0 || b.right > innerWidth || b.bottom > innerHeight) out.push('window leaves the screen');
      for (const el of w.querySelectorAll('.panel-header, .panel-body')) if (el.scrollWidth > el.clientWidth + 1) out.push(el.className + ' overflows sideways');
      return out.join('; '); })()`);
    check(`${panel} panel fits the screen`, fit === '', fit);
    await sleep(400);
    if (device && panel === 'bag') frameGate('world with the bag panel open', await frames(4000));
    await shot(`${String(i + 1).padStart(2, '0')}-${panel}`);
    const closed = await evaluate('window.__xlqyHandleBack()');
    await sleep(200);
    const left = await evaluate(`document.querySelectorAll('[data-panel]').length`);
    check(`back closes ${panel}`, closed === true && left === 0);
  }
  check('back with nothing open is left to the shell', (await evaluate('window.__xlqyHandleBack()')) === false);

  // The status card, the map pill and the chat strip open their panels.
  for (const [selector, panel] of [['[data-hud="status"]', 'character'], ['[data-hud="map"]', 'map'], ['[data-hud="chat-log"]', 'social']]) {
    await tap(selector);
    const shown = await evaluate(`[...document.querySelectorAll('[data-panel]')].map((p) => p.dataset.panel)`);
    check(`${selector} opens ${panel}`, shown[0] === panel, JSON.stringify(shown));
    if (panel === 'map') await shot('08-map');
    await evaluate('window.__xlqyHandleBack()');
    await sleep(200);
  }

  // Bag: original icons load from the packaged icon set.
  await tap('[data-menu="bag"]');
  await sleep(600);
  const icons = await evaluate(`[...document.querySelectorAll('[data-panel="bag"] img.icon')].map((i) => ({ src: i.getAttribute('src'), ok: i.complete && i.naturalWidth > 0 }))`);
  check('bag shows original item icons', icons.length > 0 && icons.every((i) => i.ok), `${icons.filter((i) => i.ok).length}/${icons.length} loaded`);
  // 快捷栏: put the first usable bag item into a quick slot, then use it from the HUD.
  // Consumables first: a travel item (尺素仙笺, 回城符) answers with its destination menu instead.
  const names = (await evaluate(`[...document.querySelectorAll('[data-panel="bag"] [data-testid^="bag-item-"]')].map((c) => c.dataset.itemName)`))
    .sort((x, y) => Number(/仙笺|回城|传送/.test(x)) - Number(/仙笺|回城|传送/.test(y)));
  let moved = '';
  for (const name of names) {
    await tap(`[data-panel="bag"] [data-testid="bag-item-${name}"]`);
    if (await evaluate(`Boolean(document.querySelector('[data-action="to-quick"]'))`)) {
      await tap('[data-action="to-quick"]');
      moved = name;
      break;
    }
  }
  if (moved) {
    await until(`window.xlqyPhone.snapshot.scene.quick_items.some((q) => q.name === ${JSON.stringify(moved)})`, 5000, 'quick item').then(
      () => check('快捷栏 moves a usable bag item into a quick slot on the server', true, moved),
      () => check('快捷栏 moves a usable bag item into a quick slot on the server', false, moved),
    );
  } else {
    check('the hero has a usable bag item', false, JSON.stringify(names));
  }
  await evaluate('window.__xlqyHandleBack()');
  await sleep(300);
  const quick = await evaluate(`(() => { const q = window.xlqyPhone.snapshot.scene.quick_items.find((x) => x.name === ${JSON.stringify(moved)}); return q ? { slot: q.slot, qty: q.quantity } : null; })()`);
  if (quick) {
    const before = await evaluate('window.xlqyPhone.snapshot.revision');
    const box = await evaluate(`(() => { const b = document.querySelector('[data-item-slot="${quick.slot}"]').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`);
    if (device) {
      await device.tap(box.x, box.y);
    } else {
      await s('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: box.x, y: box.y }] });
      await s('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    }
    // Used: the stack shrank or emptied, or the item answered with its menu (a dialogue).
    await until(`(() => { const d = window.xlqyPhone.snapshot; const q = d.scene.quick_items.find((x) => x.slot === ${quick.slot});
      return !q || q.quantity < ${quick.qty} || Boolean(d.view.play?.dialogue); })()`, 5000, 'use quick item').then(
      () => check('tapping the quick slot uses the item on the server', true, `${moved} x${quick.qty} -> used`),
      async () => check('tapping the quick slot uses the item on the server', false, `${moved}: revision ${before} -> ${await evaluate('window.xlqyPhone.snapshot.revision')}`),
    );
    await sleep(500);
    await shot('11-quick-item-used');
  }

  // 装配: bind the first active skill to F5 and read the server's quick bar back.
  await tap('[data-menu="character"]');
  // A life skill answers 装配 with the skill window's notice (toast), as the source does.
  const life = await evaluate(`document.querySelector('[data-panel="character"] [data-action="assign-quick"][data-pick-refusal]')?.closest('[data-skill]')?.dataset.skill ?? ''`);
  if (life) {
    await evaluate(`document.querySelector('[data-skill="${life}"]').scrollIntoView({ block: 'center' })`);
    await tap(`[data-skill="${life}"] [data-action="assign-quick"]`);
    const toast = await evaluate(`[...document.querySelectorAll('.toast')].map((t) => t.textContent).join(' | ')`);
    check('装配 on a non-pickable skill shows the source notice', /无需拿起|不必拿起|无法使用/.test(toast), `${life}: ${toast}`);
  }
  const skillId = await evaluate(`document.querySelector('[data-panel="character"] [data-action="assign-quick"]:not([data-pick-refusal])')?.closest('[data-skill]')?.dataset.skill ?? ''`);
  if (skillId) {
    await evaluate(`document.querySelector('[data-skill="${skillId}"]').scrollIntoView({ block: 'center' })`);
    await tap(`[data-skill="${skillId}"] [data-action="assign-quick"]`);
    await shot('09-quick-bar-picker');
    await tap('[data-pick-slot="4"]');
    await until(`window.xlqyPhone.snapshot.scene.quick_skills[4] === ${JSON.stringify(skillId)}`, 5000, 'quick bar F5').then(
      () => check('装配 binds the skill to F5 on the server', true, skillId),
      () => check('装配 binds the skill to F5 on the server', false, JSON.stringify(skillId)),
    );
    await sleep(300);
    const hudF5 = await evaluate(`document.querySelector('[data-skill-slot="4"] img.icon')?.getAttribute('src') ?? ''`);
    check('the F5 HUD slot shows the skill icon', hudF5.startsWith('/static/icons/skills/'), hudF5);
    await evaluate('window.__xlqyHandleBack()');
  } else {
    check('the hero has an active skill to bind', false);
  }
  await sleep(500);
  await shot('10-world-after');
} catch (error) {
  // Leave the state behind for the reader: a screenshot and the HUD error, if any.
  await shot('failure').catch(() => {});
  const hud = await evaluate(`[...document.querySelectorAll('[data-hud="art-error"], .toast')].map((e) => e.textContent).join(' | ')`).catch(() => '');
  check('review ran to the end', false, `${error.message}${hud ? ` — page: ${hud}` : ''}`);
}
await finish();
