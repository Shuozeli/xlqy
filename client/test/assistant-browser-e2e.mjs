import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from './scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { createClock } from './scenario-review/clock.mjs';
import { renderedFrames } from './scenario-review/browser.mjs';
import {
  activityProfileMatches,
  activityToggleIndexes,
  assertSourceSkillSlots,
} from './assistant-recovery/contract.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const account = process.env.XLQY_ACCOUNT;
const password = process.env.XLQY_PASSWORD;
const character = process.env.XLQY_CHARACTER;
const cdpUrl = process.env.XLQY_CDP_URL;
if (![reviewUrl, wsUrl, serverBase, account, password, character, cdpUrl].every(Boolean)) {
  throw new Error('assistant browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/assistant-browser-e2e/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const browser = await chromium.connectOverCDP(cdpUrl);
const errors = [];
const actions = [];
const checkpoints = [];
const mediaTraffic = [];
let context;
let page;
let clock;
let cdp;

function playerUrl() {
  const url = new URL(reviewUrl);
  url.searchParams.set('account', account);
  url.searchParams.set('password', password);
  url.searchParams.set('char', character);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', wsUrl);
  url.searchParams.set('server-http-base', serverBase);
  return url.toString();
}

async function openPlayer() {
  context = await browser.newContext({ viewport: { width: 800, height: 600 }, deviceScaleFactor: 1 });
  page = await context.newPage();
  cdp = await context.newCDPSession(page);
  page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
      errors.push(`console: ${message.text()}`);
    }
  });
  page.on('response', (response) => {
    const request = response.request();
    if (request.resourceType() === 'media' || /\.wav(?:$|\?)/i.test(response.url())) {
      mediaTraffic.push({
        event: 'response',
        url: response.url(),
        status: response.status(),
        contentType: response.headers()['content-type'] ?? '',
      });
    }
  });
  page.on('requestfailed', (request) => {
    if (request.resourceType() === 'media' || /\.wav(?:$|\?)/i.test(request.url())) {
      mediaTraffic.push({
        event: 'requestfailed',
        url: request.url(),
        resourceType: request.resourceType(),
        failure: request.failure()?.errorText ?? '',
      });
    }
  });
  await page.goto(playerUrl(), { waitUntil: 'domcontentloaded', timeout });
  await page.waitForFunction((name) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true
        && value.hud?.name === name
        && value.frame_rendered === true
        && value.map?.cells_drawn > 0
        && value.sprites_ready > 0
        && value.assistant_status_ui?.synchronized === true
        && value.assistant_config_ui?.initialized === true;
    } catch { return false; }
  }, character, { timeout });
  await waitForActorAssets(page, { timeout, label: 'assistant E2E actor asset gate' });
  await page.evaluate(() => window.xlqy_debug?.(true));
  clock = createClock(page, serverBase);
  await clock.pause();
}

const render = () => page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = () => page.evaluate(() => JSON.parse(window.xlqy_ui_state()));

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
  if (!bounds) throw new Error('assistant game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  return {
    canvas,
    center,
    position: {
      x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
      y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
    },
  };
}

async function pointer(id, command) {
  const target = await semanticPosition(id);
  await target.canvas.hover({ position: target.position });
  await renderedFrames(page);
  await target.canvas.click({ position: target.position, delay: 50 });
  await renderedFrames(page);
  actions.push({ driver: 'real-pointer', command, pointerTarget: id, logicalCenter: target.center });
}

async function pressText(value) {
  for (const character of value) {
    if (character === '\n' || /^[\x20-\x7e]$/.test(character)) {
      await page.keyboard.press(character === '\n' ? 'Enter' : character, { delay: 10 });
      continue;
    }
    // Playwright rejects an arbitrary Unicode scalar as a named key. Pwright
    // deliberately sends this CDP keyDown/text + keyUp pair so winit canvas
    // listeners receive a logical key rather than an Input.insertText event.
    await cdp.send('Input.dispatchKeyEvent', {
      type: 'keyDown', key: character, code: '', text: character, unmodifiedText: character,
    });
    await new Promise((done) => setTimeout(done, 10));
    await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key: character, code: '' });
  }
}

