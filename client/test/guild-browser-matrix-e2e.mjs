import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { pinLocale } from './e2e/page-url.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverHttpBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/guild-browser-matrix/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
const guildName = '测试帮派';
if (!reviewUrl || !wsUrl || !serverHttpBase) {
  throw new Error('review, websocket and game HTTP URLs are required');
}

const fixtures = [
  ['master', 'XLQY_MASTER_ACCOUNT', 'XLQY_MASTER_PASSWORD', 'XLQY_MASTER_CHARACTER'],
  ['deputy', 'XLQY_DEPUTY_ACCOUNT', 'XLQY_DEPUTY_PASSWORD', 'XLQY_DEPUTY_CHARACTER'],
  ['member', 'XLQY_MEMBER_ACCOUNT', 'XLQY_MEMBER_PASSWORD', 'XLQY_MEMBER_CHARACTER'],
  ['outsider', 'XLQY_OUTSIDER_ACCOUNT', 'XLQY_OUTSIDER_PASSWORD', 'XLQY_OUTSIDER_CHARACTER'],
].map(([role, accountKey, passwordKey, characterKey]) => ({
  role,
  account: process.env[accountKey],
  password: process.env[passwordKey],
  character: process.env[characterKey],
}));
if (!fixtures.every((fixture) => fixture.account && fixture.password && fixture.character)) {
  throw new Error('all four declarative browser handles are required');
}

await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  executablePath: process.env.XLQY_CHROMIUM_PATH || undefined,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
});
const errors = [];
const checkpoints = [];
const actionTrace = [];
const players = new Map();
const resultCursor = new Map();

const render = (player) => player.page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = (player) => player.page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const nextFrames = (player) => player.page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));

function playerUrl(fixture) {
  const url = new URL(reviewUrl);
  url.searchParams.set('account', fixture.account);
  url.searchParams.set('password', fixture.password);
  url.searchParams.set('char', fixture.character);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', wsUrl);
  url.searchParams.set('server-http-base', serverHttpBase);
  return url.toString();
}

