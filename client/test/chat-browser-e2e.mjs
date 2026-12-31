import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { pinLocale } from './e2e/page-url.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const password = process.env.XLQY_PASSWORD;
const fixtures = [
  { role: 'alpha', account: process.env.XLQY_ACCOUNT_A, character: process.env.XLQY_CHARACTER_A },
  { role: 'beta', account: process.env.XLQY_ACCOUNT_B, character: process.env.XLQY_CHARACTER_B },
];
if (![reviewUrl, wsUrl, serverBase, password].every(Boolean)
  || !fixtures.every((entry) => entry.account && entry.character)) {
  throw new Error('chat browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/chat-browser-e2e/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  executablePath: process.env.XLQY_CHROMIUM_PATH || undefined,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
});

const players = new Map();
const errors = [];
const actions = [];
const checkpoints = [];
const nextFrames = (player) => player.page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));
const render = (player) => player.page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = (player) => player.page.evaluate(() => JSON.parse(window.xlqy_ui_state()));

function playerUrl(fixture) {
  const url = new URL(reviewUrl);
  url.searchParams.set('account', fixture.account);
  url.searchParams.set('password', password);
  url.searchParams.set('char', fixture.character);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', wsUrl);
  url.searchParams.set('server-http-base', serverBase);
  return url.toString();
}