async function replaceText(id, value, command) {
  await pointer(id, command);
  await page.keyboard.press('Meta+A');
  await page.keyboard.press('Backspace');
  // Pwright's canvas-safe `type` command sends one real key press per scalar;
  // Playwright's `keyboard.type` falls back to Input.insertText for CJK, which
  // bypasses winit's canvas key listener. Mirror the Pwright transport here.
  await pressText(value);
  await renderedFrames(page);
  actions.push({
    driver: 'real-keyboard',
    command,
    keyboardInput: value,
    inputMethod: 'pwright-key-press',
    inputTarget: id,
  });
}

async function ui(command) {
  if (command === 'open:Assistant') return pointer('hud.assistant-toggle', command);
  if (command === 'close:Assistant') return pointer('assistant.close', command);
  if (command.startsWith('assistanttab:')) {
    const titles = {
      basic: '基本设置', skills: '技能助手', items: '物品助手', protection: '保护助手',
      chat: '聊天助手', tasks: '任务助手', filters: '过滤助手', statistics: '助手统计',
    };
    return pointer(`assistant.tab.${titles[command.slice('assistanttab:'.length)]}`, command);
  }
  let match = command.match(/^assistant-activity:(\d+):(toggle|filter)$/);
  if (match) return pointer(`assistant.activity.${match[1]}.${match[2]}`, command);
  match = command.match(/^assistant-source-filter:(\d+):enabled$/);
  if (match) return pointer(`assistant.filters.${match[1]}.enabled`, command);
  match = command.match(/^assistant-source-filter:(\d+):lines:(.*)$/s);
  if (match) {
    const kind = Number.parseInt(match[1], 10);
    await replaceText(`assistant.filters.${kind}.lines`, match[2], command);
    await page.waitForFunction(({ activityKind, expected }) => {
      const names = ['pickup', 'skin', 'gather', 'mine', 'combat'];
      const activities = JSON.parse(window.xlqy_render()).assistant_config_ui?.draft_activities ?? [];
      const activity = activities.find((entry) => entry.kind === names[activityKind]);
      return activity?.include_exact_names?.join('\n') === expected;
    }, { activityKind: kind, expected: match[2] }, { timeout });
    return;
  }
  match = command.match(/^assistant-skill:(attack|buff):(\d+):(open|toggle|interval-open)$/);
  if (match) {
    const operation = match[3] === 'open' ? 'select'
      : match[3] === 'interval-open' ? 'interval.choices' : 'toggle';
    const target = `assistant.skill.${match[1]}.${match[2]}.${operation}`;
    await pointer(target, command);
    const expectedPrefix = match[3] === 'open'
      ? `assistant.skill.${match[1]}.${match[2]}.choice.`
      : match[3] === 'interval-open'
        ? `assistant.skill.${match[1]}.${match[2]}.interval.choice.` : null;
    if (expectedPrefix) {
      await page.waitForFunction((prefix) =>
        (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
          .some((entry) => entry.id.startsWith(prefix) && entry.visible && entry.rect),
      expectedPrefix, { timeout });
    }
    return;
  }
  match = command.match(/^assistant-skill:(attack|buff):(\d+):select:(\d+)$/);
  if (match) {
    const quickSlot = Number.parseInt(match[3], 10);
    await pointer(`assistant.skill.${match[1]}.${match[2]}.choice.${quickSlot}`, command);
    const support = match[1] === 'buff';
    const index = Number.parseInt(match[2], 10);
    await page.waitForFunction(({ support, index, quickSlot: expected }) => {
      const config = JSON.parse(window.xlqy_render()).assistant_config_ui;
      const slots = support ? config?.draft_support_skills : config?.draft_attack_skills;
      return slots?.[index]?.quick_slot === expected && slots?.[index]?.skill_id === '';
    }, { support, index, quickSlot }, { timeout });
    return;
  }
  match = command.match(/^assistant-skill:(attack|buff):(\d+):interval-select:(\d+)$/);
  if (match) {
    const support = match[1] === 'buff';
    const index = Number.parseInt(match[2], 10);
    const choice = Number.parseInt(match[3], 10);
    const expectedInterval = support
      ? index === 3 ? (choice + 1) * 10_000 : (choice + 1) * 100_000
      : (choice + 1) * 1000;
    await pointer(`assistant.skill.${match[1]}.${index}.interval.choice.${choice}`, command);
    await page.waitForFunction(({ support: supportSlot, index: slotIndex, expected }) => {
      const config = JSON.parse(window.xlqy_render()).assistant_config_ui;
      const slots = supportSlot ? config?.draft_support_skills : config?.draft_attack_skills;
      return slots?.[slotIndex]?.min_interval_ms === expected;
    }, { support, index, expected: expectedInterval }, { timeout });
    return;
  }
  if (command === 'assistant-statistics:refresh') {
    return pointer('assistant.statistics.refresh', command);
  }
  match = command.match(/^assistant-action:(save|reload|start|stop)$/);
  if (match) return pointer(`assistant.${match[1]}`, command);
  throw new Error(`assistant command has no real UI mapping: ${command}`);
}

async function consoleCommand(command) {
  actions.push({ driver: 'typed-negative-or-world-command', command });
  await page.evaluate((value) => window.xlqy_cmd(value), command);
  await renderedFrames(page);
}

async function waitUntil(label, predicate, maxMs = timeout) {
  const deadline = Date.now() + maxMs;
  let last;
  while (Date.now() < deadline) {
    last = await render();
    if (predicate(last)) return last;
    await new Promise((done) => setTimeout(done, 40));
    await renderedFrames(page);
  }
  throw new Error(`${label} timed out: ${JSON.stringify(last?.assistant_status_ui ?? last?.assistant_config_ui)}`);
}

function overflow(value) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}

