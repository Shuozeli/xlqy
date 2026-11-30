import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { createHash } from 'node:crypto';
import { chromium } from 'playwright';
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { pinLocale } from './e2e/page-url.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverHttpBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
if (!reviewUrl || !wsUrl || !serverHttpBase) {
  throw new Error('XLQY_REVIEW_URL, XLQY_SCENARIO_WS_URL and XLQY_SCENARIO_SERVER_HTTP_BASE are required');
}

const accountA = process.env.XLQY_ACCOUNT_A;
const accountB = process.env.XLQY_ACCOUNT_B;
const password = process.env.XLQY_PASSWORD;
const characterA = process.env.XLQY_CHARACTER_A;
const characterB = process.env.XLQY_CHARACTER_B;
if (![accountA, accountB, password, characterA, characterB].every(Boolean)) {
  throw new Error('both browser account fixtures are required');
}

// Source protocol validates GBK length as 4..=10 bytes. The production E2E
// server owns an isolated world, so a fixed valid name is deterministic.
const guildName = '双端测试帮';
const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/guild-browser-e2e/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
const captureGif = process.env.XLQY_GUILD_CAPTURE_GIF === '1';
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

const parseRender = (page) => page.evaluate(() => JSON.parse(window.xlqy_render()));
const nextFrames = (page) => page.evaluate(() => new Promise((resolveFrame) => {
  requestAnimationFrame(() => requestAnimationFrame(resolveFrame));
}));

function playerUrl(account, character) {
  const url = new URL(reviewUrl);
  url.searchParams.set('account', account);
  url.searchParams.set('password', password);
  url.searchParams.set('char', character);
  url.searchParams.set('profession', '2');
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', wsUrl);
  url.searchParams.set('server-http-base', serverHttpBase);
  return url.toString();
}

