import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';

const required = ['XLQY_REVIEW_URL', 'XLQY_SCENARIO_WS_URL', 'XLQY_SCENARIO_SERVER_HTTP_BASE',
  'XLQY_PASSWORD'];
for (const name of required) if (!process.env[name]) throw new Error(`${name} is required`);
const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/dialogue-pages-branches/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const browser = await chromium.launch({
  headless: true,
  executablePath: process.env.XLQY_CHROMIUM_PATH || undefined,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
});
const errors = [];
const checkpoints = [];
const actions = [];

async function openPlayer(account, character) {
  const context = await browser.newContext({ viewport: { width: 800, height: 600 }, deviceScaleFactor: 1 });
  const page = await context.newPage();
  page.on('pageerror', (error) => errors.push(String(error)));
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) errors.push(message.text());
  });
  const url = new URL(process.env.XLQY_REVIEW_URL);
  for (const [key, value] of Object.entries({
    account,
    password: process.env.XLQY_PASSWORD,
    char: character,
    'debug-simulation': '1',
    'ws-url': process.env.XLQY_SCENARIO_WS_URL,
    'server-http-base': process.env.XLQY_SCENARIO_SERVER_HTTP_BASE,
  })) url.searchParams.set(key, value);
  try {
    await page.goto(url.toString(), { waitUntil: 'domcontentloaded', timeout });
    await page.waitForFunction((name) => {
      try {
        const value = JSON.parse(window.xlqy_render());
        return window.xlqy_ready === true && value.hud?.name === name
          && value.map?.cells_drawn > 0 && value.sprites_ready > 0;
      } catch { return false; }
    }, character, { timeout });
    await waitForActorAssets(page, { timeout, label: `${character} dialogue-pages E2E actor asset gate` });
    await page.evaluate(() => window.xlqy_debug?.(true));
    return { account, character, context, page };
  } catch (error) {
    await context.close().catch(() => {});
    throw error;
  }
}

async function reconnectPlayer(account, character) {
  const deadline = Date.now() + timeout;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      return await openPlayer(account, character);
    } catch (error) {
      lastError = error;
      // This only waits for transport teardown; gameplay time remains locked
      // and every rendered transition is still driven by the debug clock.
      await new Promise((done) => setTimeout(done, 50));
    }
  }
  throw lastError ?? new Error(`timed out reconnecting ${character}`);
}

async function render(player) {
  return player.page.evaluate(() => JSON.parse(window.xlqy_render()));
}
async function cmd(player, command) {
  actions.push({ character: player.character, command, driver: 'typed-world-action' });
  await player.page.evaluate((value) => window.xlqy_cmd(value), command);
  await player.page.evaluate(() => window.xlqy_time('advance', 1));
  await player.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
}
async function pointer(player, id, command) {
  const center = await player.page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [(node.rect.x + node.rect.width / 2) / 100,
      (node.rect.y + node.rect.height / 2) / 100];
  }, id);
  const canvas = player.page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('dialogue game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  const position = {
    x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
    y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
  };
  await canvas.hover({ position });
  await player.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  await canvas.click({ position, delay: 50 });
  await player.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  actions.push({ character: player.character, command, driver: 'real-pointer',
    pointerTarget: id, logicalCenter: center });
}
async function checkpoint(player, id) {
  const value = await render(player);
  const screenshot = `${id}.png`;
  await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
  checkpoints.push({ id, character: player.character, screenshot, dialogue: value.dialogue,
    semanticIds: value.semantic_ids, uiTrace: value.ui_trace });
  return value.dialogue;
}
async function talk(player, npcName) {
  const value = await render(player);
  const npc = value.entities?.find((entity) => entity.name === npcName);
  if (!npc?.id) throw new Error(`typed NPC is absent: ${npcName}`);
  await cmd(player, `clickid ${npc.id}`);
  await player.page.waitForFunction((name) => JSON.parse(window.xlqy_render()).dialogue?.speaker === name,
    npcName, { timeout });
}
async function choose(player, index) {
  const before = (await render(player)).dialogue;
  await pointer(player, `dialogue.choice.${index}`, `say ${index}`);
  await player.page.waitForFunction(({ interaction, node }) => {
    const dialogue = JSON.parse(window.xlqy_render()).dialogue;
    return dialogue == null || dialogue.interaction_id !== interaction || dialogue.node_id !== node;
  }, { interaction: before.interaction_id, node: before.node_id }, { timeout });
}

