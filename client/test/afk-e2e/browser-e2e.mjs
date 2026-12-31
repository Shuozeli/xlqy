import { execFileSync } from 'node:child_process';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from '../scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from '../e2e/actor-asset-gate.mjs';
import { createClock } from '../scenario-review/clock.mjs';
import { renderedFrames } from '../scenario-review/browser.mjs';
import { TRIAL_REALM_SMOKE } from './catalog.mjs';
import { runAfkScenario } from './framework.mjs';

const requiredEnvironment = [
  'XLQY_REVIEW_URL', 'XLQY_SCENARIO_WS_URL', 'XLQY_SCENARIO_SERVER_HTTP_BASE',
  'XLQY_ACCOUNT', 'XLQY_PASSWORD', 'XLQY_CHARACTER', 'XLQY_BROWSER_OUTPUT',
];
for (const name of requiredEnvironment) {
  if (!process.env[name]) throw new Error(`missing browser E2E environment ${name}`);
}

const cdpUrl = process.env.XLQY_CDP_URL ?? 'http://127.0.0.1:9223';
if (!/^http:\/\/127\.0\.0\.1:\d+\/?$/.test(cdpUrl)) {
  throw new Error(`AFK browser E2E requires loopback-only Chrome CDP, received ${cdpUrl}`);
}
const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT);
const framesDir = resolve(outputDir, 'frames');
const snapshotsDir = resolve(outputDir, 'snapshots');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(framesDir, { recursive: true });
await mkdir(snapshotsDir, { recursive: true });

function playerUrl() {
  const url = new URL(process.env.XLQY_REVIEW_URL);
  url.searchParams.set('asset-base', process.env.XLQY_REVIEW_URL.replace(/\/$/, ''));
  url.searchParams.set('account', process.env.XLQY_ACCOUNT);
  url.searchParams.set('password', process.env.XLQY_PASSWORD);
  url.searchParams.set('char', process.env.XLQY_CHARACTER);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', process.env.XLQY_SCENARIO_WS_URL);
  url.searchParams.set('server-http-base', process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
  return url.toString();
}

function pwright(...args) {
  return execFileSync('pwright', ['--cdp', cdpUrl, ...args], {
    cwd: outputDir,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
}

const targetUrl = playerUrl();
pwright('open', targetUrl);
const browser = await chromium.connectOverCDP(cdpUrl);
const browserPages = browser.contexts().flatMap((context) => context.pages());
const page = browserPages.find((candidate) => candidate.url() === targetUrl);
if (!page) throw new Error(`Pwright-opened AFK page was not found: ${targetUrl}`);
await page.bringToFront();

const errors = [];
page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));
page.on('console', (message) => {
  if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
    errors.push(`console: ${message.text()}`);
  }
});
page.on('requestfailed', (request) => {
  // The audio engine cancels a skill sound that is still streaming when its
  // voice is dropped. A missing or broken sound is an HTTP or another error.
  if (request.failure()?.errorText === 'net::ERR_ABORTED'
    && /\.(wav|mp3|ogg)$/i.test(new URL(request.url()).pathname)) return;
  errors.push(`request failed: ${request.method()} ${request.url()}: ${request.failure()?.errorText ?? 'unknown'}`);
});

async function waitReady() {
  await page.waitForFunction((character) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true
        && value.character_state?.name === character
        && value.character_state?.asc_class === 3
        && value.map_name === '试炼幻境'
        && value.frame_rendered === true
        && value.map?.background?.ready === true
        && value.map?.background?.expected > 0
        && value.map?.background?.loaded === value.map?.background?.expected
        && value.map?.textures?.failed === 0
        && value.sprites_ready > 0
        && value.semantic_ids?.includes('hud.assistant-toggle')
        && value.assistant_status_ui?.synchronized === true
        && value.assistant_config_ui?.initialized === true;
    } catch { return false; }
  }, process.env.XLQY_CHARACTER, { timeout });
  await waitForActorAssets(page, { timeout, label: 'AFK E2E actor asset gate' });
  await page.evaluate(() => window.xlqy_debug?.(true));
  await renderedFrames(page);
}

await waitReady();
let clock = createClock(page, process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
await clock.pause();

const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));

async function waitUntil(label, predicate, maxMilliseconds = timeout) {
  const deadline = Date.now() + maxMilliseconds;
  let last = null;
  while (Date.now() < deadline) {
    last = await render();
    if (predicate(last)) return last;
    await clock.advanceClients();
  }
  throw new Error(`${label} timed out: ${JSON.stringify(last?.assistant_status_ui ?? last)}`);
}

async function semanticPosition(id) {
  const center = await page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    if (node.interaction === 'disabled') throw new Error(`disabled pointer target ${semanticId}`);
    return [(node.rect.x + node.rect.width / 2) / 100,
      (node.rect.y + node.rect.height / 2) / 100];
  }, id);
  const canvas = page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  return {
    canvas,
    position: {
      x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
      y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
    },
  };
}

