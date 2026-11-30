import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const account = process.env.XLQY_ACCOUNT;
const password = process.env.XLQY_PASSWORD;
const character = process.env.XLQY_CHARACTER;
if (![reviewUrl, wsUrl, serverBase, account, password, character].every(Boolean)) {
  throw new Error('skill browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT
  ?? 'artifacts/hud/skill/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const browser = await chromium.launch({
  headless: true,
  executablePath: process.env.XLQY_CHROMIUM_PATH || undefined,
  args: ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
});
const errors = [];
const actions = [];
const checkpoints = [];
let active = null;

function playerUrl(selectedCharacter = character) {
  const url = new URL(reviewUrl);
  url.searchParams.set('account', account);
  url.searchParams.set('password', password);
  url.searchParams.set('char', selectedCharacter);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', wsUrl);
  url.searchParams.set('server-http-base', serverBase);
  return url.toString();
}

async function openPlayer(label, selectedCharacter = character) {
  const context = await browser.newContext({ viewport: { width: 800, height: 600 }, deviceScaleFactor: 1 });
  const page = await context.newPage();
  page.on('pageerror', (error) => errors.push(`${label}: ${error}`));
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
      errors.push(`${label}: ${message.text()}`);
    }
  });
  await page.goto(playerUrl(selectedCharacter), { waitUntil: 'domcontentloaded', timeout });
  await page.waitForFunction((name) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true && value.hud?.name === name
        && value.frame_rendered === true && value.map?.cells_drawn > 0
        && value.player?.sprite_drawn === true;
    } catch { return false; }
  }, selectedCharacter, { timeout });
  await waitForActorAssets(page, { timeout, label: `${label} skill E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  active = { context, page, label };
}

const render = () => active.page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = () => active.page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
const frames = () => active.page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));
async function pointerSemantic(id, action = 'click') {
  const logicalCenter = await active.page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [
      (node.rect.x + node.rect.width / 2) / 100,
      (node.rect.y + node.rect.height / 2) / 100,
    ];
  }, id);
  const canvas = active.page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('game canvas has no pointer bounds');
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  const position = {
    x: (bounds.width - 800 * scale) / 2 + logicalCenter[0] * scale,
    y: (bounds.height - 600 * scale) / 2 + logicalCenter[1] * scale,
  };
  await canvas.hover({ position });
  await frames();
  if (action !== 'hover') {
    await canvas.click({ position, button: action === 'right-click' ? 'right' : 'left', delay: 50 });
    await frames();
  }
  const value = await render();
  actions.push({
    session: active.label, pointerTarget: id, action, logicalCenter,
    tooltip: (value.ui_trace?.nodes ?? [])
      .filter((node) => node.id.startsWith('skills.tooltip.line.'))
      .map((node) => node.components?.text_value).filter(Boolean),
  });
}
async function waitTooltip(name, expected, absent = []) {
  await active.page.waitForFunction(({ name: expectedName, expectedLines, absentLines }) => {
    const nodes = JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [];
    const lines = nodes.filter((node) => node.id.startsWith('skills.tooltip.line.'))
      .map((node) => node.components?.text_value).filter(Boolean);
    return nodes.some((node) => node.id === 'skills.tooltip')
      && lines.includes(expectedName)
      && expectedLines.every((line) => lines.includes(line))
      && absentLines.every((line) => !lines.includes(line));
  }, { name: name, expectedLines: expected, absentLines: absent }, { timeout });
}
async function ui(command) {
  actions.push({ session: active.label, command });
  await active.page.evaluate((value) => window.xlqy_ui(value), command);
  await frames();
}
async function waitSkill(predicate, argument = null) {
  await active.page.waitForFunction(({ source, expected }) => {
    try {
      const value = JSON.parse(window.xlqy_render()).window?.skill;
      return value != null && Function('skill', 'expected', `return (${source})`)(value, expected);
    } catch { return false; }
  }, { source: predicate, expected: argument }, { timeout });
}
async function waitPresentation(predicate, argument = null) {
  await active.page.waitForFunction(({ source, expected }) => {
    try {
      const events = JSON.parse(window.xlqy_render()).skill_presentation_events ?? [];
      return Function('events', 'expected', `return (${source})`)(events, expected);
    } catch { return false; }
  }, { source: predicate, expected: argument }, { timeout });
}
async function waitQuickSkill(slot, skillId) {
  await active.page.waitForFunction(({ slot: expectedSlot, skillId: expectedSkill }) => {
    try {
      return JSON.parse(window.xlqy_render()).hud?.quick_skill_ids?.[expectedSlot]
        === expectedSkill;
    } catch { return false; }
  }, { slot, skillId }, { timeout });
}
async function postClock(path) {
  const response = await fetch(`${serverBase}${path}`, { method: 'POST' });
  if (response.status !== 204) throw new Error(`clock ${path} returned ${response.status}`);
}
function overflow(value) {
  return (value.ui_trace?.nodes ?? []).filter((node) => {
    const size = node.components?.text_layout_size;
    return node.visible && node.components?.text_present && node.rect && size
      && (size[0] > node.rect.width || size[1] > node.rect.height);
  }).map((node) => node.id);
}
async function checkpoint(id, title) {
  await frames();
  const value = await render();
  const screenshot = `${id}.png`;
  await active.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
  checkpoints.push({
    id,
    title,
    session: active.label,
    screenshot,
    skill: value.window?.skill ?? null,
    presentations: value.skill_presentation_events ?? [],
    statusEffects: value.status_effects?.effects ?? [],
    semanticIds: (value.semantic_ids ?? []).filter((entry) =>
      entry.startsWith('skills.') || entry.startsWith('cursor.')
        || entry.startsWith('hud.quick-skill.') || entry === 'window.Skill.close'),
    tooltip: (value.ui_trace?.nodes ?? [])
      .filter((node) => node.id.startsWith('skills.tooltip.line.'))
      .map((node) => node.components?.text_value).filter(Boolean),
    overflow: overflow(value),
  });
}

const upgradeSkill = '道家/剑术/001';
const selfBuffSkill = '道家/剑术/003';
const maxSkill = '道家/剑术/005';
const unlearnedSkill = '道家/剑术/004';
let fatal = null;
try {
  for (const preview of [
    {
      character: '技能释', profession: '释家', tabs: ['武道', '禅宗', '密宗', '生活'],
      skill: '释家/武道/001', checkpoint: '00-buddhist-wudao', title: '释家：武道已学与未学技能并存',
    },
    {
      character: '技能儒', profession: '儒家', tabs: ['火系', '电系', '冰系', '生活'],
      skill: '儒家/火系/015', checkpoint: '00-scholar-fire',
      title: '儒家：传功已学的0级高阶技能', pointFromZero: true,
    },
  ]) {
    await openPlayer(`${preview.profession}-preview`, preview.character);
    await pointerSemantic('hud.action.skill');
    await waitSkill('skill.profession === expected.profession && JSON.stringify(skill.tabs) === JSON.stringify(expected.tabs) && skill.skills.some((row) => row.skill_id === expected.skill && row.learned)', preview);
    await pointerSemantic(`skills.icon.${preview.skill}`, 'hover');
    await checkpoint(preview.checkpoint, preview.title);
    if (preview.pointFromZero) {
      await pointerSemantic(`skills.icon.${preview.skill}`, 'right-click');
      await waitSkill('skill.skills.find((row) => row.skill_id === expected)?.level === 1 && skill.fight_points === 2', preview.skill);
      await checkpoint('00-scholar-point-from-zero', '右键加点成功：天默人间 0→1，战斗技能点 3→2');
    }
    await pointerSemantic('window.Skill.close');
    await active.context.close();
    active = null;
  }

  await openPlayer('initial-session');
  await postClock('/debug/simulation/pause');
  await pointerSemantic('hud.action.skill');
  await waitSkill('skill.page === 0 && skill.fight_points === 10');
  await pointerSemantic('skills.tab.0');
  await waitSkill('JSON.stringify(skill.tabs) === JSON.stringify(["咒术","符术","剑术","生活"])');
  await checkpoint('00-page-a-initial', '道家咒术：真实第一页');

  for (const [page, id] of [[1, '01-page-b'], [2, '02-page-c'], [3, '03-page-life']]) {
    await pointerSemantic(`skills.tab.${page}`);
    await waitSkill('skill.page === expected', page);
    await checkpoint(id, ['咒术', '符术', '剑术', '生活'][page]);
  }
  await pointerSemantic('skills.tab.2');
  await waitSkill('skill.page === 2');

  await pointerSemantic(`skills.icon.${maxSkill}`, 'hover');
  await waitTooltip('朱雀炎', [
    '提升火属性法术伤害', '等级 10/10', '每次消耗法力 508', '增加火攻 75',
  ], ['下级简介']);
  await checkpoint('04-max-level-hover', '满级技能悬停：显示当前属性且没有下级简介');
  await pointerSemantic(`skills.icon.${maxSkill}`, 'right-click');
  await waitSkill('skill.skills.find((row) => row.skill_id === expected)?.level === 10 && skill.fight_points === 10', maxSkill);
  await checkpoint('04-max-level-rejected', '满级技能升级拒绝且点数不变');

  await pointerSemantic(`skills.icon.${unlearnedSkill}`, 'hover');
  await waitTooltip('灵水诀', ['永久增加法力最大值'], ['等级 0/10', '下级简介']);
  await checkpoint('05-unlearned-hover', '未学技能悬停：原版只显示名称与简介');
  await pointerSemantic(`skills.icon.${unlearnedSkill}`, 'right-click');
  await waitSkill('skill.skills.find((row) => row.skill_id === expected)?.learned === false && skill.fight_points === 10', unlearnedSkill);
  await checkpoint('05-unlearned-rejected', '未学技能不能通过升级命令凭空创建');

  await pointerSemantic(`skills.icon.${upgradeSkill}`, 'hover');
  await waitTooltip('索命一剑', [
    '单体攻击', '等级 1/10', '每次消耗法力 7', '施法间隔时间 3秒',
    '增加法攻 14', '下级简介', '每次消耗法力 30',
    '增加法攻 20',
  ]);
  await checkpoint('06-attack-hover', '攻击技能悬停：当前与下级属性完整显示');
  await pointerSemantic(`skills.icon.${upgradeSkill}`, 'right-click');
  await waitSkill('skill.skills.find((row) => row.skill_id === expected)?.level === 2 && skill.fight_points === 9', upgradeSkill);
  await checkpoint('06-upgrade-authoritative', '升级成功：等级与战斗点由服务端回写');

  await pointerSemantic(`skills.icon.${upgradeSkill}`);
  await active.page.waitForFunction((expected) =>
    JSON.parse(window.xlqy_ui_state()).picked_skill === expected, upgradeSkill, { timeout });
  await checkpoint('06-picked-skill', '左键拿起技能：原版技能图标跟随鼠标');
  await pointerSemantic('hud.quick-skill.2');
  await active.page.waitForFunction(() =>
    JSON.parse(window.xlqy_ui_state()).picked_skill == null, null, { timeout });
  await waitQuickSkill(2, upgradeSkill);
  await checkpoint('06-assigned-quick-slot', '将拿起的技能放入 F3 快捷栏');

  await pointerSemantic(`skills.icon.${selfBuffSkill}`, 'hover');
  await waitTooltip('青龙气', [
    '提升电属性法术伤害', '等级 1/10', '每次消耗法力 23',
    '施法准备时间 1秒', '施法间隔时间 30秒', '法术持续时间 600秒',
    '增加电攻 2', '下级简介',
  ]);
  await checkpoint('07-enhance-hover', '增益技能悬停：消耗、时序和电攻属性');
  await pointerSemantic('hud.quick-skill.1');
  await waitPresentation('events.some((event) => event.skill_id === expected && event.kind === "preparing")', selfBuffSkill);
  await checkpoint('07-cast-preparing', '自体 Buff 施法准备态');
  await postClock('/debug/simulation/advance/1000');
  await waitPresentation('events.some((event) => event.skill_id === expected && (event.kind === "released" || event.kind === "actor-effect"))', selfBuffSkill);
  await checkpoint('08-cast-released', '自体 Buff 权威释放与持续状态');
  await pointerSemantic('window.Skill.close');

  await active.context.close();
  await openPlayer('reconnected-session');
  await pointerSemantic('hud.action.skill');
  await pointerSemantic('skills.tab.2');
  await waitSkill('skill.page === 2 && skill.fight_points === 9 && skill.skills.find((row) => row.skill_id === expected)?.level === 2', upgradeSkill);
  const fresh = await render();
  if ((fresh.skill_presentation_events ?? []).some((event) =>
    event.skill_id === selfBuffSkill && ['preparing', 'released'].includes(event.kind))) {
    throw new Error('fresh browser replayed connection-local cast presentation events');
  }
  await checkpoint('09-reconnected-durable-only', '重连恢复技能等级，但不重放施法事件');
  await pointerSemantic('window.Skill.close');
} catch (error) {
  fatal = error;
  errors.push(error.stack ?? String(error));
} finally {
  if (active) await active.context.close().catch(() => {});
  await browser.close();
}

const ids = new Set(checkpoints.map((entry) => entry.id));
const reconnected = checkpoints.find((entry) => entry.id === '09-reconnected-durable-only');
const assertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  allFourTabsCovered: ['00-page-a-initial', '01-page-b', '02-page-c', '03-page-life']
    .every((id) => ids.has(id)),
  allThreeProfessionsCovered: ['00-buddhist-wudao', '00-scholar-fire', '00-page-a-initial']
    .every((id) => ids.has(id)),
  learnedLevelZeroPointAllocationCovered: ids.has('00-scholar-point-from-zero')
    && actions.some((entry) => entry.pointerTarget === 'skills.icon.儒家/火系/015'
      && entry.action === 'right-click'),
  maxAndUnlearnedRejectionsCovered: ids.has('04-max-level-rejected')
    && ids.has('05-unlearned-rejected'),
  originalHoverBranchesCovered: ['04-max-level-hover', '05-unlearned-hover',
    '06-attack-hover', '07-enhance-hover'].every((id) => ids.has(id)),
  openedAndClosedThroughRealHudPointers: actions.filter((entry) =>
    entry.pointerTarget === 'hud.action.skill').length === 4
    && actions.filter((entry) => entry.pointerTarget === 'window.Skill.close').length === 4,
  allTabsUseRealPointers: [0, 1, 2, 3].every((page) =>
    actions.some((entry) => entry.pointerTarget === `skills.tab.${page}`)),
  upgradeAndCastUseRealPointers: [maxSkill, unlearnedSkill, upgradeSkill, selfBuffSkill]
    .every((skill) => actions.some((entry) => entry.pointerTarget === `skills.icon.${skill}`)),
  originalPickAndQuickAssignCovered: ids.has('06-picked-skill')
    && ids.has('06-assigned-quick-slot')
    && actions.some((entry) => entry.pointerTarget === 'hud.quick-skill.2'),
  castUsesQuickBarInsteadOfSkillWindow: actions.some((entry) =>
    entry.pointerTarget === 'hud.quick-skill.1' && entry.action === 'click'),
  authoritativeUpgradeCovered: ids.has('06-upgrade-authoritative'),
  castPreparationAndReleaseCovered: ids.has('07-cast-preparing') && ids.has('08-cast-released'),
  reconnectDurableOnly: reconnected?.skill?.fight_points === 9
    && reconnected?.skill?.skills?.find((row) => row.skill_id === upgradeSkill)?.level === 2
    && !reconnected.presentations.some((event) =>
      event.skill_id === selfBuffSkill && ['preparing', 'released'].includes(event.kind)),
  originalControlsPresent: checkpoints.some((entry) => [
    'skills.tabs', 'skills.tab.0', 'skills.tab.1', 'skills.tab.2', 'skills.tab.3',
    'skills.fight-points', 'skills.life-points', 'window.Skill.close',
  ].every((id) => entry.semanticIds.includes(id))),
  noTextOverflow: checkpoints.every((entry) => entry.overflow.length === 0),
};
const passed = Object.values(assertions).every(Boolean);
const report = {
  schemaVersion: 1,
  passed,
  transport: 'binary FlatBuffers WebSocket',
  screenshotScale: '800x600 logical, DPR 1 lossless PNG',
  assertions,
  errors,
  actions,
  checkpoints,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const escapeHtml = (value) => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const cards = checkpoints.map((entry) => `<article><h2>${escapeHtml(entry.title)}</h2><img src="${entry.screenshot}" alt="${escapeHtml(entry.title)}"><details><summary>查看 typed 状态</summary><pre>${escapeHtml(JSON.stringify({ skill: entry.skill, presentations: entry.presentations, statusEffects: entry.statusEffects }, null, 2))}</pre></details></article>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>技能生产 E2E</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.summary{color:${passed ? '#3fb950' : '#f85149'}}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}img{width:100%;height:auto;image-rendering:pixelated;background:#000}details{margin-top:10px}pre{white-space:pre-wrap;overflow-wrap:anywhere;max-height:34rem;overflow:auto}</style></head><body><h1>战斗技能 · 三职业真实生产闭环</h1><p class="summary">${passed ? 'PASS' : 'FAIL'} · 释家/道家/儒家 · 真实流派页签/悬停/拒绝/升级/施法/重连</p><main>${cards}</main></body></html>`);
console.log(JSON.stringify({ passed, assertions, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