let fatal = null;
const players = [];
try {
  const pages = await openPlayer('dialogue-pages-account', '翻页甲');
  players.push(pages);
  await talk(pages, '故事老人');
  await checkpoint(pages, '00-story-opening-line');
  await pointer(pages, 'dialogue.continue', 'dialoguecontinue');
  await pages.page.waitForFunction(() => JSON.parse(window.xlqy_render()).dialogue?.options?.length === 2,
    null, { timeout });
  await checkpoint(pages, '01-story-choice');
  await choose(pages, 0);
  const first = await checkpoint(pages, '02-story-first-long-page');
  if (!(first.page_count > 1 && first.page === 0)) {
    throw new Error(`故事老人 did not produce a multi-page source line: ${JSON.stringify(first)}`);
  }
  const initialIdentity = `${first.interaction_id}:${first.node_id}`;
  for (let pageIndex = 1; pageIndex < first.page_count; pageIndex += 1) {
    await pointer(pages, 'dialogue.continue', 'dialoguecontinue');
    await pages.page.waitForFunction((expected) => JSON.parse(window.xlqy_render()).dialogue?.page === expected,
      pageIndex, { timeout });
    const localPage = await checkpoint(pages, `03-story-local-page-${pageIndex + 1}`);
    if (`${localPage.interaction_id}:${localPage.node_id}` !== initialIdentity) {
      throw new Error('local dialogue pagination advanced the authoritative server node');
    }
  }
  await pointer(pages, 'dialogue.continue', 'dialoguecontinue');
  await pages.page.waitForFunction((identity) => {
    const dialogue = JSON.parse(window.xlqy_render()).dialogue;
    return dialogue == null || `${dialogue.interaction_id}:${dialogue.node_id}` !== identity;
  }, initialIdentity, { timeout });
  const interrupted = await checkpoint(pages, '04-story-server-advanced-after-last-page');

  await pages.context.close();
  const reconnected = await reconnectPlayer('dialogue-pages-account', '翻页甲');
  players.push(reconnected);
  await reconnected.page.waitForFunction(() => JSON.parse(window.xlqy_render()).dialogue == null,
    null, { timeout });
  await checkpoint(reconnected, '05-story-reconnect-cleared-interruption');
  await talk(reconnected, '故事老人');
  const fresh = await checkpoint(reconnected, '06-story-fresh-capability-after-reconnect');
  if (fresh.interaction_id === interrupted.interaction_id) {
    throw new Error('reconnect resurrected the interrupted dialogue capability');
  }

  const branches = await openPlayer('dialogue-branches-account', '分支乙');
  players.push(branches);
  await talk(branches, '故事老人');
  await pointer(branches, 'dialogue.continue', 'dialoguecontinue');
  await branches.page.waitForFunction(() => JSON.parse(window.xlqy_render()).dialogue?.options?.length === 2,
    null, { timeout });
  const choice = await checkpoint(branches, '10-story-alternate-choice');
  await choose(branches, 1);
  const rejectedBranch = await checkpoint(branches, '11-story-decline-branch');
  if (rejectedBranch.node_id === first.node_id) throw new Error('alternate choices converged before source branch execution');
} catch (error) {
  fatal = error;
  errors.push(error?.stack ?? String(error));
} finally {
  await Promise.all(players.map((player) => player.context.close().catch(() => {})));
  await browser.close();
}

const byId = (id) => checkpoints.find((entry) => entry.id === id)?.dialogue;
const assertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  multiPageSourceLine: (byId('02-story-first-long-page')?.page_count ?? 0) > 1,
  localPagesObserved: checkpoints.some((entry) => entry.id.includes('story-local-page')),
  serverAdvancesOnlyAfterLastPage: checkpoints.some((entry) => entry.id === '04-story-server-advanced-after-last-page'),
  sourceChoicePrompt: byId('01-story-choice')?.options?.length === 2,
  alternateBranchesDistinct: byId('02-story-first-long-page')?.node_id !== byId('11-story-decline-branch')?.node_id,
  reconnectClearsInterruptedDialogue: byId('05-story-reconnect-cleared-interruption') == null,
  reconnectIssuesFreshCapability: Boolean(byId('06-story-fresh-capability-after-reconnect')?.interaction_id)
    && byId('06-story-fresh-capability-after-reconnect')?.interaction_id
      !== byId('04-story-server-advanced-after-last-page')?.interaction_id,
  typedControlsPresent: checkpoints.some((entry) => entry.uiTrace?.nodes?.some((node) => node.id === 'dialogue.continue'))
    && checkpoints.some((entry) => entry.uiTrace?.nodes?.some((node) => node.id.startsWith('dialogue.choice.'))),
  visibleControlsUseRealPointer: actions.filter((entry) => entry.driver === 'real-pointer').length >= 5
    && !actions.some((entry) => entry.driver === 'typed-world-action'
      && (entry.command === 'dialoguecontinue' || entry.command.startsWith('say '))),
};
const report = { schemaVersion: 1, passed: Object.values(assertions).every(Boolean),
  transport: 'binary FlatBuffers WebSocket', screenshotScale: '800x600 native logical viewport, DPR 1',
  assertions, errors, actions, checkpoints };
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const cards = checkpoints.map((entry) => `<article><h2>${entry.id}</h2><img src="${entry.screenshot}"><pre>${JSON.stringify(entry.dialogue, null, 2)}</pre></article>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><meta charset="utf-8"><title>XLQY dialogue pages and branches</title><style>body{background:#181818;color:#eee;font-family:sans-serif;margin:20px}article{margin-bottom:32px}img{width:800px;max-width:100%;border:1px solid #555}pre{white-space:pre-wrap;background:#222;padding:12px}</style><h1>对话多页与分支 E2E — ${report.passed ? 'PASS' : 'FAIL'}</h1><pre>${JSON.stringify(assertions, null, 2)}</pre>${cards}`);
if (!report.passed) process.exitCode = 1;