async function checkpoint(id) {
  await renderedFrames(page);
  const screenshot = `${id}.png`;
  await page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
  const value = await render();
  checkpoints.push({
    id,
    screenshot,
    status: value.assistant_status_ui,
    config: value.assistant_config_ui,
    uiState: await uiState(),
    semanticIds: (value.semantic_ids ?? []).filter((entry) => entry.startsWith('assistant.')),
    player: value.player,
    entities: value.entities ?? [],
    inventoryState: value.inventory_state,
    skillPresentationEvents: value.skill_presentation_events ?? [],
    effects: value.effects ?? [],
    overflow: overflow(value),
  });
}

const activity = (config, kind, source = 'draft') =>
  config?.[`${source}_activities`]?.find((entry) => entry.kind === kind);

let fatal = null;
try {
  await openPlayer();
  await ui('open:Assistant');
  await checkpoint('00-initial-server-snapshot');

  // Every source/re-designed tab uses the same UiEvent emitted by egui.
  for (const tab of ['basic', 'skills', 'items', 'protection', 'chat', 'tasks', 'filters', 'statistics']) {
    await ui(`assistanttab:${tab}`);
    const state = await uiState();
    if (state.assistant.selected_tab.length === 0) throw new Error(`assistant tab ${tab} did not project`);
  }
  await ui('assistanttab:basic');

  // Activities are independent. Exercise every source checkbox, then drive
  // the desired profile from the resulting server-owned draft instead of
  // assuming a particular initial default.
  let value = await render();
  for (let index = 0; index < value.assistant_config_ui.draft_activities.length; index += 1) {
    await ui(`assistant-activity:${index}:toggle`);
  }
  value = await render();
  for (const index of activityToggleIndexes(
    value.assistant_config_ui?.draft_activities,
    ['pickup', 'skin', 'gather', 'combat'],
  )) {
    await ui(`assistant-activity:${index}:toggle`);
  }
  value = await render();
  const activities = value.assistant_config_ui.draft_activities;
  if (!activityProfileMatches(activities, ['pickup', 'skin', 'gather', 'combat'])) {
    throw new Error(`assistant activities are not independent: ${JSON.stringify(activities)}`);
  }

  // The source filter page has exactly four independent GroupBox + Memo
  // groups. Skinning deliberately has no source name-filter group.
  await ui('assistanttab:filters');
  for (const [kind, lines] of [
    [0, '铜钱\n红升散'],
    [4, '花蝴蝶'],
    [2, '药草'],
    [3, '铁矿'],
  ]) {
    value = await render();
    const current = value.assistant_config_ui?.draft_activities?.find((entry) => entry.kind_code === kind
      || entry.kind === ['pickup', 'skin', 'gather', 'mine', 'combat'][kind]);
    if (current?.name_filter_enabled !== true) {
      await ui(`assistant-source-filter:${kind}:enabled`);
    }
    if (kind === 0) {
      // A plain Latin key path distinguishes pointer/focus failures from the
      // non-ASCII path before the source-name assertion below.
      await ui('assistant-source-filter:0:lines:keyboardprobe');
    }
    await ui(`assistant-source-filter:${kind}:lines:${lines}`);
  }
  value = await render();
  for (const [kind, expected] of [[0, ['铜钱', '红升散']], [4, ['花蝴蝶']], [2, ['药草']], [3, ['铁矿']]]) {
    const current = value.assistant_config_ui?.draft_activities?.find((entry) => entry.kind_code === kind
      || entry.kind === ['pickup', 'skin', 'gather', 'mine', 'combat'][kind]);
    if (current?.name_filter_enabled !== true
      || JSON.stringify(current.include_exact_names) !== JSON.stringify(expected)) {
      throw new Error(`source filter ${kind} did not preserve its memo: ${JSON.stringify(current)}`);
    }
  }
  await checkpoint('01-source-filter-groups');

  // Exercise every one of the original 6+4 F1-F10 selectors, enable boxes and
  // interval dropdowns. The first attack row stays on F1 so the following
  // server-driven combat proof must release the fixture's F1 skill.
  await ui('assistanttab:skills');
  for (const group of ['attack', 'buff']) {
    for (let index = 0; index < (group === 'attack' ? 6 : 4); index += 1) {
      const quickSlot = group === 'attack' ? index : index + 6;
      await ui(`assistant-skill:${group}:${index}:open`);
      await ui(`assistant-skill:${group}:${index}:select:${quickSlot}`);
      const listKey = group === 'attack' ? 'draft_attack_skills' : 'draft_support_skills';
      const slotBeforeToggle = (await render()).assistant_config_ui[listKey][index];
      await ui(`assistant-skill:${group}:${index}:toggle`);
      const disabledSlot = (await render()).assistant_config_ui[listKey][index];
      if (!disabledSlot.disabled || disabledSlot.quick_slot !== slotBeforeToggle.quick_slot
        || disabledSlot.skill_id !== ''
        || disabledSlot.min_interval_ms !== slotBeforeToggle.min_interval_ms) {
        throw new Error(`disabling ${group} slot ${index} lost its source quick-slot configuration`);
      }
      await ui(`assistant-skill:${group}:${index}:toggle`);
      if ((await render()).assistant_config_ui[listKey][index].disabled) {
        throw new Error(`re-enabling ${group} slot ${index} failed`);
      }
      await ui(`assistant-skill:${group}:${index}:interval-open`);
      await ui(`assistant-skill:${group}:${index}:interval-select:${index}`);
      const expectedInterval = group === 'attack'
        ? (index + 1) * 1000
        : index === 3 ? 40_000 : (index + 1) * 100_000;
      const configured = (await render()).assistant_config_ui[listKey][index];
      if (configured.quick_slot !== quickSlot || configured.skill_id !== ''
        || configured.min_interval_ms !== expectedInterval || configured.disabled) {
        throw new Error(`source ${group} slot ${index} did not retain F-key, interval and enabled state`);
      }
    }
  }
  await checkpoint('02-all-skill-controls');

  await ui('assistant-action:save');
  value = await waitUntil('accepted configuration broadcast', (current) =>
    current.assistant_config_ui?.server_revision === 1
      && current.assistant_config_ui?.dirty === false
      && current.assistant_config_ui?.saving === false);
  assertSourceSkillSlots(value.assistant_config_ui);
  await checkpoint('03-config-saved-server-authoritative');
  if ((await uiState()).open.includes('Assistant')) {
    throw new Error('successful source Apply did not close the assistant window');
  }
  await ui('open:Assistant');

  // A deliberately stale typed frame is the negative protocol oracle. It is
  // not presented as a UI button; only the resulting conflict replaces the
  // source Apply button with a visible Reload control.
  await consoleCommand('assistantconfigstale');
  await waitUntil('stale configuration rejection', (current) =>
    current.assistant_config_ui?.conflict === true
      && current.assistant_status_ui?.last_control_kind === 1);
  await checkpoint('04-stale-config-rejected');
  await ui('assistant-action:reload');
  await waitUntil('conflict reload', (current) =>
    current.assistant_config_ui?.conflict === false
      && current.assistant_config_ui?.dirty === false);

  // Start through the actual egui adapter, advance the controlled server and
  // client clocks together, and require target selection, server Motion and
  // the normal typed skill-presentation pipeline. Motion alone is not proof
  // that the server-driven combat executor can actually release a skill.
  await ui('assistant-action:start');
  await waitUntil('assistant start accepted', (current) => current.assistant_status_ui?.running === true);
  let observedTarget = false;
  let observedMotion = false;
  let observedSkillPresentation = false;
  let observedAuthoritativeCorpse = false;
  for (let elapsed = 0; elapsed < 20_000
    && !(observedTarget && observedMotion && observedSkillPresentation && observedAuthoritativeCorpse); elapsed += 100) {
    await clock.advance(100);
    value = await render();
    observedTarget ||= value.assistant_status_ui?.target_name === '花蝴蝶';
    observedMotion ||= value.player?.server_motion?.source === 'assistant';
    observedSkillPresentation ||= (value.skill_presentation_events ?? []).some((event) =>
      event.skill_id === '道家/符术/001' && ['preparing', 'released'].includes(event.kind));
    observedAuthoritativeCorpse ||= (value.entities ?? []).some((entity) =>
      entity.name === '花蝴蝶' && entity.kind === 'corpse' && entity.hp === 0);
  }
  if (!observedTarget || !observedMotion || !observedSkillPresentation || !observedAuthoritativeCorpse) {
    throw new Error(`assistant executor did not complete target/motion/skill/corpse pipeline: target=${observedTarget} motion=${observedMotion} skill=${observedSkillPresentation} corpse=${observedAuthoritativeCorpse}`);
  }
  // Source counters update their memo on the explicit Refresh button (or the
  // minute timer), not every combat callback. Prove the kill through that real
  // UI path after independently observing the authoritative corpse.
  await ui('assistanttab:statistics');
  await ui('assistant-statistics:refresh');
  await waitUntil('assistant statistics refresh after kill', (current) =>
    (current.assistant_status_ui?.statistics?.kills ?? 0) >= 1
      && (current.assistant_status_ui?.statistics?.named_kills ?? [])
        .some((entry) => entry.name === '花蝴蝶' && entry.amount >= 1));
  await checkpoint('05-running-filtered-target-motion-and-skill');

  await consoleCommand('assistantstartserver');
  await waitUntil('already-running rejection', (current) =>
    current.assistant_status_ui?.last_control_kind === 2
      && current.assistant_status_ui?.last_control_reason === 'already-running');
  await checkpoint('06-duplicate-start-rejected');

  await ui('assistant-action:stop');
  await waitUntil('user stop', (current) =>
    current.assistant_status_ui?.phase === 'idle'
      && current.assistant_status_ui?.stop_reason === 'user_requested');
  await checkpoint('07-user-stop');

  // Prove a non-combat activity through the same server-owned run. Switch to
  // gather-only, use the exact visible source name, and require an
  // authoritative inventory change after the five-second source preparation.
  // This is deliberately separate from combat so the fixed activity ladder
  // cannot make either proof accidentally pass through the other activity.
  await ui('assistanttab:basic');
  await ui('assistant-activity:0:toggle');
  await ui('assistant-activity:1:toggle');
  await ui('assistant-activity:4:toggle');
  await ui('assistanttab:filters');
  await ui('assistant-source-filter:2:lines:初级药草');
  await ui('assistant-action:save');
  await waitUntil('gather-only configuration broadcast', (current) =>
    current.assistant_config_ui?.server_revision === 2
      && current.assistant_config_ui?.dirty === false);
  if ((await uiState()).open.includes('Assistant')) {
    throw new Error('successful gather-only Apply did not close the assistant window');
  }
  await ui('open:Assistant');
  value = await render();
  const bagBeforeGather = JSON.stringify(value.inventory_state?.bag ?? []);
  await ui('assistant-action:start');
  await waitUntil('gather assistant start', (current) => current.assistant_status_ui?.running === true);
  let observedGatherTarget = false;
  let observedGatherReward = false;
  for (let elapsed = 0; elapsed < 40_000
    && !(observedGatherTarget && observedGatherReward); elapsed += 100) {
    await clock.advance(100);
    value = await render();
    observedGatherTarget ||= value.assistant_status_ui?.target_name === '初级药草';
    observedGatherReward ||= JSON.stringify(value.inventory_state?.bag ?? []) !== bagBeforeGather;
  }
  if (!observedGatherTarget || !observedGatherReward) {
    const herb = (value.entities ?? []).find((entity) => entity.name === '初级药草');
    throw new Error(`assistant gather lifecycle incomplete: ${JSON.stringify({
      target: observedGatherTarget,
      reward: observedGatherReward,
      status: value.assistant_status_ui,
      player: value.player,
      herb,
      inventory: value.inventory_state,
    })}`);
  }
  await checkpoint('07a-gather-target-and-inventory-reward');
  await ui('assistant-action:stop');
  await waitUntil('gather stop', (current) =>
    current.assistant_status_ui?.phase === 'idle'
      && current.assistant_status_ui?.stop_reason === 'user_requested');

  // Restore the comprehensive saved profile before the manual-override and
  // restart checks. Recovery must prove the complete independent activity
  // matrix, not the temporary gather-only test profile.
  await ui('assistanttab:basic');
  await ui('assistant-activity:0:toggle');
  await ui('assistant-activity:1:toggle');
  await ui('assistant-activity:4:toggle');
  await ui('assistanttab:filters');
  await ui('assistant-source-filter:2:lines:药草');
  await ui('assistant-action:save');
  await waitUntil('comprehensive configuration restored', (current) =>
    current.assistant_config_ui?.server_revision === 3
      && current.assistant_config_ui?.dirty === false);
  if ((await uiState()).open.includes('Assistant')) {
    throw new Error('successful comprehensive Apply did not close the assistant window');
  }
  await ui('open:Assistant');

  await ui('assistant-action:start');
  await waitUntil('second assistant start', (current) => current.assistant_status_ui?.running === true);
  await clock.advance(200);
  await consoleCommand('walk 7300 5488');
  await waitUntil('manual override', (current) =>
    current.assistant_status_ui?.phase === 'idle'
      && current.assistant_status_ui?.stop_reason === 'manual_override');
  await ui('assistanttab:statistics');
  await checkpoint('08-manual-override-and-statistics');

  await ui('close:Assistant');
  value = await render();
  if (value.window?.open?.includes('Assistant')) throw new Error('assistant close button contract did not close the surface');
  await checkpoint('09-closed');

  // Reattach a fresh renderer to the same character. The server-owned config,
  // not the first browser's editor, must reconstruct the complete state.
  await clock.resume();
  await context.close();
  await openPlayer();
  await ui('open:Assistant');
  value = await render();
  if (value.assistant_config_ui.server_revision !== 3
    || activity(value.assistant_config_ui, 'combat', 'saved')?.include_exact_names?.[0] !== '花蝴蝶') {
    throw new Error(`reconnected renderer did not recover assistant config: ${JSON.stringify(value.assistant_config_ui)}`);
  }
  assertSourceSkillSlots(value.assistant_config_ui);
  await checkpoint('10-browser-reconnect-recovered-config');
} catch (error) {
  fatal = error;
  errors.push(`harness: ${error.stack ?? error}`);
  if (page) {
    await checkpoint('failure-diagnostic').catch((checkpointError) =>
      errors.push(`failure checkpoint: ${checkpointError.stack ?? checkpointError}`));
  }
} finally {
  if (clock) await clock.resume().catch((error) => errors.push(`clock resume: ${error}`));
  if (context) await context.close().catch(() => {});
  await browser.close();
}

