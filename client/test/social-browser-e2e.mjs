import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { pinLocale } from './e2e/page-url.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverHttpBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const password = process.env.XLQY_PASSWORD;
const suite = process.env.XLQY_SOCIAL_SUITE ?? 'social';
const fixtures = [
  { role: 'alpha', account: process.env.XLQY_ACCOUNT_A, character: process.env.XLQY_CHARACTER_A },
  { role: 'beta', account: process.env.XLQY_ACCOUNT_B, character: process.env.XLQY_CHARACTER_B },
];
if (!reviewUrl || !wsUrl || !serverHttpBase || !password
  || !fixtures.every((fixture) => fixture.account && fixture.character)) {
  throw new Error('social browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/social-browser-e2e/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

// The E2E Chrome over CDP, like the other suites: a browser of our own with
// software drawing needs seconds for a frame, so a click seems to do nothing.
const browser = await chromium.connectOverCDP(
  process.env.XLQY_CDP_URL ?? process.env.XLQY_CDP ?? 'http://127.0.0.1:9223',
);
const players = new Map();
const errors = [];
const checkpoints = [];
const actions = [];
const render = (player) => player.page.evaluate(() => JSON.parse(window.xlqy_render()));
const nextFrames = (player) => player.page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));

function playerUrl(fixture) {
  const url = new URL(reviewUrl);
  url.searchParams.set('account', fixture.account);
  url.searchParams.set('password', password);
  url.searchParams.set('char', fixture.character);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', wsUrl);
  url.searchParams.set('server-http-base', serverHttpBase);
  return url.toString();
}