async function pointer(id) {
  // A control the previous click revealed (a tab page) reaches the semantic
  // trace a frame or two later; wait for it instead of reading the old frame.
  await page.waitForFunction((semanticId) => {
    try {
      return (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
        .some((entry) => entry.id === semanticId && entry.visible && entry.rect);
    } catch { return false; }
  }, id, { timeout: 10_000 });
  const target = await semanticPosition(id);
  await target.canvas.hover({ position: target.position });
  await renderedFrames(page);
  await target.canvas.click({ position: target.position, delay: 40 });
  await renderedFrames(page);
}

async function typeWithPwright(id, value, semanticCommand, readValue) {
  await pointer(id);
  pwright('press', 'Meta+A');
  pwright('press', 'Backspace');
  pwright('type', value);
  await renderedFrames(page);
  let current = await render();
  if (readValue(current) !== value) {
    pwright('eval', `window.xlqy_ui(${JSON.stringify(semanticCommand)})`);
    await renderedFrames(page);
    current = await waitUntil(`Pwright IME bridge ${id}`, (candidate) => readValue(candidate) === value);
  }
  if (readValue(current) !== value) throw new Error(`Pwright input did not update ${id}`);
}

let frameIndex = 0;
async function videoFrame(label) {
  const filename = `frame-${String(frameIndex).padStart(4, '0')}.png`;
  await page.screenshot({ path: resolve(framesDir, filename), type: 'png' });
  frameIndex += 1;
  return { filename: `frames/${filename}`, label };
}

const videoFrames = [];
const driver = {
  readRender: render,
  configureAssistant: async (config) => {
    await pointer('hud.assistant-toggle');
    await pointer('assistant.tab.基本设置');
    const desired = new Set(config.activities);
    const state = await render();
    const activityNames = ['pickup', 'skin', 'gather', 'mine', 'combat'];
    for (let kind = 0; kind < 5; kind += 1) {
      const activityName = activityNames[kind];
      const activity = state.assistant_config_ui?.draft_activities
        ?.find((candidate) => candidate.kind === activityName);
      const shouldEnable = desired.has(activityName);
      if ((shouldEnable && activity?.enabled !== true)
        || (!shouldEnable && activity?.enabled === true)) {
        await pointer(`assistant.activity.${kind}.toggle`);
      }
    }
    // Since b76947121 a new character's stored config starts with the source
    // fresh-form protection: 自动逃跑 on for every coloured monster (db.rs
    // default_assistant_config). The trial realm keeps coloured monsters
    // within 700 of the 神犬 spawns, so AutoEscape -> OnEscape RandomMove
    // runs for the whole AFK window and never attacks. A white-monster farm
    // switches the 自动逃跑 master off on the 基本设置 page (Assistant.dfm
    // GroupBox masters), as a player does.
    if (config.escape === false) {
      await pointer('assistant.tab.基本设置');
      if ((await render()).assistant_config_ui?.draft_escape?.enabled === true) {
        await pointer('assistant.escape.master');
        await waitUntil('escape master off', (value) =>
          value.assistant_config_ui?.draft_escape?.enabled === false);
      }
    }
    // Since b76947121 combat target names live on the source 过滤助手 page
    // (one exact name per memo line), not in a per-activity filter popup.
    await pointer('assistant.tab.过滤助手');
    const combatDraft = (value) => value.assistant_config_ui?.draft_activities
      ?.find((candidate) => candidate.kind === 'combat');
    if (combatDraft(await render())?.name_filter_enabled !== true) {
      await pointer('assistant.filters.4.enabled');
      await waitUntil('combat name filter enabled', (value) =>
        combatDraft(value)?.name_filter_enabled === true);
    }
    const targetLines = config.combatTargets.join('\n');
    await pointer('assistant.filters.4.lines');
    pwright('press', 'Meta+A');
    pwright('press', 'Backspace');
    config.combatTargets.forEach((name, index) => {
      if (index > 0) pwright('press', 'Enter');
      pwright('type', name);
    });
    await renderedFrames(page);
    await waitUntil('combat filter lines', (value) =>
      combatDraft(value)?.include_exact_names?.join('\n') === targetLines);
    // Since b76947121 an assistant attack slot names a source F1-F10 quick
    // bar cell (m_QuickSkill) and a discrete interval choice, not a skill id
    // typed into a picker. Put the skill on the bar, then pick its cell.
    const attack = config.attackSkills[0];
    let quickSlot = ((await render()).hud?.quick_skill_ids ?? []).indexOf(attack.skillId);
    if (quickSlot < 0) {
      const level = ((await render()).test_character?.skill_levels ?? [])
        .find(([id]) => id === attack.skillId)?.[1];
      if (level === 0) await page.evaluate((value) => window.xlqy_cmd(value), `upskill ${attack.skillId}`);
      const bar = (await render()).hud?.quick_skill_ids ?? [];
      quickSlot = Math.max(0, bar.findIndex((id) => !id));
      await page.evaluate((value) => window.xlqy_cmd(value), `assignskill ${attack.skillId} ${quickSlot}`);
      await waitUntil(`${attack.skillId} on quick bar`, (value) =>
        value.hud?.quick_skill_ids?.[quickSlot] === attack.skillId);
    }
    await pointer('assistant.tab.技能助手');
    await pointer('assistant.skill.attack.0.select');
    await waitUntil('attack slot choices', (value) =>
      value.semantic_ids?.includes(`assistant.skill.attack.0.choice.${quickSlot}`));
    await pointer(`assistant.skill.attack.0.choice.${quickSlot}`);
    await waitUntil('attack slot quick cell', (value) =>
      value.assistant_config_ui?.draft_attack_skills?.[0]?.quick_slot === quickSlot);
    const intervalChoice = Math.round(attack.minimumIntervalMs / 1_000) - 1;
    await pointer('assistant.skill.attack.0.interval.choices');
    await waitUntil('attack interval choices', (value) =>
      value.semantic_ids?.includes(`assistant.skill.attack.0.interval.choice.${intervalChoice}`));
    await pointer(`assistant.skill.attack.0.interval.choice.${intervalChoice}`);
    await pointer('assistant.save');
    await waitUntil('assistant configuration acknowledgement', (value) =>
      value.assistant_config_ui?.server_revision === 1
        && value.assistant_config_ui?.dirty === false
        && value.assistant_config_ui?.saved_activities?.find((activity) => activity.kind === 'combat')
          ?.include_exact_names?.includes('神犬')
        && value.assistant_config_ui?.saved_attack_skills?.[0]?.quick_slot === quickSlot
        && value.assistant_config_ui?.saved_attack_skills?.[0]?.min_interval_ms
          === attack.minimumIntervalMs);
  },
  startAssistant: async () => {
    // The source 启动仙侣助手 checkbox (assistant.start) is in the window
    // footer; 保存设置 can leave the window closed.
    if (!(await render()).window?.open?.includes('Assistant')) await pointer('hud.assistant-toggle');
    await pointer('assistant.start');
    await waitUntil('assistant start acknowledgement', (value) => value.assistant_status_ui?.running === true);
    await pointer('assistant.close');
    videoFrames.push(await videoFrame('assistant-started'));
  },
  stopAssistant: async () => {
    const value = await render();
    if (!value.window?.open?.includes('Assistant')) await pointer('hud.assistant-toggle');
    await pointer('assistant.stop');
    await waitUntil('assistant stop acknowledgement', (current) =>
      current.assistant_status_ui?.phase === 'idle'
        && current.assistant_status_ui?.stop_reason === 'user_requested');
  },
  advance: async (milliseconds) => {
    await clock.advance(milliseconds);
    videoFrames.push(await videoFrame(`t+${frameIndex * milliseconds}ms`));
  },
  checkpoint: async (id, state) => {
    const png = resolve(snapshotsDir, `${id}.png`);
    const json = resolve(snapshotsDir, `${id}.json`);
    await page.screenshot({ path: png, type: 'png' });
    await writeFile(json, `${JSON.stringify(state, null, 2)}\n`);
    return { screenshot: `snapshots/${id}.png`, state: `snapshots/${id}.json` };
  },
  reconnect: async () => {
    await page.reload({ waitUntil: 'domcontentloaded', timeout });
    await waitReady();
    clock = createClock(page, process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
    await clock.pauseClient();
  },
};

let report;
try {
  report = await runAfkScenario({ scenario: TRIAL_REALM_SMOKE, driver });
  if (errors.length > 0) throw new Error(`browser emitted errors: ${JSON.stringify(errors)}`);
  report.browser = { url: targetUrl, cdp: cdpUrl, frameCount: frameIndex, errors };
  report.videoFrames = videoFrames;
  await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
  await writeFile(resolve(outputDir, 'index.html'), `<!doctype html>
<meta charset="utf-8"><title>三飞试炼幻境挂机 E2E</title>
<style>body{font-family:system-ui;background:#17130f;color:#f4e5c2;max-width:1100px;margin:30px auto}video,img{max-width:100%;border:1px solid #806844}code{color:#f8cb72}.grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}</style>
<h1>三飞试炼幻境挂机 E2E</h1>
<p>场景：<code>${report.scenarioId}</code>；受控时间：${report.simulatedMilliseconds}ms；击杀：${report.delta.kills}；经验：+${report.delta.experience}；元神：+${report.delta.numen}；释放技能：${report.observations.releasedSkillIds.join(', ')}</p>
<video controls autoplay muted loop src="afk-trial-e2e.mp4"></video>
<div class="grid">${report.checkpoints.map((checkpoint) => `<figure><img src="${checkpoint.evidence.screenshot}"><figcaption>${checkpoint.id}</figcaption></figure>`).join('')}</div>
<p><a href="report.json">完整机器可读报告</a> · <a href="frames/">逐帧快照</a></p>`);
  process.stdout.write(`${JSON.stringify({ ok: true, report }, null, 2)}\n`);
} finally {
  await clock.resume().catch(() => {});
}
// Playwright keeps the connectOverCDP transport alive after all awaited work
// has completed. This is an executable harness, so terminate only after every
// artifact write and clock cleanup above has finished; the dedicated Chrome
// process remains available for reviewing the result.
process.exit(0);