const semanticIds = new Set(checkpoints.flatMap((checkpointValue) => checkpointValue.semanticIds));
const assertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  visibleControlsUseRealPointer: actions.filter((action) => action.driver === 'real-pointer').length >= 75
    && !actions.some((action) => action.driver === 'semantic-ui'),
  actualKeyboardInputCovered: actions.filter((action) => action.driver === 'real-keyboard').length >= 3,
  chineseCanvasKeyboardInputExplicit: actions.some((action) => action.driver === 'real-keyboard'
    && action.inputMethod === 'pwright-key-press'
    && /[^\u0000-\u007f]/.test(action.keyboardInput ?? '')),
  allEightTabsCovered: ['基本设置', '技能助手', '物品助手', '保护助手', '聊天助手', '任务助手', '过滤助手', '助手统计']
    .every((title) => actions.some((action) => action.command === `assistanttab:${({
      基本设置: 'basic', 技能助手: 'skills', 物品助手: 'items', 保护助手: 'protection',
      聊天助手: 'chat', 任务助手: 'tasks', 过滤助手: 'filters', 助手统计: 'statistics',
    })[title]}`)),
  allFiveIndependentActivitiesCovered: Array.from({ length: 5 }, (_, kind) => kind)
    .every((kind) => actions.some((action) => action.command === `assistant-activity:${kind}:toggle`)),
  sourceFourFilterGroupsCovered: [0, 4, 2, 3].every((kind) =>
    actions.some((action) => action.command === `assistant-source-filter:${kind}:enabled`)
      && actions.some((action) => action.command.startsWith(`assistant-source-filter:${kind}:lines:`))),
  everySixByFourSkillControlCovered: ['attack', 'buff'].every((group) =>
    Array.from({ length: group === 'attack' ? 6 : 4 }, (_, index) => index).every((index) =>
      ['open', 'interval-open', 'toggle'].every((operation) =>
        actions.some((action) => action.command === `assistant-skill:${group}:${index}:${operation}`))
      && actions.some((action) => action.command.startsWith(`assistant-skill:${group}:${index}:select:`))
      && actions.some((action) => action.command.startsWith(`assistant-skill:${group}:${index}:interval-select:`)))),
  configAcceptedAndRecovered: checkpoints.some((entry) => entry.id === '03-config-saved-server-authoritative')
    && checkpoints.some((entry) => entry.id === '10-browser-reconnect-recovered-config'),
  staleConfigRejected: checkpoints.some((entry) => entry.id === '04-stale-config-rejected'),
  filteredExecutorCombatLifecycleCovered: checkpoints.some((entry) =>
    entry.id === '05-running-filtered-target-motion-and-skill'
      && entry.status?.statistics?.kills >= 1
      && entry.skillPresentationEvents.some((event) => event.kind === 'released')),
  duplicateStartRejected: checkpoints.some((entry) => entry.id === '06-duplicate-start-rejected'),
  userStopCovered: checkpoints.some((entry) => entry.id === '07-user-stop'),
  gatherTargetAndRewardCovered: checkpoints.some((entry) =>
    entry.id === '07a-gather-target-and-inventory-reward'
      && entry.status?.target_name === '初级药草'),
  manualOverrideCovered: checkpoints.some((entry) => entry.id === '08-manual-override-and-statistics'),
  closeCovered: checkpoints.some((entry) => entry.id === '09-closed'),
  actualEguiSemanticTreeObserved: semanticIds.has('assistant.save')
    && semanticIds.has('assistant.reload')
    && semanticIds.has('assistant.start')
    && semanticIds.has('assistant.stop')
    && semanticIds.has('assistant.filters.0.lines')
    && semanticIds.has('assistant.filters.4.lines')
    && semanticIds.has('assistant.filters.2.lines')
    && semanticIds.has('assistant.filters.3.lines')
    && semanticIds.has('assistant.skill.attack.0.select'),
  noTextOverflow: checkpoints.every((entry) => entry.overflow.length === 0),
};
const passed = Object.values(assertions).every(Boolean);
const report = {
  schemaVersion: 1,
  generatedAt: new Date().toISOString(),
  passed,
  assertions,
  errors,
  mediaTraffic,
  actions,
  checkpoints,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const escapeHtml = (input) => String(input).replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const cards = checkpoints.map((entry) => `<article><h2>${escapeHtml(entry.id)}</h2><img src="${entry.screenshot}" width="800" height="600"><details><summary>查看 status / config typed JSON</summary><pre>${escapeHtml(JSON.stringify({ status: entry.status, config: entry.config }, null, 2))}</pre></details></article>`).join('\n');
const checks = Object.entries(assertions).map(([name, ok]) => `<li class="${ok ? 'pass' : 'fail'}">${ok ? '✓' : '✗'} ${escapeHtml(name)}</li>`).join('');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>XLQY 仙侣助手生产 E2E</title><style>body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui}.pass{color:#3fb950}.fail{color:#f85149}article{margin:20px 0;padding:16px;background:#161b22;border:1px solid #30363d}img{display:block;max-width:800px;width:100%;image-rendering:pixelated}details{margin-top:12px;padding-top:10px;border-top:1px solid #30363d}summary{cursor:pointer}pre{overflow:auto;max-height:360px}</style></head><body><h1>仙侣助手 · egui / FlatBuffers / Server-driven E2E</h1><details><summary>查看检查结果</summary><ul>${checks}</ul></details>${cards}</body></html>`);
if (!passed) process.exitCode = 1;