async function openPlayer(fixture) {
  const context = await browser.newContext({ viewport: { width: 800, height: 600 } });
  const page = await context.newPage();
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
      errors.push(`${fixture.role}: console: ${message.text()}`);
    }
  });
  page.on('pageerror', (error) => errors.push(`${fixture.role}: pageerror: ${error}`));
  page.on('response', (response) => {
    if (response.status() >= 400 && new URL(response.url()).pathname !== '/favicon.ico') {
      errors.push(`${fixture.role}: http ${response.status()}: ${response.url()}`);
    }
  });
  await page.goto(pinLocale(playerUrl(fixture)), { waitUntil: 'domcontentloaded', timeout });
  await page.waitForFunction((name) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true
        && value.frame_rendered === true
        && value.hud?.name === name
        && value.map?.cells_drawn > 0
        && value.sprites_ready > 0;
    } catch { return false; }
  }, fixture.character, { timeout });
  await waitForActorAssets(page, { timeout, label: `${fixture.role} guild-matrix E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  const player = { ...fixture, context, page, canvas: page.locator('#game') };
  players.set(fixture.role, player);
  await pointer(player, 'hud.action.guild');
  await page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).open.includes('Guild'),
    null, { timeout });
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
  actionTrace.push({ role: player.role, pointerTarget: id, logicalCenter: target.center });
}

function guildMatches(guild, expected) {
  if (!guild) return false;
  if (expected.name !== undefined && guild.name !== expected.name) return false;
  if (expected.master !== undefined && guild.master !== expected.master) return false;
  if (expected.memberCount !== undefined && guild.members?.length !== expected.memberCount) return false;
  if (expected.money !== undefined && guild.money !== expected.money) return false;
  if (expected.noticeText !== undefined
    && !guild.notices?.some((notice) => notice.text === expected.noticeText)) return false;
  return (expected.members ?? []).every((wanted) => guild.members?.some((member) =>
    member.name === wanted.name
      && (wanted.rank === undefined || member.rank === wanted.rank)
      && (wanted.title === undefined || member.title === wanted.title)
      && (wanted.online === undefined || member.online === wanted.online)));
}

async function waitGuild(player, expected, description) {
  await player.page.waitForFunction((condition) => {
    try {
      const guild = JSON.parse(window.xlqy_render()).window?.guild;
      if (!guild) return false;
      if (condition.name !== undefined && guild.name !== condition.name) return false;
      if (condition.master !== undefined && guild.master !== condition.master) return false;
      if (condition.memberCount !== undefined && guild.members?.length !== condition.memberCount) return false;
      if (condition.money !== undefined && guild.money !== condition.money) return false;
      if (condition.noticeText !== undefined
        && !guild.notices?.some((notice) => notice.text === condition.noticeText)) return false;
      return (condition.members ?? []).every((wanted) => guild.members?.some((member) =>
        member.name === wanted.name
          && (wanted.rank === undefined || member.rank === wanted.rank)
          && (wanted.title === undefined || member.title === wanted.title)
          && (wanted.online === undefined || member.online === wanted.online)));
    } catch { return false; }
  }, expected, { timeout });
  await nextFrames(player);
  const observed = (await render(player)).window?.guild;
  if (!guildMatches(observed, expected)) throw new Error(`${player.role}: ${description}`);
  return observed;
}

async function dispatchCommand(player, value) {
  actionTrace.push({ role: player.role, typedScenarioSetup: value });
  await player.page.evaluate((command) => window.xlqy_cmd(command), value);
}

async function serverClock(command, milliseconds = 0) {
  const suffix = command === 'advance' ? `/advance/${milliseconds}` : `/${command}`;
  const response = await fetch(`${serverHttpBase.replace(/\/$/, '')}/debug/simulation${suffix}`, {
    method: 'POST',
  });
  if (!response.ok) throw new Error(`server clock ${command} failed: ${response.status}`);
}

async function controlAllClocks(command, milliseconds = 0) {
  await serverClock(command, milliseconds);
  await Promise.all([...players.values()].map((player) => player.page.evaluate(
    ({ name, delta }) => window.xlqy_time(name, delta),
    { name: command, delta: milliseconds },
  )));
  await Promise.all([...players.values()].map(nextFrames));
}

async function submitGuildModal(player, actionIndex, input, imeBridge = false) {
  await pointer(player, `guild.action.${actionIndex}`);
  await player.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).modal?.startsWith('Input:'), null, { timeout });
  await pointer(player, 'modal.input');
  if (imeBridge) {
    await player.page.evaluate((value) => window.xlqy_ui(`modaldraft:${value}`), input);
    actionTrace.push({ role: player.role, imeBridge: input, target: 'modal.input' });
  } else {
    await player.page.keyboard.type(input, { delay: 10 });
    actionTrace.push({ role: player.role, keyboardInput: input, target: 'modal.input' });
  }
  await player.page.waitForFunction((expected) =>
    JSON.parse(window.xlqy_ui_state()).modal_draft === expected, input, { timeout });
  await pointer(player, 'modal.confirm');
  await player.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).modal == null,
    null, { timeout });
}

async function waitResult(player, operation, ok) {
  const cursorKey = `${player.role}:${operation}`;
  const previousRequestId = resultCursor.get(cursorKey) ?? null;
  await player.page.waitForFunction(({ expectedOperation, expectedOk, excludedRequestId }) => {
    try {
      const result = JSON.parse(window.xlqy_render()).window?.guild?.last_command_result;
      return result?.operation === expectedOperation
        && result.ok === expectedOk
        && (excludedRequestId == null || result.client_request_id !== excludedRequestId);
    } catch { return false; }
  }, { expectedOperation: operation, expectedOk: ok, excludedRequestId: previousRequestId }, { timeout });
  await nextFrames(player);
  const result = (await render(player)).window.guild.last_command_result;
  if (!ok && !result.reason) throw new Error(`${player.role}: denied ${operation} had no reason`);
  resultCursor.set(cursorKey, result.client_request_id);
  return result;
}

async function waitPrompt(player, kind, actor) {
  await player.page.waitForFunction(({ expectedKind, expectedActor }) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return value.window?.message_tip?.kind === expectedKind
        && value.window.message_tip.actor === expectedActor
        && value.semantic_ids?.includes('message-tip.accept')
        && value.semantic_ids?.includes('message-tip.reject');
    } catch { return false; }
  }, { expectedKind: kind, expectedActor: actor }, { timeout });
  await nextFrames(player);
}

async function waitNoPrompt(player) {
  await player.page.waitForFunction(() => {
    try {
      return JSON.parse(window.xlqy_render()).window?.message_tip == null;
    } catch { return false; }
  }, null, { timeout });
  await nextFrames(player);
}

function textOverflow(value) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}

async function checkpoint(id) {
  const state = {};
  for (const player of players.values()) {
    await nextFrames(player);
    const screenshot = `${id}-${player.role}.png`;
    await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
    const rendered = await render(player);
    state[player.role] = {
      character: player.character,
      screenshot,
      guild: rendered.window?.guild ?? null,
      prompt: rendered.window?.message_tip ?? null,
      semanticIds: rendered.semantic_ids ?? [],
      uiTrace: rendered.ui_trace ?? null,
      ui: await uiState(player),
      textOverflow: textOverflow(rendered),
    };
  }
  checkpoints.push({ id, state });
}

let fatalError = null;
try {
  await Promise.all(fixtures.map(openPlayer));
  await controlAllClocks('pause');
  const master = players.get('master');
  const deputy = players.get('deputy');
  const member = players.get('member');
  const outsider = players.get('outsider');
  const initialMembers = [
    { name: master.character, rank: '帮主', online: true },
    { name: deputy.character, rank: '副帮主', online: true },
    { name: member.character, rank: '帮众', online: true },
  ];
  await Promise.all([master, deputy, member].map((player) => waitGuild(player, {
    name: guildName, master: master.character, memberCount: 3, members: initialMembers,
  }, 'initial declarative guild did not converge')));
  await waitGuild(outsider, { name: '', memberCount: 0 }, 'outsider unexpectedly joined');
  await checkpoint('00-initial-four-authorities');

  await submitGuildModal(deputy, 0, 'DeniedNotice');
  await waitResult(deputy, 'PublishNotice', false);
  await pointer(member, 'guild.member.2');
  await submitGuildModal(member, 3, 'Guard');
  await waitResult(member, 'AssignTitle', false);
  await submitGuildModal(outsider, 7, '1');
  await waitResult(outsider, 'Donate', false);
  await checkpoint('01-denied-state-preserved');

  await submitGuildModal(master, 0, 'MatrixNotice');
  await waitResult(master, 'PublishNotice', true);
  await Promise.all([master, deputy, member].map((player) => waitGuild(player, {
    name: guildName, memberCount: 3, noticeText: 'MatrixNotice',
  }, 'published notice was not projected')));
  await checkpoint('02-master-published-notice');

  await pointer(master, 'guild.notice.1');
  // 删除公告 calls DeleteGroupMessage directly with no popup (Menpai.cpp:88-91,
  // 8ec6b0b56), so the press itself is the request.
  await pointer(master, 'guild.action.1');
  await waitResult(master, 'DeleteNotice', true);
  await pointer(master, 'guild.member.2');
  await submitGuildModal(master, 2, '长老', true);
  await waitResult(master, 'AssignRank', true);
  await Promise.all([master, deputy, member].map((player) => waitGuild(player, {
    name: guildName, members: [{ name: member.character, rank: '长老' }],
  }, 'assigned rank was not projected')));
  await pointer(deputy, 'guild.member.2');
  await submitGuildModal(deputy, 3, 'Guard');
  await waitResult(deputy, 'AssignTitle', true);
  await Promise.all([master, deputy, member].map((player) => waitGuild(player, {
    name: guildName, members: [{ name: member.character, rank: '长老', title: 'Guard' }],
  }, 'assigned title was not projected')));
  await checkpoint('03-rank-and-title');

  await dispatchCommand(master, `guild-invite ${outsider.character}`);
  await waitResult(master, 'Invite', true);
  await waitPrompt(outsider, 'guild-invitation', master.character);
  await checkpoint('04-invitation-prompt');
  await controlAllClocks('advance', 60_000);
  await waitNoPrompt(outsider);
  await checkpoint('05-invitation-expired');

  await dispatchCommand(master, `guild-invite ${outsider.character}`);
  await waitResult(master, 'Invite', true);
  await waitPrompt(outsider, 'guild-invitation', master.character);
  await pointer(outsider, 'message-tip.reject');
  await waitResult(outsider, 'DecideInvitation', true);
  await waitGuild(outsider, { name: '', memberCount: 0 }, 'rejected invitation joined outsider');

  await dispatchCommand(outsider, `guild-apply ${deputy.character}`);
  await waitResult(outsider, 'Apply', true);
  await waitPrompt(deputy, 'guild-application', outsider.character);
  await checkpoint('06-application-prompt');
  await controlAllClocks('advance', 60_000);
  await waitNoPrompt(deputy);
  await checkpoint('07-application-expired');

  await dispatchCommand(outsider, `guild-apply ${deputy.character}`);
  await waitResult(outsider, 'Apply', true);
  await waitPrompt(deputy, 'guild-application', outsider.character);
  await pointer(deputy, 'message-tip.accept');
  await waitResult(deputy, 'DecideApplication', true);
  const fourMembers = [
    { name: master.character, online: true },
    { name: deputy.character, online: true },
    { name: member.character, rank: '长老', title: 'Guard', online: true },
    { name: outsider.character, rank: '帮众', title: '弟子', online: true },
  ];
  await Promise.all([master, deputy, member, outsider].map((player) => waitGuild(player, {
    name: guildName, memberCount: 4, members: fourMembers,
  }, 'application acceptance did not converge')));
  await checkpoint('08-application-accepted');

  await pointer(deputy, 'guild.member.3');
  await submitGuildModal(deputy, 4, 'KickReason');
  await waitResult(deputy, 'Kick', true);
  await waitGuild(outsider, { name: '', memberCount: 0 }, 'kicked outsider retained guild');
  await Promise.all([master, deputy, member].map((player) => waitGuild(player, {
    name: guildName, memberCount: 3,
  }, 'deputy kick did not converge')));
  await checkpoint('09-deputy-kicked-member');

  await submitGuildModal(member, 5, 'LeaveReason');
  await waitResult(member, 'Leave', true);
  await waitGuild(member, { name: '', memberCount: 0 }, 'member leave retained guild');
  await Promise.all([master, deputy].map((player) => waitGuild(player, {
    name: guildName, memberCount: 2,
  }, 'member leave did not converge')));
  await checkpoint('10-member-left');

  await pointer(master, 'guild.member.1');
  await submitGuildModal(master, 6, 'TransferReason');
  await waitResult(master, 'TransferMaster', true);
  await Promise.all([master, deputy].map((player) => waitGuild(player, {
    name: guildName,
    master: deputy.character,
    memberCount: 2,
    members: [
      { name: deputy.character, rank: '帮主' },
      { name: master.character, rank: '帮众' },
    ],
  }, 'master transfer did not converge')));
  await checkpoint('11-master-transferred');

  await dispatchCommand(deputy, 'guild-dissolve 测试解散');
  await waitResult(deputy, 'Dissolve', true);
  await Promise.all([master, deputy, member, outsider].map((player) => waitGuild(player, {
    name: '', memberCount: 0,
  }, 'dissolve did not clear browser guild projection')));
  await checkpoint('12-dissolved');
} catch (error) {
  fatalError = error;
  errors.push(`harness: ${error.stack ?? error}`);
} finally {
  await Promise.all([...players.values()].map((player) => player.context.close().catch(() => {})));
  await browser.close();
}

const checkpointIds = checkpoints.map((checkpointValue) => checkpointValue.id);
const assertions = {
  noHarnessFailure: fatalError == null,
  noBrowserErrors: errors.length === 0,
  fourIndependentContexts: players.size === 4,
  allThirteenCheckpoints: checkpointIds.length === 13,
  allEightGuildActionsRealPointer: (() => {
    const targets = new Set(actionTrace.flatMap((entry) => entry.pointerTarget ? [entry.pointerTarget] : []));
    return Array.from({ length: 8 }, (_, index) => `guild.action.${index}`)
      .every((target) => targets.has(target));
  })(),
  promptDecisionsRealPointer: actionTrace.some((entry) => entry.pointerTarget === 'message-tip.reject')
    && actionTrace.some((entry) => entry.pointerTarget === 'message-tip.accept'),
  actualKeyboardCovered: actionTrace.filter((entry) => entry.keyboardInput).length >= 7,
  chineseImeBridgeExplicit: actionTrace.some((entry) => entry.imeBridge === '长老'),
  scenarioSetupExplicitlySeparated: actionTrace.filter((entry) => entry.typedScenarioSetup).length === 5,
  everyCheckpointHasFourStates: checkpoints.every((entry) => Object.keys(entry.state).length === 4),
  everyCheckpointHasTypedUiAndTrace: checkpoints.every((entry) =>
    Object.values(entry.state).every((state) => state.ui && state.uiTrace)),
  noTextOverflow: checkpoints.every((entry) =>
    Object.values(entry.state).every((state) => state.textOverflow.length === 0)),
  deniedCheckpointCaptured: checkpointIds.includes('01-denied-state-preserved'),
  capabilityExpiryCaptured: checkpointIds.includes('05-invitation-expired')
    && checkpointIds.includes('07-application-expired'),
  invitationAndApplicationCaptured: checkpointIds.includes('04-invitation-prompt')
    && checkpointIds.includes('06-application-prompt'),
  lifecycleCompleted: checkpointIds.at(-1) === '12-dissolved',
};
const passed = Object.values(assertions).every(Boolean);
const report = {
  schemaVersion: 1,
  generatedAt: new Date().toISOString(),
  passed,
  worldId: 'guild/four-authorities',
  transport: 'binary FlatBuffers WebSocket',
  driver: 'real canvas pointer + keyboard for every visible guild control; invite/apply/dissolve are explicit scenario setup',
  viewport: { width: 800, height: 600, format: 'lossless PNG' },
  roles: fixtures.map(({ role, character }) => ({ role, character })),
  assertions,
  errors,
  actionTrace,
  checkpoints,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);

const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')
  .replaceAll('"', '&quot;').replaceAll("'", '&#39;');
const cards = checkpoints.flatMap((entry) => Object.entries(entry.state).map(([role, state]) => `
  <article><h2>${escapeHtml(entry.id)} · ${escapeHtml(role)}</h2>
  <img src="${escapeHtml(state.screenshot)}" alt="${escapeHtml(entry.id)} ${escapeHtml(role)}">
  <details><summary>typed guild state</summary><pre>${escapeHtml(JSON.stringify(state.guild, null, 2))}</pre></details></article>`)).join('');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>Guild 四浏览器权限与过期矩阵</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}.pass{color:#3fb950}.fail{color:#f85149}.summary{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:9px}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px;margin-top:18px}article{padding:12px;background:#161b22;border:1px solid #30363d;border-radius:9px}h2{font-size:16px;margin:0 0 10px}img{display:block;width:100%;background:#000}pre{white-space:pre-wrap;overflow-wrap:anywhere}a{color:#58a6ff}@media(max-width:900px){main{grid-template-columns:1fr}}</style></head><body><h1>Guild 四浏览器 FlatBuffers 权限与过期矩阵</h1><section class="summary"><strong class="${passed ? 'pass' : 'fail'}">${passed ? 'PASS' : 'FAIL'}</strong> · 帮主 / 副帮主 / 帮众 / 外人 · 13 checkpoints · 52 lossless screenshots · 60 秒受控时钟过期 · 全部 8 个公会按钮真实鼠标/键盘<br><a href="report.json">完整 typed state、UI trace 与 action trace</a></section><main>${cards}</main></body></html>`);

console.log(JSON.stringify({ passed, assertions, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