async function openPlayer(fixture) {
  const context = await browser.newContext({
    viewport: { width: 800, height: 600 },
    deviceScaleFactor: 1,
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
      return window.xlqy_ready === true
        && value.hud?.name === name
        && value.frame_rendered === true
        && value.map?.cells_drawn > 0
        && value.sprites_ready > 0;
    } catch { return false; }
  }, fixture.character, { timeout });
  await waitForActorAssets(page, { timeout, label: `${fixture.role} social E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  const canvas = page.locator('#game');
  const captureContract = await page.evaluate(() => ({
    width: window.innerWidth,
    height: window.innerHeight,
    devicePixelRatio: window.devicePixelRatio,
  }));
  const player = { ...fixture, page, context, canvas, captureContract };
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

async function pointerSemantic(player, id) {
  const target = await semanticPosition(player, id);
  await player.canvas.hover({ position: target.position });
  await nextFrames(player);
  await player.canvas.click({ position: target.position, delay: 50 });
  await nextFrames(player);
  actions.push({ role: player.role, pointerTarget: id, logicalCenter: target.center });
}

async function hoverSemantic(player, id) {
  const target = await semanticPosition(player, id);
  await player.canvas.hover({ position: target.position });
  await nextFrames(player);
  actions.push({ role: player.role, hoverTarget: id, logicalCenter: target.center });
}

async function pressSemanticForEvidence(player, id, checkpointId) {
  const target = await semanticPosition(player, id);
  await player.canvas.hover({ position: target.position });
  await player.page.mouse.down();
  await nextFrames(player);
  actions.push({ role: player.role, pressTarget: id, logicalCenter: target.center });
  await checkpoint(checkpointId);
  // Release outside the control so this visual pressed-state probe does not
  // trigger a business action before that action has its own focused E2E.
  await player.page.mouse.move(1, 1);
  await player.page.mouse.up();
  await nextFrames(player);
}

async function typeSemantic(player, id, value) {
  await pointerSemantic(player, id);
  // Headless Chromium does not provide the game's platform IME. Bridge only
  // the committed draft into the typed reducer; focus and every submission
  // remain real pointer interactions and the report labels this explicitly.
  const prefix = id === 'hud.chat.target' ? 'chattarget'
    : id === 'hud.chat.input' ? 'chatdraft' : 'modaldraft';
  await player.page.evaluate(({ command, text }) =>
    window.xlqy_ui(`${command}:${text}`), { command: prefix, text: value });
  actions.push({ role: player.role, typedDraftBridge: value, target: id });
  await nextFrames(player);
  if (id === 'hud.chat.input') {
    await player.page.waitForFunction((expected) =>
      JSON.parse(window.xlqy_ui_state()).chat_draft === expected, value, { timeout });
  } else if (id === 'hud.chat.target') {
    await player.page.waitForFunction((expected) =>
      JSON.parse(window.xlqy_ui_state()).chat_target === expected, value, { timeout });
  }
}

async function ensureWindow(player, window, hudAction) {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    const state = await uiState(player);
    if (state.open.includes(window)) {
      await player.page.waitForFunction((id) =>
        (JSON.parse(window.xlqy_render()).semantic_ids ?? []).includes(id),
      `window.${window}`, { timeout });
      return;
    }
    await pointerSemantic(player, hudAction);
    // The state may tell of the click a frame later; a second one would close it.
    await player.page.waitForFunction((id) =>
      JSON.parse(window.xlqy_ui_state()).open.includes(id), window, { timeout: 3_000 }).catch(() => {});
  }
  throw new Error(`${player.role}: real HUD clicks did not open ${window}`);
}

async function typedChat(player, command) {
  await player.page.evaluate((value) => window.xlqy_ui(value), command);
  await nextFrames(player);
  actions.push({ role: player.role, typedChatHarness: command });
}

// Keep the scenario readable in terms of the source actions while driving all
// of them through actual canvas pointer input. Chat remains an explicitly
// reported typed sub-harness until its separate HUD category is repaired; the
// Chinese modal draft uses the focused IME bridge above.
async function ui(player, command) {
  const exact = {
    'open:Nearby': () => ensureWindow(player, 'Nearby', 'hud.action.interact'),
    'open:Team': () => ensureWindow(player, 'Team', 'hud.action.team'),
    'open:Friend': () => ensureWindow(player, 'Friend', 'hud.action.friend'),
    'social:组队': () => pointerSemantic(player, 'nearby.action.0'),
    'team:New': () => pointerSemantic(player, 'team.action.0'),
    'team:Kick': () => pointerSemantic(player, 'team.action.1'),
    'team:Transfer': () => pointerSemantic(player, 'team.action.2'),
    'team:Leave': () => pointerSemantic(player, 'team.action.3'),
    'team:Invite': () => pointerSemantic(player, 'team.action.4'),
    'team:Attributes': () => pointerSemantic(player, 'team.action.5'),
    'team:Coordinates': () => pointerSemantic(player, 'team.action.6'),
    'team:Equipment': () => pointerSemantic(player, 'team.action.7'),
    friendadd: () => pointerSemantic(player, 'friend.action.0'),
    frienddel: () => pointerSemantic(player, 'friend.action.1'),
    modalcancel: () => pointerSemantic(player, 'modal.cancel'),
    modalok: () => pointerSemantic(player, 'modal.confirm'),
    chatcolor: () => typedChat(player, command),
    chatclear: () => typedChat(player, command),
    chatclearcancel: () => typedChat(player, command),
    chatclearconfirm: () => typedChat(player, command),
  };
  if (exact[command]) {
    await exact[command]();
    return;
  }
  let match = command.match(/^nearrow:(\d+)$/);
  if (match) return pointerSemantic(player, `nearby.player.${match[1]}`);
  match = command.match(/^teamrow:(\d+)$/);
  if (match) return pointerSemantic(player, `team.member.${match[1]}`);
  match = command.match(/^teamexp:(\d+)$/);
  if (match) return pointerSemantic(player, `team.exp-mode.${match[1]}`);
  match = command.match(/^teamitem:(\d+)$/);
  if (match) return pointerSemantic(player, `team.item-mode.${match[1]}`);
  match = command.match(/^friendtab:(\d+)$/);
  if (match) return pointerSemantic(player, `friend.tab.${match[1]}`);
  match = command.match(/^friend(?:row|inspect):(\d+)$/);
  if (match) return pointerSemantic(player, `friend.entry.${match[1]}`);
  match = command.match(/^friendscroll:max$/);
  if (match) {
    // Twenty-three entries with nineteen visible rows have four actual scroll
    // positions. Drive the original down-arrow instead of injecting an
    // unreachable line index into the view model.
    for (let line = 0; line < 4; line += 1) {
      await pointerSemantic(player, 'friend.scroll.down');
    }
    return;
  }
  match = command.match(/^(?:team|friend)invite:(accept|reject):/);
  if (match) return pointerSemantic(player, `message-tip.${match[1]}`);
  match = command.match(/^channel:(World|Map|Near|Team|Guild|Private)$/);
  if (match) return typedChat(player, command);
  match = command.match(/^chat:(.*)$/s);
  if (match) {
    // Status.cpp SendChatText refuses a line within 2000 ms of the previous
    // send (7d1cd2160); wait the source interval out between lines.
    const elapsed = Date.now() - (player.lastChatAt ?? 0);
    if (elapsed < 2_100) await player.page.waitForTimeout(2_100 - elapsed);
    player.lastChatAt = Date.now();
    return typedChat(player, command);
  }
  match = command.match(/^chattarget:(.*)$/s);
  if (match) return typedChat(player, command);
  match = command.match(/^chatcolorselect:(\d+)$/);
  if (match) return typedChat(player, command);
  match = command.match(/^modalinput:(.*)$/s);
  if (match) {
    await typeSemantic(player, 'modal.input', match[1]);
    return pointerSemantic(player, 'modal.confirm');
  }
  throw new Error(`${player.role}: unmapped real social interaction ${command}`);
}

async function selectNearby(player, targetName) {
  await player.page.waitForFunction((name) => {
    try {
      return JSON.parse(window.xlqy_render()).window?.nearby?.players
        ?.some((entry) => entry.name === name);
    } catch { return false; }
  }, targetName, { timeout });
  const value = await render(player);
  const index = value.window.nearby.players.findIndex((entry) => entry.name === targetName);
  if (index < 0) throw new Error(`${player.role}: nearby target ${targetName} absent`);
  await ui(player, `nearrow:${index}`);
}

async function waitPrompt(player, actor) {
  await player.page.waitForFunction((name) => {
    try {
      const prompt = JSON.parse(window.xlqy_render()).window?.message_tip;
      return prompt?.kind === 'team-invitation' && prompt.actor === name;
    } catch { return false; }
  }, actor, { timeout });
}

async function waitTeam(player, members, leader) {
  await player.page.waitForFunction(({ expectedMembers, expectedLeader }) => {
    try {
      const team = JSON.parse(window.xlqy_render()).window?.team;
      return team?.members?.length === expectedMembers.length
        && expectedMembers.every((name) => team.members.some((member) => member.name === name))
        && team.members.some((member) => member.name === expectedLeader && member.is_leader);
    } catch { return false; }
  }, { expectedMembers: members, expectedLeader: leader }, { timeout });
}

async function waitTeamModes(player, expMode, itemMode) {
  await player.page.waitForFunction(({ expectedExp, expectedItem }) => {
    try {
      const team = JSON.parse(window.xlqy_render()).window?.team;
      return team?.exp_mode === expectedExp && team?.item_mode === expectedItem;
    } catch { return false; }
  }, { expectedExp: expMode, expectedItem: itemMode }, { timeout });
}

async function waitInspection(player, kind, name) {
  await player.page.waitForFunction(({ expectedKind, expectedName }) => {
    try {
      const inspection = JSON.parse(window.xlqy_render()).window?.user_data;
      return inspection?.inspection_kind === expectedKind && inspection?.name === expectedName;
    } catch { return false; }
  }, { expectedKind: kind, expectedName: name }, { timeout });
}

async function waitFriend(player, name, online = undefined, present = true) {
  await player.page.waitForFunction(({ target, expectedOnline, expectedPresent }) => {
    try {
      const entries = JSON.parse(window.xlqy_render()).window?.friend?.entries ?? [];
      const entry = entries.find((value) => value.name === target);
      return expectedPresent
        ? Boolean(entry) && (expectedOnline == null || entry.online === expectedOnline)
        : !entry;
    } catch { return false; }
  }, { target: name, expectedOnline: online, expectedPresent: present }, { timeout });
}

async function waitChat(player, expected) {
  await player.page.waitForFunction((value) => {
    try {
      return (JSON.parse(window.xlqy_render()).chat ?? []).some((line) =>
        line.channel === value.channel
          && line.from === value.from
          && line.to === value.to
          && line.text === value.text);
    } catch { return false; }
  }, expected, { timeout });
}

async function uiState(player) {
  return player.page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
}

function overflow(value) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}

async function checkpoint(id) {
  const state = {};
  for (const player of players.values()) {
    // The simulation clock is controlled, but browser image decoding remains
    // asynchronous. Give egui's URI loader repaint opportunities before the
    // screenshot; this does not advance the declarative game clock.
    for (let attempt = 0; attempt < 4; attempt += 1) {
      await player.page.waitForTimeout(50);
      await nextFrames(player);
    }
    const screenshot = `${id}-${player.role}.png`;
    await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
    const value = await render(player);
    state[player.role] = {
      screenshot,
      worldEntities: value.entities ?? [],
      nearby: value.window?.nearby ?? null,
      team: value.window?.team ?? null,
      friend: value.window?.friend ?? null,
      chat: value.chat ?? [],
      chatUi: await uiState(player),
      userData: value.window?.user_data ?? null,
      prompt: value.window?.message_tip ?? null,
      overflow: overflow(value),
    };
  }
  checkpoints.push({ id, state });
}

let fatal = null;
try {
  // Establish the first accepted link before the second joins. Concurrent
  // admission is a separate connection-lifecycle stress case; this scenario
  // is the deterministic social-control matrix.
  const alpha = await openPlayer(fixtures[0]);
  const beta = await openPlayer(fixtures[1]);
  await Promise.all([ui(alpha, 'open:Nearby'), ui(beta, 'open:Nearby')]);
  await checkpoint('00-before-nearby-convergence');
  await Promise.all([
    selectNearby(alpha, beta.character),
    selectNearby(beta, alpha.character),
  ]);
  await checkpoint('00-nearby-typed-world');

  if (suite === 'interaction') {
    const interaction = await render(alpha);
    const panel = (interaction.ui_trace?.nodes ?? []).find((node) => node.id === 'window.Nearby');
    if (panel?.rect?.x !== 49000 || panel?.rect?.y !== 1800
      || panel?.rect?.width !== 30900 || panel?.rect?.height !== 37600) {
      throw new Error(`original interaction geometry mismatch: ${JSON.stringify(panel)}`);
    }
    const labels = interaction.window?.nearby?.actions ?? [];
    const expected = ['组队', '交易', '好友', '跟随', '资料', '私聊', '属性', '装备', '帮派', '看摊'];
    if (JSON.stringify(labels) !== JSON.stringify(expected)) {
      throw new Error(`interaction action matrix mismatch: ${JSON.stringify(labels)}`);
    }
    for (let index = 0; index < expected.length; index += 1) {
      await hoverSemantic(alpha, `nearby.action.${index}`);
      await pressSemanticForEvidence(
        alpha,
        `nearby.action.${index}`,
        `interaction-${String(index).padStart(2, '0')}-${expected[index]}`,
      );
    }
  }

  if (suite !== 'interaction') {

  // Status.cpp raw channels are 0..5 (公/区/近/队/派/私). Exercise the
  // independent browser sockets before any team topology exists.
  if (suite === 'social') {
  for (const message of [
    { channelName: 'World', channel: 0, text: 'world-two-browser' },
    // Status.cpp CheckText refuses a 世界/区域/附近 line sharing over half of
    // its bytes with one sent in the last 60 s (7d1cd2160): disjoint lines.
    { channelName: 'Map', channel: 1, text: 'MAP 1357' },
    { channelName: 'Near', channel: 2, text: 'NEXT 2468' },
  ]) {
    await ui(alpha, `channel:${message.channelName}`);
    await ui(alpha, `chat:${message.text}`);
    const expected = { channel: message.channel, from: alpha.character, to: '', text: message.text };
    await Promise.all([waitChat(alpha, expected), waitChat(beta, expected)]);
  }
  await checkpoint('00-chat-world-map-near');

  await ui(alpha, 'channel:Private');
  await ui(alpha, `chattarget:${beta.character}`);
  await ui(alpha, 'chat:private-two-browser');
  const privateLine = { channel: 5, from: alpha.character, to: beta.character, text: 'private-two-browser' };
  await Promise.all([waitChat(alpha, privateLine), waitChat(beta, privateLine)]);
  await checkpoint('00-chat-private-target');

  await ui(alpha, 'channel:Guild');
  await ui(alpha, 'chat:guild-unavailable');
  await alpha.page.waitForFunction(() => (JSON.parse(window.xlqy_render()).chat ?? [])
    .some((line) => line.channel === 6 && line.text === '您还没有帮派'), null, { timeout });
  await checkpoint('00-chat-guild-unavailable');

  await ui(alpha, 'chatcolor');
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).chat_color_menu_open === true);
  await checkpoint('00-chat-color-menu-source-palette');
  await ui(alpha, 'chatcolorselect:4');
  if ((await uiState(alpha)).chat_colors[4] !== 4) throw new Error('guild channel colour was not stored locally');

  const chatCountBeforeClear = (await render(alpha)).chat.length;
  await ui(alpha, 'chatclear');
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).chat_clear_confirmation === true);
  await checkpoint('00-chat-clear-confirmation');
  await ui(alpha, 'chatclearcancel');
  if ((await render(alpha)).chat.length !== chatCountBeforeClear) throw new Error('cancel cleared chat log');
  await ui(alpha, 'chatclear');
  await ui(alpha, 'chatclearconfirm');
  if ((await render(alpha)).chat.length !== 0) throw new Error('confirmed clear retained chat log');
  await checkpoint('00-chat-clear-confirmed');
  }

  // Since f99c407b0 (SOC-07) an invite needs a team the inviter already
  // leads: alpha presses 新建队伍 first, then reselects beta in 附近.
  await ui(alpha, 'open:Team');
  await ui(alpha, 'team:New');
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_render()).team_state?.is_leader === true,
    null, { timeout });
  await ui(alpha, 'open:Nearby');
  await selectNearby(alpha, beta.character);
  await ui(alpha, 'social:组队');
  await waitPrompt(beta, alpha.character);
  await checkpoint('01-team-invitation');
  await ui(beta, `teaminvite:reject:${alpha.character}`);
  await beta.page.waitForFunction(() => JSON.parse(window.xlqy_render()).window?.message_tip == null, null, { timeout });
  await checkpoint('02-team-rejected');

  await ui(alpha, 'open:Team');
  await ui(alpha, 'team:Invite');
  await waitPrompt(beta, alpha.character);
  await ui(beta, `teaminvite:accept:${alpha.character}`);
  await Promise.all([ui(alpha, 'open:Team'), ui(beta, 'open:Team')]);
  await Promise.all([
    waitTeam(alpha, [alpha.character, beta.character], alpha.character),
    waitTeam(beta, [alpha.character, beta.character], alpha.character),
  ]);
  await checkpoint('03-team-accepted-both-browsers');

  await ui(alpha, 'channel:Team');
  await ui(alpha, 'chat:team-two-browser');
  const teamLine = { channel: 3, from: alpha.character, to: '', text: 'team-two-browser' };
  await Promise.all([waitChat(alpha, teamLine), waitChat(beta, teamLine)]);
  await checkpoint('03-chat-team-topology');

  // Every source distribution checkbox crosses the typed protocol. Only the
  // leader may mutate it, and both browser projections must converge before
  // the next cross-socket command is issued.
  await ui(alpha, 'teamexp:1');
  await Promise.all([
    waitTeamModes(alpha, '共享模式', '个人拾取'),
    waitTeamModes(beta, '共享模式', '个人拾取'),
  ]);
  await ui(alpha, 'teamitem:1');
  await Promise.all([
    waitTeamModes(alpha, '共享模式', '自由拾取'),
    waitTeamModes(beta, '共享模式', '自由拾取'),
  ]);
  await checkpoint('04-leader-shared-free-distribution');

  await ui(beta, 'teamitem:2');
  await nextFrames(beta);
  const deniedMode = (await render(beta)).window.team;
  if (deniedMode.item_mode !== '自由拾取') {
    throw new Error(`non-leader changed item mode: ${deniedMode.item_mode}`);
  }
  await checkpoint('05-non-leader-distribution-denied');

  await ui(alpha, 'teamexp:0');
  await Promise.all([
    waitTeamModes(alpha, '独享模式', '自由拾取'),
    waitTeamModes(beta, '独享模式', '自由拾取'),
  ]);
  await ui(alpha, 'teamitem:2');
  await Promise.all([
    waitTeamModes(alpha, '独享模式', '轮流拾取'),
    waitTeamModes(beta, '独享模式', '轮流拾取'),
  ]);
  await ui(alpha, 'teamitem:0');
  await Promise.all([
    waitTeamModes(alpha, '独享模式', '个人拾取'),
    waitTeamModes(beta, '独享模式', '个人拾取'),
  ]);
  await checkpoint('06-all-five-distribution-options');

  const alphaTeam = (await render(alpha)).window.team;
  const betaIndex = alphaTeam.members.findIndex((member) => member.name === beta.character);
  await ui(alpha, `teamrow:${betaIndex}`);
  await ui(alpha, 'team:Attributes');
  await waitInspection(alpha, 'Attributes', beta.character);
  await checkpoint('07-inspect-member-attributes');
  await ui(alpha, 'team:Coordinates');
  await waitInspection(alpha, 'Coordinates', beta.character);
  const coordinates = (await render(alpha)).window.user_data;
  if (coordinates.x !== 8206 || coordinates.y !== 7777) {
    throw new Error(`coordinate inspection mismatch: ${coordinates.x},${coordinates.y}`);
  }
  await checkpoint('08-inspect-member-coordinates');
  await ui(alpha, 'team:Equipment');
  await waitInspection(alpha, 'Equipment', beta.character);
  const equipment = (await render(alpha)).window.user_data;
  if (equipment.equipment?.length !== 1 || !equipment.equipment[0].icon
    || equipment.bag?.length !== 1 || !equipment.bag[0].icon) {
    throw new Error(`equipment inspection did not render typed icons: ${JSON.stringify(equipment)}`);
  }
  await checkpoint('09-inspect-member-equipment');

  await ui(alpha, 'team:Transfer');
  await Promise.all([
    waitTeam(alpha, [alpha.character, beta.character], beta.character),
    waitTeam(beta, [alpha.character, beta.character], beta.character),
  ]);
  await checkpoint('10-leadership-transferred');

  const betaTeam = (await render(beta)).window.team;
  const alphaIndex = betaTeam.members.findIndex((member) => member.name === alpha.character);
  await ui(beta, `teamrow:${alphaIndex}`);
  await ui(beta, 'team:Kick');
  await beta.page.waitForFunction((name) => {
    const team = JSON.parse(window.xlqy_render()).window?.team;
    return team?.members?.length === 1 && team.members[0].name === name;
  }, beta.character, { timeout });
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_render()).window?.team?.members?.length === 0, null, { timeout });
  await checkpoint('11-new-leader-kicked-old-leader');

  await ui(alpha, 'team:New');
  await waitTeam(alpha, [alpha.character], alpha.character);
  await checkpoint('12-explicit-create-team');
  await ui(alpha, 'team:Leave');
  await alpha.page.waitForFunction(() => JSON.parse(window.xlqy_render()).window?.team?.members?.length === 0, null, { timeout });
  await checkpoint('13-explicit-leave-team');

  if (suite === 'social') {
  await ui(alpha, 'open:Friend');
  await ui(alpha, 'friendadd');
  await ui(alpha, `modalinput:${beta.character}`);
  await beta.page.waitForFunction((name) => {
    const prompt = JSON.parse(window.xlqy_render()).window?.message_tip;
    return prompt?.kind === 'friend-invitation' && prompt.actor === name;
  }, alpha.character, { timeout });
  await checkpoint('14-friend-invitation');
  await ui(beta, `friendinvite:reject:${alpha.character}`);
  await beta.page.waitForFunction(() => JSON.parse(window.xlqy_render()).window?.message_tip == null, null, { timeout });
  await checkpoint('15-friend-invitation-rejected');

  await ui(alpha, 'friendadd');
  await ui(alpha, `modalinput:${beta.character}`);
  await beta.page.waitForFunction((name) => {
    const prompt = JSON.parse(window.xlqy_render()).window?.message_tip;
    return prompt?.kind === 'friend-invitation' && prompt.actor === name;
  }, alpha.character, { timeout });
  await ui(beta, `friendinvite:accept:${alpha.character}`);
  await Promise.all([ui(alpha, 'open:Friend'), ui(beta, 'open:Friend')]);
  await Promise.all([
    waitFriend(alpha, beta.character, true),
    waitFriend(beta, alpha.character, true),
  ]);
  await checkpoint('16-friend-accepted-bilateral');
  const friendEntries = (await render(alpha)).window.friend.entries;
  const friendEntry = friendEntries.find((entry) => entry.name === beta.character);
  if (!friendEntry) throw new Error(`friend ${beta.character} absent before inspection`);
  const friendIndex = friendEntry.source_index;
  if (friendEntries[0]?.name !== beta.character || friendEntries.length !== 23) {
    throw new Error('source friend grouping/long-list projection did not match the original');
  }
  await ui(alpha, 'friendscroll:max');
  const scrolledFriend = (await render(alpha)).window.friend;
  if (scrolledFriend.scroll_start !== 4 || scrolledFriend.total_entries !== 23) {
    throw new Error(`source friend scrollbar did not reach its real maximum line 4: ${JSON.stringify(scrolledFriend)}`);
  }
  await checkpoint('16a-friend-long-list-scrolled');
  await ui(alpha, 'friendtab:1');
  const resetFriend = (await render(alpha)).window.friend;
  if (resetFriend.scroll_start !== 0 || resetFriend.selected !== 0) {
    throw new Error('friend tab switch did not reset source list selection and origin');
  }
  await ui(alpha, 'friendtab:0');
  await ui(alpha, `friendinspect:${friendIndex}`);
  await alpha.page.waitForFunction((name) => {
    const profile = JSON.parse(window.xlqy_render()).window?.user_data;
    return profile?.name === name
      // SOC-20 (ea56749e9): 关系 is 无 for an ordinary friend, as UserDataLog.cpp:181 defaults it.
      && profile?.relation === '无'
      && profile?.inspection_kind === 'Unspecified';
  }, beta.character, { timeout });
  const profileRender = await render(alpha);
  const profile = profileRender.window.user_data;
  const profileNodes = profileRender.ui_trace?.nodes ?? [];
  const profileWindow = profileNodes.find((node) => node.id === 'window.UserData');
  const profileFieldIds = new Set(profileNodes.map((node) => node.id));
  const requiredProfileFields = [
    'userdata.portrait', 'userdata.name', 'userdata.favor', 'userdata.level',
    'userdata.fame', 'userdata.partner', 'userdata.prof', 'userdata.guild',
    'userdata.relation', 'userdata.location',
  ];
  if (profile.level !== 90 || profile.profession !== '释家'
    || profile.favor !== 0 || profile.fame !== 4200
    || profile.partner !== '' || profile.guild !== ''
    || profile.portrait !== 0 || profile.gender !== 'Male' || profile.married !== false) {
    throw new Error(`friend profile typed fields mismatch: ${JSON.stringify(profile)}`);
  }
  if (profileWindow?.rect?.x !== 17700 || profileWindow?.rect?.y !== 21800
    || profileWindow?.rect?.width !== 44600 || profileWindow?.rect?.height !== 16300) {
    throw new Error(`friend profile did not use original UserDataLog geometry: ${JSON.stringify(profileWindow)}`);
  }
  if (!requiredProfileFields.every((id) => profileFieldIds.has(id))) {
    throw new Error(`friend profile missing original fields: ${requiredProfileFields.filter((id) => !profileFieldIds.has(id)).join(',')}`);
  }
  const userDataOrders = profileNodes
    .filter((node) => node.id === 'window.UserData' || node.parent_id === 'window.UserData' || node.id.startsWith('userdata.'))
    .map((node) => node.computed_order)
    .filter(Number.isInteger);
  const lowerWindowOrders = profileNodes
    .filter((node) => ['window.Nearby', 'window.Team', 'window.Friend'].includes(node.id)
      || ['window.Nearby', 'window.Team', 'window.Friend'].includes(node.parent_id)
      || /^(nearby|team|friend)\./.test(node.id))
    .map((node) => node.computed_order)
    .filter(Number.isInteger);
  if (userDataOrders.length === 0 || lowerWindowOrders.length === 0
    || Math.min(...userDataOrders) <= Math.max(...lowerWindowOrders)) {
    throw new Error(`UserDataLog is not the complete front-most social surface: ${JSON.stringify({ userDataOrders, lowerWindowOrders })}`);
  }
  await checkpoint('17-friend-profile-typed');

  // Presence is event-driven: no periodic state frame owns this UI. Closing
  // and reopening the independent browser must flip only the online bit.
  players.delete('beta');
  await beta.page.evaluate(() => window.xlqy_disconnect());
  await beta.page.waitForTimeout(100);
  await beta.context.close();
  await waitFriend(alpha, beta.character, false);
  await checkpoint('18-friend-offline-projection');
  const betaReconnected = await openPlayer(fixtures[1]);
  await ui(betaReconnected, 'open:Friend');
  await Promise.all([
    waitFriend(alpha, beta.character, true),
    waitFriend(betaReconnected, alpha.character, true),
  ]);
  await checkpoint('19-friend-reconnected-projection');

  await ui(alpha, `friendrow:${friendIndex}`);
  await ui(alpha, 'frienddel');
  await checkpoint('20-friend-delete-confirmation');
  await ui(alpha, 'modalcancel');
  await waitFriend(alpha, beta.character, true);
  await checkpoint('21-friend-delete-cancelled');
  await ui(alpha, 'frienddel');
  await ui(alpha, 'modalok');
  await Promise.all([
    waitFriend(alpha, beta.character, undefined, false),
    waitFriend(betaReconnected, alpha.character, undefined, false),
  ]);
  await checkpoint('22-friend-delete-confirmed');

  // Friend.cpp keeps enemy/block as two independent accordion lists. In the
  // web/mobile architecture they are durable server-owned filters, not a
  // browser-local convenience copy.
  await ui(alpha, 'friendtab:1');
  await ui(alpha, 'friendadd');
  await ui(alpha, 'modalinput:江湖仇敌');
  await checkpoint('23-enemy-add-attempt');
  await waitFriend(alpha, '江湖仇敌');
  await checkpoint('23-enemy-added');

  await ui(alpha, 'friendtab:2');
  await waitFriend(alpha, '江湖仇敌', undefined, false);
  await ui(alpha, 'friendadd');
  await ui(alpha, 'modalinput:聒噪玩家');
  await waitFriend(alpha, '聒噪玩家');
  await checkpoint('24-block-added-tab-isolated');

  players.delete('alpha');
  await alpha.page.evaluate(() => window.xlqy_disconnect());
  await alpha.page.waitForTimeout(100);
  await alpha.context.close();
  const alphaReconnected = await openPlayer(fixtures[0]);
  await ui(alphaReconnected, 'open:Friend');
  await ui(alphaReconnected, 'friendtab:1');
  await waitFriend(alphaReconnected, '江湖仇敌');
  await waitFriend(alphaReconnected, '聒噪玩家', undefined, false);
  await checkpoint('25-enemy-recovered-after-reconnect');
  await ui(alphaReconnected, 'friendtab:2');
  await waitFriend(alphaReconnected, '聒噪玩家');
  await waitFriend(alphaReconnected, '江湖仇敌', undefined, false);
  await checkpoint('26-block-recovered-after-reconnect');

  await ui(alphaReconnected, 'friendrow:0');
  await ui(alphaReconnected, 'frienddel');
  await waitFriend(alphaReconnected, '聒噪玩家', undefined, false);
  await ui(alphaReconnected, 'friendtab:1');
  await ui(alphaReconnected, 'friendrow:0');
  await ui(alphaReconnected, 'frienddel');
  await waitFriend(alphaReconnected, '江湖仇敌', undefined, false);
  await checkpoint('27-enemy-block-delete-immediate');
  }
  }
} catch (error) {
  fatal = error;
  errors.push(error.stack ?? String(error));
} finally {
  await Promise.all([...players.values()].map((player) => player.context.close().catch(() => {})));
  await browser.close();
}

const sharedAssertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  nativeEightHundredBySixHundredEvidence: [...players.values()].every((player) =>
    player.captureContract.width === 800
      && player.captureContract.height === 600
      && player.captureContract.devicePixelRatio === 1),
  noTextOverflow: checkpoints.every((checkpointValue) =>
    Object.values(checkpointValue.state).every((state) => state.overflow.length === 0)),
};
const teamAssertions = {
  rejectionCovered: checkpoints.some((entry) => entry.id === '02-team-rejected'),
  acceptanceCovered: checkpoints.some((entry) => entry.id === '03-team-accepted-both-browsers'),
  allDistributionOptionsCovered: checkpoints.some((entry) => entry.id === '06-all-five-distribution-options'),
  nonLeaderDistributionDenied: checkpoints.some((entry) => entry.id === '05-non-leader-distribution-denied'),
  allInspectionButtonsCovered: ['07-inspect-member-attributes', '08-inspect-member-coordinates', '09-inspect-member-equipment']
    .every((id) => checkpoints.some((entry) => entry.id === id)),
  transferCovered: checkpoints.some((entry) => entry.id === '10-leadership-transferred'),
  permissionAfterTransferCovered: checkpoints.some((entry) => entry.id === '11-new-leader-kicked-old-leader'),
  explicitCreateLeaveCovered: ['12-explicit-create-team', '13-explicit-leave-team']
    .every((id) => checkpoints.some((entry) => entry.id === id)),
  allEightTeamButtonsPointerCovered: Array.from({ length: 8 }, (_, index) => `team.action.${index}`)
    .every((id) => actions.some((entry) => entry.pointerTarget === id)),
  allFiveDistributionControlsPointerCovered: [0, 1]
    .every((index) => actions.some((entry) => entry.pointerTarget === `team.exp-mode.${index}`))
    && [0, 1, 2].every((index) => actions.some((entry) => entry.pointerTarget === `team.item-mode.${index}`)),
};
const socialAssertions = {
  friendInvitationRejectAcceptCovered: ['14-friend-invitation', '15-friend-invitation-rejected', '16-friend-accepted-bilateral']
    .every((id) => checkpoints.some((entry) => entry.id === id)),
  authoritativeFriendProjectionCovered: checkpoints.some((entry) => entry.id === '16-friend-accepted-bilateral'),
  originalFriendLongListScrollCovered: checkpoints.some((entry) => entry.id === '16a-friend-long-list-scrolled'),
  typedFriendProfileCovered: checkpoints.some((entry) => entry.id === '17-friend-profile-typed'),
  friendProfileOcclusionCovered: checkpoints.some((entry) => entry.id === '17-friend-profile-typed'),
  friendPresenceReconnectCovered: ['18-friend-offline-projection', '19-friend-reconnected-projection']
    .every((id) => checkpoints.some((entry) => entry.id === id)),
  friendDeleteCancelConfirmCovered: ['20-friend-delete-confirmation', '21-friend-delete-cancelled', '22-friend-delete-confirmed']
    .every((id) => checkpoints.some((entry) => entry.id === id)),
  friendDeleteIsBilateral: checkpoints.some((entry) => entry.id === '22-friend-delete-confirmed')
    && !((checkpoints.find((entry) => entry.id === '22-friend-delete-confirmed')?.state?.alpha?.friend?.entries ?? [])
      .some((entry) => entry.name === fixtures[1].character))
    && !((checkpoints.find((entry) => entry.id === '22-friend-delete-confirmed')?.state?.beta?.friend?.entries ?? [])
      .some((entry) => entry.name === fixtures[0].character)),
  enemyBlockIsolationReconnectCovered: [
    '23-enemy-added',
    '24-block-added-tab-isolated',
    '25-enemy-recovered-after-reconnect',
    '26-block-recovered-after-reconnect',
    '27-enemy-block-delete-immediate',
  ].every((id) => checkpoints.some((entry) => entry.id === id)),
  allSixChatChannelsCovered: ['World', 'Map', 'Near', 'Team', 'Guild', 'Private']
    .every((channel) => actions.some((entry) => entry.typedChatHarness === `channel:${channel}`)),
  actualPointerCovered: actions.some((entry) => entry.pointerTarget === 'hud.action.interact')
    && actions.some((entry) => entry.pointerTarget?.startsWith('nearby.player.'))
    && actions.some((entry) => entry.pointerTarget === 'team.action.4')
    && actions.some((entry) => entry.pointerTarget === 'friend.action.0'),
  typedDraftBridgeExplicit: actions.some((entry) => entry.typedDraftBridge
    && entry.target === 'modal.input'),
  typedChatHarnessExplicit: actions.some((entry) => entry.typedChatHarness?.startsWith('chat:'))
    && actions.some((entry) => entry.typedChatHarness?.startsWith('channel:')),
  authoritativeChatRoutingCovered: [
    '00-chat-world-map-near',
    '00-chat-private-target',
    '00-chat-guild-unavailable',
    '03-chat-team-topology',
  ].every((id) => checkpoints.some((entry) => entry.id === id)),
  sourceChatAuxiliaryControlsCovered: [
    '00-chat-color-menu-source-palette',
    '00-chat-clear-confirmation',
    '00-chat-clear-confirmed',
  ].every((id) => checkpoints.some((entry) => entry.id === id)),
};
const interactionAssertions = {
  originalInteractionPanelCovered: checkpoints.some((entry) => entry.id === '00-nearby-typed-world'),
  bothPlayersProjectedAndSelectable: checkpoints.every((entry) => entry.id.startsWith('interaction-')
    ? entry.state.alpha.nearby?.players?.some((player) => player.selected)
      && entry.state.beta.nearby?.players?.some((player) => player.selected)
    : true),
  allTenOriginalButtonsRendered: checkpoints.filter((entry) => entry.id.startsWith('interaction-')).length === 10,
  allTenOriginalButtonsHovered: Array.from({ length: 10 }, (_, index) => `nearby.action.${index}`)
    .every((id) => actions.some((entry) => entry.hoverTarget === id)),
  allTenOriginalButtonsPressed: Array.from({ length: 10 }, (_, index) => `nearby.action.${index}`)
    .every((id) => actions.some((entry) => entry.pressTarget === id)),
};
const assertions = suite === 'interaction'
  ? { ...sharedAssertions, ...interactionAssertions }
  : suite === 'team'
    ? { ...sharedAssertions, ...teamAssertions }
    : { ...sharedAssertions, ...teamAssertions, ...socialAssertions };
const passed = Object.values(assertions).every(Boolean);
const captureContracts = Object.fromEntries([...players.values()]
  .map((player) => [player.role, player.captureContract]));
const report = {
  schemaVersion: 1,
  suite,
  passed,
  transport: 'binary FlatBuffers WebSocket',
  captureContracts,
  screenshotScale: '800x600 DPR 1',
  assertions,
  errors,
  actions,
  checkpoints,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const cards = checkpoints.flatMap((entry) => Object.entries(entry.state).map(([role, state]) =>
  `<article><h2>${entry.id} · ${role}</h2><img src="${state.screenshot}" alt="${entry.id} ${role}"><details><summary>JSON / typed state</summary><pre>${JSON.stringify({ nearby: state.nearby, team: state.team, friend: state.friend, chat: state.chat, chatUi: state.chatUi, userData: state.userData, prompt: state.prompt }, null, 2)}</pre></details></article>`)).join('\n');
const title = suite === 'team' ? '组队 HUD 完整 E2E'
  : suite === 'interaction' ? '玩家交互 HUD 完整 E2E' : '社交双浏览器 E2E';
const summary = suite === 'team'
  ? '邀请拒绝/接受、八按钮、五种分配、权限、查看、移交、踢出、新建与离队'
  : suite === 'interaction'
    ? '原版玩家交互底图、附近玩家选择、十个原版按钮逐项 hover 与按下态'
    : '聊天、附近玩家、组队和好友完整矩阵';
const checks = Object.entries(assertions).map(([name, ok]) =>
  `<li class="${ok ? 'pass' : 'fail'}">${ok ? 'PASS' : 'FAIL'} · ${name}</li>`).join('');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>${title}</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif;overflow-x:auto}.summary,.pass{color:#3fb950}.fail{color:#f85149}main{display:flex;flex-direction:column;align-items:flex-start;gap:16px}article{box-sizing:content-box;width:800px;padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}img{display:block;width:800px;height:600px;max-width:none;background:#000;image-rendering:pixelated}details{margin-top:10px}summary{cursor:pointer;color:#58a6ff}pre{white-space:pre-wrap;overflow-wrap:anywhere}a{color:#58a6ff}</style></head><body><h1>${title}</h1><p class="summary">${passed ? 'PASS' : 'FAIL'} · ${summary}</p><ul>${checks}</ul><p><a href="report.json">需要时打开完整 report.json</a></p><main>${cards}</main></body></html>`);
console.log(JSON.stringify({ passed, assertions, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
