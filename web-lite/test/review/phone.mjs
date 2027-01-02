// One recorded phone session for review scenarios: an emulated 390x844
// touch phone with video, step screenshots and a check log. Scenarios drive
// it only through the visible UI (taps, typed text), like a player.
import { mkdir } from 'node:fs/promises';
import path from 'node:path';
import { chromium } from 'playwright';

export const wait = (ms) => new Promise((r) => setTimeout(r, ms));

export async function openPhone(browser, dir, url) {
  await mkdir(dir, { recursive: true });
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 2,
    isMobile: true,
    hasTouch: true,
    recordVideo: { dir, size: { width: 390, height: 844 } },
  });
  const page = await context.newPage();
  const phone = new Phone(context, page, dir);
  page.on('pageerror', (e) => phone.errors.push(String(e)));
  await page.goto(url, { waitUntil: 'load' });
  return phone;
}

export class Phone {
  constructor(context, page, dir) {
    this.context = context;
    this.page = page;
    this.dir = dir;
    this.steps = [];
    this.checks = [];
    this.errors = [];
    this.started = Date.now();
  }

  /** A captioned screenshot (also marks the video timeline). */
  async step(caption) {
    const file = `step-${String(this.steps.length + 1).padStart(2, '0')}.png`;
    await this.page.screenshot({ path: path.join(this.dir, file) });
    this.steps.push({ caption, file, at: ((Date.now() - this.started) / 1000).toFixed(1), state: await this.state() });
    console.log(`  · ${caption}`);
  }

  check(name, ok, detail = '') {
    this.checks.push({ name, ok: Boolean(ok), detail: typeof detail === 'string' ? detail : JSON.stringify(detail) });
    console.log(`  ${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` ${typeof detail === 'string' ? detail : JSON.stringify(detail)}` : ''}`);
  }

  async tap(selector) {
    const target = this.page.locator(selector).first();
    await target.scrollIntoViewIfNeeded({ timeout: 5000 }).catch(() => {});
    const box = await target.boundingBox({ timeout: 5000 }).catch(() => null);
    if (!box) throw new Error(`no ${selector} on screen`);
    await this.page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
  }

  async visible(selector) {
    return this.page.locator(selector).first().isVisible().catch(() => false);
  }

  async type(selector, text) {
    await this.tap(selector);
    await this.page.locator(selector).fill('');
    await this.page.keyboard.insertText(text);
  }

  /** A compact read of what the player sees (for the report, not for driving). */
  state() {
    return this.page.evaluate(() => {
      const d = window.xlqyPhone;
      if (!d) return {};
      const v = d.snapshot.view;
      const s = d.snapshot.scene;
      const t = v.play?.tasks;
      return {
        screen: v.screen,
        map: v.sheet?.map ?? '',
        level: v.sheet?.level ?? 0,
        exp: s?.player.exp_text ?? '',
        hp: s ? `${s.player.life}/${s.player.life_max}` : '',
        pos: s ? [s.player.x, s.player.y] : null,
        tasks: t ? t.titles.map((title, i) => `${title}${t.finished[i] ? '✓' : ''}`) : [],
        done: t?.done ?? 0,
        dialogue: v.play?.dialogue ? `${v.play.dialogue.speaker}：${v.play.dialogue.text.slice(0, 40)}` : '',
        nav: v.play?.navigation.active ? v.play.navigation.status : '',
        battle: v.play?.assistant.running ? v.play.assistant.status : '',
      };
    });
  }

  async close() {
    const video = this.page.video();
    await this.context.close();
    return video ? video.path() : null;
  }
}

export async function launch() {
  return chromium.launch({ headless: true, args: ['--no-sandbox'] });
}