async function openPlayer(label, account, character) {
  const context = await browser.newContext({ viewport: { width: 800, height: 600 } });
  const page = await context.newPage();
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
      errors.push(`${label}: console: ${message.text()}`);
    }
  });
  page.on('pageerror', (error) => errors.push(`${label}: pageerror: ${error}`));
  page.on('response', (response) => {
    if (response.status() >= 400 && new URL(response.url()).pathname !== '/favicon.ico') {
      errors.push(`${label}: http ${response.status()}: ${response.url()}`);
    }
  });
  await page.goto(pinLocale(playerUrl(account, character)), { waitUntil: 'domcontentloaded', timeout });
  await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout });
  await page.waitForFunction((expectedName) => {
    try {
      const render = JSON.parse(window.xlqy_render());
      return render.frame_rendered === true
        && render.hud?.name === expectedName
        && render.map?.cells_drawn > 0
        && render.sprites_ready > 0;
    } catch { return false; }
  }, character, { timeout });
  await waitForActorAssets(page, { timeout, label: `${label} guild E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  return { context, page, canvas: page.locator('#game'), label, character };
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
  if (!bounds) throw new Error(`${player.label}: game canvas has no pointer bounds`);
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
  await nextFrames(player.page);
  await player.canvas.click({ position: target.position, delay: 50 });
  await nextFrames(player.page);
  actions.push({ role: player.label, pointerTarget: id, logicalCenter: target.center });
}

async function openGuild(player) {
  await pointer(player, 'hud.action.guild');
  await player.page.waitForFunction(() =>
    JSON.parse(window.xlqy_ui_state()).open.includes('Guild'), null, { timeout });
}

async function submitInput(player, actionId, value) {
  await pointer(player, actionId);
  await player.page.waitForFunction(() =>
    JSON.parse(window.xlqy_ui_state()).modal?.startsWith('Input:'), null, { timeout });
  await pointer(player, 'modal.input');
  await player.page.keyboard.type(value, { delay: 10 });
  actions.push({ role: player.label, keyboardInput: value, target: 'modal.input' });
  await player.page.waitForFunction((expected) =>
    JSON.parse(window.xlqy_ui_state()).modal_draft === expected, value, { timeout });
  await pointer(player, 'modal.confirm');
  await player.page.waitForFunction(() => JSON.parse(window.xlqy_ui_state()).modal == null,
    null, { timeout });
}

async function waitGuildResult(player, operation, ok) {
  await player.page.waitForFunction((expectedOperation) => {
    const result = JSON.parse(window.xlqy_render()).window?.guild?.last_command_result;
    return result?.operation === expectedOperation;
  }, operation, { timeout });
  const result = (await parseRender(player.page)).window.guild.last_command_result;
  if (result.ok !== ok) {
    throw new Error(`${operation}: expected ok=${ok}, observed ${JSON.stringify(result)}`);
  }
  if (!ok && !result.reason) throw new Error(`${operation} denial has no reason`);
  return result;
}

function guildMatches(guild, condition) {
  return guild != null
    && (condition.name == null || guild.name === condition.name)
    && (condition.memberCount == null || guild.members?.length === condition.memberCount)
    && (condition.money == null || guild.money === condition.money)
    && (condition.pendingGuild == null
      || guild.pending_invitation?.guild_name === condition.pendingGuild)
    && (condition.memberPresence ?? []).every(({ name, online }) =>
      guild.members?.some((entry) => entry.name === name && entry.online === online));
}

async function waitForGuild(player, condition, description) {
  try {
    await player.page.waitForFunction((expected) => {
      try {
        const guild = JSON.parse(window.xlqy_render()).window?.guild;
        return guild != null
          && (expected.name == null || guild.name === expected.name)
          && (expected.memberCount == null || guild.members?.length === expected.memberCount)
          && (expected.money == null || guild.money === expected.money)
          && (expected.pendingGuild == null
            || guild.pending_invitation?.guild_name === expected.pendingGuild)
          && (expected.memberPresence ?? []).every(({ name, online }) =>
            guild.members?.some((entry) => entry.name === name && entry.online === online));
      } catch { return false; }
    }, condition, { timeout });
  } catch (error) {
    const render = await parseRender(player.page).catch(() => null);
    const state = await player.page.evaluate(() => JSON.parse(window.xlqy_ui_state())).catch(() => null);
    throw new Error(`${description}; observed=${JSON.stringify({ guild: render?.window?.guild, messageTip: render?.window?.message_tip, state, browserErrors: errors })}; ${error}`);
  }
  await nextFrames(player.page);
  const render = await parseRender(player.page);
  if (!guildMatches(render.window?.guild, condition)) {
    throw new Error(`${player.label}: ${description}`);
  }
  return render;
}

async function waitForInvitation(player, expectedGuild) {
  await player.page.waitForFunction((guildName) => {
    try {
      const render = JSON.parse(window.xlqy_render());
      return render.window?.message_tip?.kind === 'guild-invitation'
        && render.window.message_tip.guild_name === guildName
        && render.semantic_ids?.includes('message-tip.accept')
        && render.semantic_ids?.includes('message-tip.reject');
    } catch { return false; }
  }, expectedGuild, { timeout });
  await nextFrames(player.page);
  return parseRender(player.page);
}

function textOverflow(render) {
  return (render.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}

async function captureInvitationTimeline(member, founder) {
  const stepMs = 20;
  const durationMs = 2_000;
  const frameDir = resolve(outputDir, 'invitation-frames');
  await mkdir(frameDir, { recursive: true });
  const cdp = await member.page.context().newCDPSession(member.page);
  const serverClock = async (command, milliseconds = 0) => {
    const suffix = command === 'advance' ? `/advance/${milliseconds}` : `/${command}`;
    const response = await fetch(`${serverHttpBase.replace(/\/$/, '')}/debug/simulation${suffix}`, {
      method: 'POST',
    });
    if (!response.ok) throw new Error(`server clock ${command} failed: ${response.status}`);
  };
  const clientClock = (player, command, milliseconds = 0) => player.page.evaluate(
    ({ name, delta }) => window.xlqy_time(name, delta),
    { name: command, delta: milliseconds },
  );
  const frames = [];
  let baseSeconds = null;
  let guildOpened = false;
  try {
    await serverClock('pause');
    await Promise.all([clientClock(member, 'pause'), clientClock(founder, 'pause')]);
    await Promise.all([nextFrames(member.page), nextFrames(founder.page)]);
    for (let logicalMs = 0; logicalMs <= durationMs; logicalMs += stepMs) {
      const event = logicalMs === 1_000 ? 'guild-invitation-accept' : null;
      if (event) {
        await member.page.evaluate(
          (name) => window.xlqy_ui(`guildinvite:accept:${name}`),
          guildName,
        );
      }
      if (logicalMs > 0) {
        await serverClock('advance', stepMs);
        await Promise.all([
          clientClock(member, 'advance', stepMs),
          clientClock(founder, 'advance', stepMs),
        ]);
        await Promise.all([nextFrames(member.page), nextFrames(founder.page)]);
      }
      const render = await parseRender(member.page);
      if (logicalMs >= 1_000 && render.window?.message_tip == null && !guildOpened) {
        await member.page.evaluate(() => window.xlqy_ui('open:Guild'));
        await nextFrames(member.page);
        guildOpened = true;
      }
      const capture = await cdp.send('Page.captureScreenshot', {
        format: 'png',
        fromSurface: true,
        captureBeyondViewport: false,
        optimizeForSpeed: true,
        clip: { x: 0, y: 0, width: 800, height: 600, scale: 1 },
      });
      const bytes = Buffer.from(capture.data, 'base64');
      const file = `frame-${String(frames.length).padStart(4, '0')}.png`;
      await writeFile(resolve(frameDir, file), bytes);
      if (baseSeconds == null) baseSeconds = render.timeline?.seconds ?? null;
      frames.push({
        tick: frames.length,
        logicalMs,
        file: `invitation-frames/${file}`,
        sha256: createHash('sha256').update(bytes).digest('hex'),
        event,
        timeline: render.timeline,
        prompt: render.window?.message_tip ?? null,
        guild: render.window?.guild ?? null,
        textOverflow: textOverflow(render),
      });
    }
  } finally {
    await serverClock('resume').catch((error) => errors.push(`server clock resume: ${error}`));
    await Promise.all([
      clientClock(member, 'resume').catch((error) => errors.push(`member clock resume: ${error}`)),
      clientClock(founder, 'resume').catch((error) => errors.push(`founder clock resume: ${error}`)),
    ]);
  }
  const assertions = {
    exactTwentyMillisecondTicks: frames.length === durationMs / stepMs + 1
      && frames.every((frame, index) => frame.tick === index && frame.logicalMs === index * stepMs),
    clientClockRemainedLocked: typeof baseSeconds === 'number' && frames.every((frame) =>
      frame.timeline?.paused === true
      && Math.abs((frame.timeline.seconds - baseSeconds) * 1_000 - frame.logicalMs) < 1),
    everyTickCaptured: frames.every((frame) => frame.sha256.length === 64),
    promptVisibleBeforeAccept: frames.filter((frame) => frame.logicalMs < 1_000)
      .every((frame) => frame.prompt?.kind === 'guild-invitation'),
    typedAcceptAtOneSecond: frames.find((frame) => frame.logicalMs === 1_000)?.event
      === 'guild-invitation-accept',
    promptDismissedAfterAccept: frames.at(-1)?.prompt == null,
    joinedGuildVisibleAfterAccept: frames.at(-1)?.guild?.name === guildName,
    noTextOverflow: frames.every((frame) => frame.textOverflow.length === 0),
  };
  const passed = Object.values(assertions).every(Boolean);
  await writeFile(resolve(outputDir, 'invitation-timeline.json'), `${JSON.stringify({
    schemaVersion: 1,
    passed,
    stepMs,
    durationMs,
    frameRate: 50,
    frameCount: frames.length,
    eventAtMs: 1_000,
    assertions,
    frames,
  }, null, 2)}\n`);
  if (!passed) throw new Error(`invitation timeline failed: ${JSON.stringify(assertions)}`);
  return { passed, assertions, frameCount: frames.length, stepMs, durationMs };
}

async function checkpoint(id, players) {
  const state = {};
  for (const player of players) {
    await nextFrames(player.page);
    const file = `${id}-${player.label}.png`;
    await player.page.screenshot({ path: resolve(outputDir, file), type: 'png' });
    state[player.label] = {
      screenshot: file,
      render: await parseRender(player.page),
      ui: await player.page.evaluate(() => JSON.parse(window.xlqy_ui_state())),
    };
  }
  for (const value of Object.values(state)) value.textOverflow = textOverflow(value.render);
  checkpoints.push({ id, state });
}

let founder;
let member;
let memberReconnected;
let fatalError = null;
let gifTimeline = null;
try {
  founder = await openPlayer('founder', accountA, characterA);
  member = await openPlayer('member', accountB, characterB);

  // The current source guild panel has no create/invite controls. Keep those
  // two operations explicitly classified as scenario setup; every visible
  // guild interaction below is driven by the real canvas pointer/keyboard.
  await founder.page.evaluate((name) => window.xlqy_cmd(`guild-create ${name}`), guildName);
  actions.push({ typedScenarioSetup: `guild-create ${guildName}` });
  await openGuild(founder);
  await waitForGuild(founder, { name: guildName, memberCount: 1 },
    'creation never reached founder UI');

  await submitInput(founder, 'guild.action.7', '100');
  await waitGuildResult(founder, 'Donate', true);
  await waitForGuild(founder, { name: guildName, memberCount: 1, money: 100 },
    'real donate interaction never reached guild UI');
  await checkpoint('00-founder-real-donate', [founder, member]);

  await submitInput(founder, 'guild.action.0', 'guildpointernotice');
  await waitGuildResult(founder, 'PublishNotice', true);
  await founder.page.waitForFunction(() =>
    JSON.parse(window.xlqy_render()).window.guild.notices
      .some((notice) => notice.text === 'guildpointernotice'), null, { timeout });

  await founder.page.evaluate((target) => window.xlqy_cmd(`guild-invite ${target}`), characterB);
  actions.push({ typedScenarioSetup: `guild-invite ${characterB}` });
  const invitation = await waitForInvitation(member, guildName);
  if (!invitation.semantic_ids?.includes('message-tip.accept')
    || !invitation.semantic_ids?.includes('message-tip.reject')) {
    throw new Error('invitation prompt has no typed Bevy accept/reject controls');
  }
  await checkpoint('01-invitation', [founder, member]);

  if (captureGif) {
    gifTimeline = await captureInvitationTimeline(member, founder);
  } else {
    await pointer(member, 'message-tip.accept');
    await openGuild(member);
  }
  await member.page.waitForFunction(() => {
    const guild = JSON.parse(window.xlqy_render()).window?.guild;
    return guild?.joined === true || guild?.last_command_result?.operation === 'DecideInvitation';
  }, null, { timeout });
  const memberDecision = await parseRender(member.page);
  if (memberDecision.window?.guild?.last_command_result?.operation === 'DecideInvitation'
    && memberDecision.window.guild.last_command_result.ok !== true) {
    throw new Error(`invitation decision rejected: ${JSON.stringify(memberDecision.window.guild.last_command_result)}`);
  }
  const bothOnline = {
    name: guildName,
    memberCount: 2,
    memberPresence: [
      { name: characterA, online: true },
      { name: characterB, online: true },
    ],
  };
  await waitForGuild(founder, bothOnline, 'founder did not observe both online members');
  await waitForGuild(member, bothOnline, 'member did not observe joined guild');
  await checkpoint('02-joined', [founder, member]);

  const noticeCount = (await parseRender(member.page)).window.guild.notices.length;
  await submitInput(member, 'guild.action.0', 'memberdeniednotice');
  await waitGuildResult(member, 'PublishNotice', false);
  if ((await parseRender(member.page)).window.guild.notices.length !== noticeCount) {
    throw new Error('denied member notice changed authoritative notices');
  }
  await pointer(member, 'guild.member.0');
  // Menpai.cpp caps 称号 at 8 source bytes (6ea4e1c9f), so the denied title fits.
  await submitInput(member, 'guild.action.3', 'NoTitle');
  await waitGuildResult(member, 'AssignTitle', false);
  await checkpoint('03-member-permission-negative', [founder, member]);

  await pointer(founder, 'guild.member.1');
  await submitInput(founder, 'guild.action.3', 'Guard');
  await waitGuildResult(founder, 'AssignTitle', true);
  await founder.page.waitForFunction((name) =>
    JSON.parse(window.xlqy_render()).window.guild.members
      .some((entry) => entry.name === name && entry.title === 'Guard'), characterB,
  { timeout });
  await checkpoint('04-founder-title-positive', [founder, member]);

  await pointer(founder, 'guild.notice.0');
  // 删除公告 calls DeleteGroupMessage directly, no popup (Menpai.cpp:88-91, 8ec6b0b56).
  await pointer(founder, 'guild.action.1');
  await waitGuildResult(founder, 'DeleteNotice', true);
  await founder.page.waitForFunction(() =>
    !JSON.parse(window.xlqy_render()).window.guild.notices
      .some((notice) => notice.text === 'guildpointernotice'), null, { timeout });
  await checkpoint('05-founder-delete-confirmed', [founder, member]);

  await member.context.close();
  member = null;
  await waitForGuild(founder, {
    name: guildName,
    memberPresence: [{ name: characterB, online: false }],
  }, 'disconnect did not reach founder UI');
  await checkpoint('06-member-offline', [founder]);

  memberReconnected = await openPlayer('member-reconnected', accountB, characterB);
  await openGuild(memberReconnected);
  await waitForGuild(founder, bothOnline, 'reconnect did not reach founder UI');
  await waitForGuild(memberReconnected, bothOnline, 'reconnected member did not recover guild UI');
  await checkpoint('07-reconnected', [founder, memberReconnected]);
} catch (error) {
  fatalError = error;
  errors.push(`harness: ${error.stack ?? error}`);
} finally {
  await memberReconnected?.context.close().catch(() => {});
  await member?.context.close().catch(() => {});
  await founder?.context.close().catch(() => {});
  await browser.close();
}

const assertions = {
  noHarnessFailure: fatalError == null,
  noBrowserErrors: errors.length === 0,
  invitationCaptured: checkpoints.some((entry) => entry.id === '01-invitation'),
  joinedCaptured: checkpoints.some((entry) => entry.id === '02-joined'),
  permissionNegativeCaptured: checkpoints.some((entry) => entry.id === '03-member-permission-negative'),
  founderPositiveActionsCaptured: checkpoints.some((entry) => entry.id === '04-founder-title-positive')
    && checkpoints.some((entry) => entry.id === '05-founder-delete-confirmed'),
  disconnectCaptured: checkpoints.some((entry) => entry.id === '06-member-offline'),
  reconnectCaptured: checkpoints.some((entry) => entry.id === '07-reconnected'),
  realPointerVisibleFlow: (() => {
    const targets = new Set(actions.flatMap((action) => action.pointerTarget ? [action.pointerTarget] : []));
    return [
      'hud.action.guild', 'guild.action.7', 'modal.input', 'modal.confirm',
      'guild.action.0', 'message-tip.accept', 'guild.member.0', 'guild.action.3',
      'guild.member.1', 'guild.notice.0', 'guild.action.1',
    ].every((target) => targets.has(target));
  })(),
  actualKeyboardInputCovered: actions.filter((action) => action.keyboardInput).length >= 4,
  setupCommandsExplicitlySeparated: actions.filter((action) => action.typedScenarioSetup).length === 2,
  everyCheckpointHasTypedUiState: checkpoints.every((entry) =>
    Object.values(entry.state).every((value) => value.ui && value.render?.window)),
  noTextOverflow: checkpoints.every((entry) =>
    Object.values(entry.state).every((value) => value.textOverflow.length === 0)),
  sourceMessageTipGeometry: (() => {
    const render = checkpoints.find((entry) => entry.id === '01-invitation')?.state.member?.render;
    const byId = new Map((render?.ui_trace?.nodes ?? []).map((node) => [node.id, node]));
    const rect = (id) => byId.get(id)?.rect;
    const isRect = (id, x, y, width, height) => {
      const value = rect(id);
      return value?.x === x && value.y === y && value.width === width && value.height === height;
    };
    return isRect('message-tip', 50400, 46300, 29600, 7600)
      && isRect('message-tip.prompt', 51900, 48600, 28000, 1400)
      && isRect('message-tip.accept', 63000, 50800, 7400, 2000)
      && isRect('message-tip.accept.glyph.0', 65500, 51200, 1200, 1200)
      && isRect('message-tip.accept.glyph.1', 66700, 51200, 1200, 1200)
      && isRect('message-tip.reject', 71400, 50800, 7400, 2000)
      && isRect('message-tip.reject.glyph.0', 73900, 51200, 1200, 1200)
      && isRect('message-tip.reject.glyph.1', 75100, 51200, 1200, 1200);
  })(),
  sourceGuildActionLabelGeometry: (() => {
    const render = checkpoints.find((entry) => entry.id === '02-joined')?.state.member?.render;
    const byId = new Map((render?.ui_trace?.nodes ?? []).map((node) => [node.id, node]));
    const isRect = (id, x, y, width, height) => {
      const value = byId.get(id)?.rect;
      return value?.x === x && value.y === y && value.width === width && value.height === height;
    };
    const labels = ['发布公告', '删除公告', '任命职位', '修改称号', '开除帮众', '退出帮派', '帮主传位', '交纳帮费'];
    return labels.every((label, buttonIndex) => {
      const column = buttonIndex % 4;
      const row = Math.floor(buttonIndex / 4);
      const buttonX = 175 + column * 113;
      const buttonY = 366 + row * 24;
      return isRect(`guild.action.${buttonIndex}`, buttonX * 100, buttonY * 100, 9800, 2000)
        && [...label].every((_, glyphIndex) => isRect(
          `guild.action.${buttonIndex}.glyph.${glyphIndex}`,
          (buttonX + 25 + glyphIndex * 12) * 100,
          (buttonY + 4) * 100,
          1200,
          1200,
        ));
    });
  })(),
  allGuildActionsInsideClip: (() => {
    const render = checkpoints.find((entry) => entry.id === '02-joined')?.state.member?.render;
    const actions = (render?.ui_trace?.nodes ?? [])
      .filter((node) => node.id.startsWith('guild.action.') && /^guild\.action\.\d+$/.test(node.id));
    return actions.length === 8 && actions.every((node) => {
      if (!node.rect || !node.clip_rect) return node.clip_rect == null;
      return node.rect.x >= node.clip_rect.x
        && node.rect.y >= node.clip_rect.y
        && node.rect.x + node.rect.width <= node.clip_rect.x + node.clip_rect.width
        && node.rect.y + node.rect.height <= node.clip_rect.y + node.clip_rect.height;
    });
  })(),
};
const passed = Object.values(assertions).every(Boolean);
const report = {
  schemaVersion: 1,
  generatedAt: new Date().toISOString(),
  passed,
  guildName,
  transport: 'binary FlatBuffers WebSocket',
  driver: 'real canvas pointer + keyboard; guild creation/invitation are explicit typed scenario setup',
  assertions,
  gifTimeline,
  errors,
  actions,
  checkpoints,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);

const cards = checkpoints.flatMap((entry) => Object.entries(entry.state).map(([label, value]) =>
  `<article><h2>${entry.id} · ${label}</h2><img src="${value.screenshot}" alt="${entry.id} ${label}"><pre>${JSON.stringify(value.render.window.guild, null, 2)}</pre></article>`)).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>帮派双浏览器 E2E</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.summary{color:${passed ? '#3fb950' : '#f85149'}}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}article,.timeline{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px;margin-bottom:16px}img{width:100%;height:auto;background:#000}pre{white-space:pre-wrap;overflow-wrap:anywhere}a{color:#58a6ff}</style></head><body><h1>帮派双浏览器 FlatBuffers E2E</h1><p class="summary">${passed ? 'PASS' : 'FAIL'} · 两个独立浏览器上下文 · 真实鼠标/键盘 · 捐献、公告、邀请接受、权限正反、离线重连</p>${gifTimeline ? `<section class="timeline"><h2>邀请 → 接受 · 20ms Debug-lock GIF</h2><p>${gifTimeline.frameCount} 帧 · 50 FPS · 服务端与两个客户端统一推进逻辑时钟</p><img src="invitation-timeline.gif" alt="帮派邀请接受 20ms tick GIF"><p><a href="invitation-timeline.json">逐 tick typed 状态</a></p></section>` : ''}<main>${cards}</main></body></html>`);

console.log(JSON.stringify({ passed, assertions, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