async function openPlayer(fixture) {
  const context = await browser.newContext({
    viewport: { width: 800, height: 600 }, deviceScaleFactor: 1,
  });
  const page = await context.newPage();
  page.on('pageerror', (error) => errors.push(`${fixture.role}: ${error}`));
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
      errors.push(`${fixture.role}: ${message.text()}`);
    }
  });
  await page.goto(pinLocale(playerUrl(fixture)), { waitUntil: 'domcontentloaded', timeout });
  await page.waitForFunction((name) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true && value.hud?.name === name
        && value.frame_rendered === true && value.map?.cells_drawn > 0;
    } catch { return false; }
  }, fixture.character, { timeout });
  await waitForActorAssets(page, { timeout, label: `${fixture.role} chat E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  const player = {
    ...fixture,
    page,
    context,
    canvas: page.locator('#game'),
    captureContract: await page.evaluate(() => ({
      width: window.innerWidth,
      height: window.innerHeight,
      devicePixelRatio: window.devicePixelRatio,
    })),
  };
  players.set(fixture.role, player);
  return player;
}

async function semanticPosition(player, id) {
  const center = await player.page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [(node.rect.x + node.rect.width / 2) / 100,
      (node.rect.y + node.rect.height / 2) / 100];
  }, id);
  const bounds = await player.canvas.boundingBox();
  if (!bounds) throw new Error(`${player.role}: game canvas has no pointer bounds`);
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  return {
    center,
    position: {
      x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
      y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
    },
  };
}

async function pointer(player, id) {
  const target = await semanticPosition(player, id);
  await player.canvas.hover({ position: target.position });
  await nextFrames(player);
  await player.canvas.click({ position: target.position, delay: 50 });
  await nextFrames(player);
  actions.push({ role: player.role, pointerTarget: id, logicalCenter: target.center });
}

async function selectChannel(player, id, expected) {
  await pointer(player, `hud.chat.channel.${id}`);
  await player.page.waitForFunction((label) =>
    JSON.parse(window.xlqy_ui_state()).chat_channel === label, expected, { timeout });
}

async function typeDraft(player, text) {
  if ((await uiState(player)).chat_draft !== '') {
    throw new Error(`${player.role}: chat draft was not empty before keyboard input`);
  }
  await pointer(player, 'hud.chat.input');
  await player.page.keyboard.type(text, { delay: 10 });
  actions.push({ role: player.role, keyboardInput: text, target: 'hud.chat.input' });
  await player.page.waitForFunction((expected) =>
    JSON.parse(window.xlqy_ui_state()).chat_draft === expected, text, { timeout });
}

// Status.cpp SendChatText refuses a line within 2000 ms of the last send
// (发言间隔时间太短) and keeps the draft (7d1cd2160), so each send waits out the
// source interval measured from the previous one.
const CHAT_SEND_INTERVAL_MS = 2_100;

async function waitSendInterval(player) {
  const elapsed = Date.now() - (player.lastSubmitAt ?? 0);
  if (elapsed < CHAT_SEND_INTERVAL_MS) await player.page.waitForTimeout(CHAT_SEND_INTERVAL_MS - elapsed);
}

async function submitDraft(player) {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    await waitSendInterval(player);
    await pointer(player, 'hud.chat.enter');
    player.lastSubmitAt = Date.now();
    if ((await uiState(player)).chat_draft === '') return;
  }
  throw new Error(`${player.role}: chat enter did not submit the focused draft`);
}

// A refused line keeps its draft (Status.cpp SendChatText returns before
// clearing the edit box), so the player deletes it with the keyboard.
async function submitRefused(player, text) {
  await waitSendInterval(player);
  await pointer(player, 'hud.chat.enter');
  player.lastSubmitAt = Date.now();
  await pointer(player, 'hud.chat.input');
  await player.page.keyboard.press('End');
  for (let index = 0; index < text.length; index += 1) await player.page.keyboard.press('Backspace');
  actions.push({ role: player.role, keyboardClear: text, target: 'hud.chat.input' });
  await player.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).chat_draft === '', null, { timeout });
}

async function send(player, text) {
  await typeDraft(player, text);
  await submitDraft(player);
}

async function waitChat(player, expected) {
  await player.page.waitForFunction((line) => {
    try {
      return (JSON.parse(window.xlqy_render()).chat ?? []).some((value) =>
        value.channel === line.channel && value.from === line.from
          && value.to === line.to && value.text === line.text);
    } catch { return false; }
  }, expected, { timeout });
}

function overflow(value) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}

async function checkpoint(id, title) {
  const state = {};
  for (const player of players.values()) {
    await nextFrames(player);
    const screenshot = `${id}-${player.role}.png`;
    await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
    const value = await render(player);
    state[player.role] = {
      screenshot,
      chat: value.chat ?? [],
      ui: await uiState(player),
      overflow: overflow(value),
    };
  }
  checkpoints.push({ id, title, state });
}

const nodeText = (value, id) => {
  const node = (value.ui_trace?.nodes ?? []).find((entry) => entry.id === id);
  return node && (node.paint ?? []).filter((paint) => paint.value != null).map((paint) => paint.value).join(' ');
};
const waitNode = (player, id, words = '') => player.page.waitForFunction(([wanted, part]) => {
  const node = JSON.parse(window.xlqy_render()).ui_trace.nodes.find((entry) => entry.id === wanted);
  return node && JSON.stringify(node.paint ?? []).includes(part);
}, [id, words], { timeout });
const openWindows = async (player) => (await uiState(player)).open;
const popupProof = {};

// The chat popup: beta was spoken to and answers in it.
async function popupChecks(alpha, beta) {
  await waitNode(beta, 'hud.action.chat', '1');
  popupProof.buttonCountsUnread = true;
  await beta.page.keyboard.press('v');
  await waitNode(beta, 'window.Chat');
  await pointer(beta, 'chat.popup.talk.0');
  await waitNode(beta, 'chat.popup.line.0', 'chat-private-pointer');
  await beta.page.waitForFunction(() => !JSON.stringify(JSON.parse(window.xlqy_render()).ui_trace.nodes
    .find((entry) => entry.id === 'hud.action.chat').paint).includes('value'), null, { timeout });
  popupProof.readingTakesTheMarkAway = true;

  // Letters that open windows go into the line and nowhere else.
  await pointer(beta, 'chat.popup.input');
  const before = await openWindows(beta);
  const standing = (await render(beta)).player.predicted;
  await beta.page.keyboard.type('popup das ew', { delay: 10 });
  await beta.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).chat_draft === 'popup das ew', null, { timeout });
  popupProof.typingOpensNoWindow = JSON.stringify(await openWindows(beta)) === JSON.stringify(before);
  for (const key of ['ArrowLeft', 'ArrowUp', 'ArrowRight', 'ArrowDown']) await beta.page.keyboard.press(key, { delay: 80 });
  await beta.page.keyboard.press('End');
  popupProof.typingDoesNotWalk = standing != null
    && JSON.stringify((await render(beta)).player.predicted) === JSON.stringify(standing);
  await checkpoint('02-popup-writing', '聊天窗口：私聊标签里打字');
  await waitSendInterval(beta);
  await beta.page.keyboard.press('Enter');
  beta.lastSubmitAt = Date.now();
  const answer = { channel: 5, from: beta.character, to: alpha.character, text: 'popup das ew' };
  await Promise.all([waitChat(alpha, answer), waitChat(beta, answer)]);
  popupProof.answerArrives = true;

  // Escape ends the writing first; then the keys are the game's again.
  await beta.page.keyboard.press('Escape');
  await nextFrames(beta);
  popupProof.stillOpenAfterWriting = (await openWindows(beta)).includes('Chat');
  await beta.page.keyboard.press('e');
  await beta.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).open.includes('Inventory'), null, { timeout });
  await beta.page.keyboard.press('e');
  await beta.page.waitForFunction(() => !JSON.parse(window.xlqy_ui_state()).open.includes('Inventory'), null, { timeout });
  popupProof.keysPlayTheGame = true;

  await pointer(beta, 'chat.popup.tab.0');
  await pointer(beta, 'chat.popup.search');
  await beta.page.keyboard.type('1357', { delay: 10 });
  await waitNode(beta, 'chat.popup.line.0', 'MAP 1357');
  popupProof.searchFinds = !nodeText(await render(beta), 'chat.popup.line.1');
  await pointer(beta, 'chat.popup.search.clear');

  await pointer(beta, 'chat.popup.people');
  await waitNode(beta, 'chat.popup.person.0', alpha.character);
  popupProof.nearbyPeople = true;
  await checkpoint('02-popup-people', '聊天窗口：附近的人');

  const title = await semanticPosition(beta, 'chat.popup.title');
  const bounds = await beta.canvas.boundingBox();
  const from = [bounds.x + title.position.x - 60, bounds.y + title.position.y];
  const place = async () => (await render(beta)).ui_trace.nodes.find((entry) => entry.id === 'window.Chat').rect;
  const start = await place();
  await beta.page.mouse.move(...from);
  await nextFrames(beta);
  await beta.page.mouse.down();
  await nextFrames(beta);
  await beta.page.mouse.move(from[0] + 30, from[1] + 20, { steps: 4 });
  await nextFrames(beta);
  await beta.page.mouse.up();
  await nextFrames(beta);
  const end = await place();
  popupProof.dragMoves = Math.abs(end.x - start.x - 3_000) < 200 && Math.abs(end.y - start.y - 2_000) < 200;
  await beta.page.keyboard.press('v');
  await beta.page.waitForFunction(() => !JSON.parse(window.xlqy_ui_state()).open.includes('Chat'), null, { timeout });

  // The system box: a line of its own, a click on 清空 takes it off the screen.
  await pointer(alpha, 'hud.system-log.filter');
  await waitNode(alpha, 'hud.system-log.menu.short');
  await checkpoint('02-system-box-menu', '【系】的筛选菜单');
  await pointer(alpha, 'hud.system-log.menu.clear');
  await alpha.page.waitForFunction(() => !JSON.parse(window.xlqy_render()).ui_trace.nodes
    .some((entry) => /^hud\.system-log\.\d+$/.test(entry.id)), null, { timeout });
  popupProof.clearEmptiesTheBoxOnly = (await render(alpha)).chat.some((line) => line.channel === 6);
  if ((await render(alpha)).ui_trace.nodes.some((entry) => entry.id === 'hud.system-log.menu')) {
    await pointer(alpha, 'hud.system-log.filter');
  }
}

let fatal = null;
try {
  const alpha = await openPlayer(fixtures[0]);
  const beta = await openPlayer(fixtures[1]);
  for (const message of [
    { id: 'world', label: '世界', channel: 0, text: 'chat-world-pointer' },
    // Status.cpp CheckText refuses a 世界/区域/附近 line sharing over half of
    // its bytes with one sent in the last 60 s (7d1cd2160), so the three
    // lines use disjoint characters.
    { id: 'map', label: '本图', channel: 1, text: 'MAP 1357' },
    { id: 'near', label: '附近', channel: 2, text: 'NEXT 2468' },
  ]) {
    await selectChannel(alpha, message.id, message.label);
    await send(alpha, message.text);
    const expected = { channel: message.channel, from: alpha.character, to: '', text: message.text };
    await Promise.all([waitChat(alpha, expected), waitChat(beta, expected)]);
  }
  await checkpoint('00-world-map-near', '公聊、区域、附近：真实频道/键盘/发送');

  await selectChannel(alpha, 'guild', '帮派');
  await typeDraft(alpha, 'chat-guild-negative');
  await submitRefused(alpha, 'chat-guild-negative');
  await alpha.page.waitForFunction(() => (JSON.parse(window.xlqy_render()).chat ?? [])
    .some((line) => line.channel === 6 && line.text === '您还没有帮派'), null, { timeout });
  await checkpoint('01-guild-negative', '无帮派负向路由');

  await selectChannel(alpha, 'private', '私聊');
  await pointer(alpha, 'hud.chat.target');
  await alpha.page.evaluate((name) => window.xlqy_ui(`chattarget:${name}`), beta.character);
  actions.push({ role: alpha.role, imeDraftBridge: beta.character, target: 'hud.chat.target' });
  await send(alpha, 'chat-private-pointer');
  const privateLine = {
    channel: 5, from: alpha.character, to: beta.character, text: 'chat-private-pointer',
  };
  await Promise.all([waitChat(alpha, privateLine), waitChat(beta, privateLine)]);
  await checkpoint('02-private-target', '私聊目标与双端投递');

  await popupChecks(alpha, beta);

  // Team membership is scenario setup; chat controls below remain real input.
  // Since f99c407b0 (SOC-07) an invite needs a team the inviter already
  // leads, so alpha first presses 新建队伍 in the Team window.
  await pointer(alpha, 'hud.action.team');
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_render()).ui_trace.nodes
    .some((node) => node.id === 'team.action.0'), null, { timeout });
  await pointer(alpha, 'team.action.0');
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_render()).team_state?.is_leader === true,
    null, { timeout });
  await pointer(alpha, 'hud.action.team');
  await Promise.all([
    alpha.page.evaluate(() => window.xlqy_ui('open:Nearby')),
    beta.page.evaluate(() => window.xlqy_ui('open:Nearby')),
  ]);
  await nextFrames(alpha);
  await nextFrames(beta);
  await alpha.page.evaluate(() => {
    window.xlqy_ui('nearrow:0');
    window.xlqy_ui('social:组队');
  });
  await beta.page.waitForFunction((name) =>
    JSON.parse(window.xlqy_render()).window?.message_tip?.actor === name,
  alpha.character, { timeout });
  await beta.page.evaluate((name) => window.xlqy_ui(`teaminvite:accept:${name}`), alpha.character);
  await Promise.all([
    alpha.page.evaluate(() => window.xlqy_ui('open:Team')),
    beta.page.evaluate(() => window.xlqy_ui('open:Team')),
  ]);
  actions.push({ typedScenarioSetup: 'two-member-team' });
  await alpha.page.waitForFunction((name) =>
    JSON.parse(window.xlqy_render()).window?.team?.members?.some((entry) => entry.name === name),
  beta.character, { timeout });
  await selectChannel(alpha, 'team', '组队');
  await send(alpha, 'chat-team-pointer');
  const teamLine = { channel: 3, from: alpha.character, to: '', text: 'chat-team-pointer' };
  await Promise.all([waitChat(alpha, teamLine), waitChat(beta, teamLine)]);
  await checkpoint('03-team-positive', '组队频道双端投递');

  await pointer(alpha, 'hud.chat.color');
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).chat_color_menu_open);
  await checkpoint('04-color-menu', '原版颜色面板');
  await pointer(alpha, 'hud.chat.color-menu.4');
  await alpha.page.waitForFunction(() => {
    const state = JSON.parse(window.xlqy_ui_state());
    return state.chat_colors[3] === 4 && !state.chat_color_menu_open;
  }, null, { timeout });

  const beforeClear = (await render(alpha)).chat;
  await pointer(alpha, 'hud.chat.clear');
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).chat_clear_confirmation);
  await checkpoint('06-clear-confirmation', '清屏确认框');
  await pointer(alpha, 'hud.chat.clear-confirm.cancel');
  await alpha.page.waitForFunction(() => !JSON.parse(window.xlqy_ui_state()).chat_clear_confirmation);
  // New lines may come in meanwhile; none of the old ones may go.
  const afterCancel = (await render(alpha)).chat;
  if (!beforeClear.every((line) => afterCancel.some((kept) => kept.channel === line.channel && kept.text === line.text))) {
    throw new Error(`cancel cleared chat: ${JSON.stringify({ beforeClear, afterCancel })}`);
  }
  await pointer(alpha, 'hud.chat.clear');
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).chat_clear_confirmation);
  await pointer(alpha, 'hud.chat.clear-confirm.ok');
  await alpha.page.waitForFunction(() =>
    !JSON.parse(window.xlqy_ui_state()).chat_clear_confirmation
      && JSON.parse(window.xlqy_render()).chat.length === 0);
  await checkpoint('07-clear-confirmed', '清屏确认后的空日志');

  const betaCount = (await render(beta)).chat.length;
  await pointer(alpha, 'hud.chat.enter');
  await nextFrames(beta);
  if ((await render(beta)).chat.length !== betaCount) throw new Error('blank submit emitted a chat line');
  await checkpoint('08-blank-submit-negative', '空消息不发送');
} catch (error) {
  fatal = error;
  errors.push(error.stack ?? String(error));
} finally {
  await Promise.all([...players.values()].map((player) => player.context.close().catch(() => {})));
  await browser.close();
}

const pointerTargets = new Set(actions.filter((entry) => entry.pointerTarget)
  .map((entry) => entry.pointerTarget));
const assertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  allSixChannelsRealPointer: ['world', 'map', 'near', 'team', 'guild', 'private']
    .every((id) => pointerTargets.has(`hud.chat.channel.${id}`)),
  actualKeyboardAndSendCovered: actions.some((entry) => entry.keyboardInput === 'chat-world-pointer')
    && pointerTargets.has('hud.chat.input') && pointerTargets.has('hud.chat.enter'),
  guildNegativeCovered: checkpoints.some((entry) => entry.id === '01-guild-negative'),
  privateAndTeamPositiveCovered: ['02-private-target', '03-team-positive']
    .every((id) => checkpoints.some((entry) => entry.id === id)),
  popup: ['buttonCountsUnread', 'readingTakesTheMarkAway', 'typingOpensNoWindow', 'typingDoesNotWalk', 'answerArrives',
    'stillOpenAfterWriting', 'keysPlayTheGame', 'searchFinds', 'nearbyPeople', 'dragMoves', 'clearEmptiesTheBoxOnly']
    .every((proof) => popupProof[proof] === true),
  colorRealPointer: pointerTargets.has('hud.chat.color-menu.4'),
  clearCancelConfirmAndBlankNegative: ['06-clear-confirmation', '07-clear-confirmed', '08-blank-submit-negative']
    .every((id) => checkpoints.some((entry) => entry.id === id)),
  nativeEightHundredBySixHundredEvidence: [...players.values()].every((player) =>
    player.captureContract.width === 800 && player.captureContract.height === 600
      && player.captureContract.devicePixelRatio === 1),
  noTextOverflow: checkpoints.every((entry) =>
    Object.values(entry.state).every((state) => state.overflow.length === 0)),
};
const passed = Object.values(assertions).every(Boolean);
const captureContracts = Object.fromEntries([...players.values()]
  .map((player) => [player.role, player.captureContract]));
const report = {
  schemaVersion: 1,
  passed,
  transport: 'binary FlatBuffers WebSocket',
  captureContracts,
  screenshotScale: '800x600 DPR 1',
  assertions,
  popupProof,
  errors,
  actions,
  checkpoints,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const cards = checkpoints.flatMap((entry) => Object.entries(entry.state).map(([role, state]) =>
  `<article><h2>${entry.id} · ${role}</h2><p>${entry.title}</p><img src="${state.screenshot}" alt="${entry.id} ${role}"><pre>${JSON.stringify({ chat: state.chat, ui: state.ui }, null, 2)}</pre></article>`)).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>聊天 HUD E2E</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.summary{color:${passed ? '#3fb950' : '#f85149'}}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}img{width:100%;height:auto;background:#000}pre{white-space:pre-wrap;overflow-wrap:anywhere}</style></head><body><h1>聊天 HUD 分类化 E2E</h1><p class="summary">${passed ? 'PASS' : 'FAIL'} · 六频道真实点击 / 键盘输入 / 发送 / 颜色 / 清屏正反断言</p><main>${cards}</main></body></html>`);
console.log(JSON.stringify({ passed, assertions, popupProof, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
