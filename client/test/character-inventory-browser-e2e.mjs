import { mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from './scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';
import { pinLocale } from './e2e/page-url.mjs';

const suite = process.env.XLQY_HUD_E2E_SUITE ?? 'inventory';
const SUITES = new Set(['inventory']);
if (!SUITES.has(suite)) {
  throw new Error(`unknown HUD E2E suite ${suite}; expected one of ${[...SUITES].join(', ')}`);
}

const EQUIPPED_SET = [
  { slot: 0, name: '迎风头盔', icon: 'item-visual/849c307ecb978802',
    sha256: '00d9e4bb1900cd8d312637b8fb071c5cbedad21eaf9f30f1ccde42cafb93506c',
    lines: ['迎风头盔[帽子]', '需要性别 男', '需要职业 释家', '需要等级 2', '需要力量 12', '耐久度 120/120', '品质类别 下品凡器', '增加物防 10', '增加法防 39', '迎风飞羽的头盔'],
    absent: ['火系攻击 +1点', '增加生命 8点'] },
  { slot: 1, name: '运和三才', icon: 'item-visual/eea825c94efab48b',
    sha256: 'f76f70bc4b8d1d39cd491c747219f0ca22811edf891ad5d000f0919bc073f47b',
    lines: ['运和三才[佩戴]', '需要性别 男', '需要等级 8', '品质类别 下品凡器', '增加闪避 2', '增加物攻 10', '增加法防 31', '雕有运和三才图的腰佩'],
    absent: ['火系攻击 +1点', '增加生命 5点'] },
  { slot: 2, name: '乌金戒指', icon: 'item-visual/81aa88277f0f38f2',
    sha256: 'b71b726388125a9d25d168a6f47f7eb9fff40e4d4fa4ae63ed04a6f5a39a2473',
    lines: ['乌金戒指[戒指]', '需要性别 男', '需要等级 8', '品质类别 下品凡器', '增加命中 7', '增加物攻 10', '乌金打造的戒指'],
    absent: ['火系攻击 +1点', '增加生命 3点'] },
  { slot: 3, name: '玛瑙戒指', icon: 'item-visual/5df84cd21b7c8506',
    sha256: '867c03fd9641d7319d45655182b829a728053510379ee69f43de7257bddbcf8c',
    lines: ['玛瑙戒指[戒指]', '需要性别 男', '需要等级 18', '品质类别 下品凡器', '增加命中 15', '增加物攻 14', '深海玛瑙打造的戒指'],
    absent: ['火系攻击 +1点', '增加生命 5点'] },
  { slot: 4, name: '暗光护腕', icon: 'item-visual/72627574d9d9c792',
    sha256: '76411595ad5794520aca05f11bfc89d2105730598c96939f9607554abd64042b',
    lines: ['暗光护腕[护腕]', '需要性别 男', '需要职业 释家', '需要等级 4', '需要力量 14', '耐久度 140/140', '品质类别 下品凡器', '增加物防 28', '增加法防 28', '散发出荧荧微光的护腕'],
    absent: ['火系攻击 +1点', '增加生命 6点'] },
  { slot: 5, name: '古铜甲', icon: 'item-visual/3879e6fc9e3d4601',
    sha256: '6d3e88ff99b9db01bd35aa90eba5843c47711e91099618f2373cfc5990e4cc2c',
    lines: ['古铜甲[衣服]', '需要性别 男', '需要职业 释家', '需要力量 10', '耐久度 100/100', '品质类别 下品凡器', '增加物防 60', '炼就千年的古铜甲'],
    absent: ['火系攻击 +1点', '增加生命 10点'] },
  { slot: 6, name: '急速靴', icon: 'item-visual/adb7cf802b702aee',
    sha256: 'b2da940b1ed8a3849c740d4ac9ff5630fa254157905ebbe7d79d677d7415b9b1',
    lines: ['急速靴[鞋子]', '需要性别 男', '需要职业 释家', '需要等级 6', '需要力量 16', '需要敏捷 16', '耐久度 160/160', '品质类别 下品凡器', '增加闪避 8', '急风幻速般的靴子'],
    absent: ['火系攻击 +1点', '增加生命 9点'] },
  { slot: 7, name: '金鳞刀', icon: 'item-visual/94d6640a26571e45',
    sha256: 'a7ca00a609e44331eb7e6c77b55b592e5f5b91362b831a5393c09bfcda29a31c',
    lines: ['金鳞刀[武器]', '需要性别 男', '需要职业 释家', '需要力量 10', '耐久度 100/100', '品质类别 下品凡器', '增加命中 1', '增加闪避 1', '增加物攻 33', '嵌有金麒麟麟片的宝刀'],
    absent: ['火系攻击 +1点', '电系攻击 +1点', '增加生命 4点'] },
];
const MANTOU = {
  name: '馒头',
  icon: 'item-visual/105965bfe93c8d7e',
  sha256: '5834373ce4420d45a981f8294bef2e0a79c77e830ba5a98460b01c831bf15dfe',
  lines: ['馒头[食物]', '数量 3', '每秒恢复体力 12', '持续恢复时间 5秒', '回复体力的物品'],
  absent: ['增加体力 60点'],
};
const NEWCOMER_BUNDLE = {
  slot: 64,
  name: '新手大礼包',
  // The pack grants the starter pack (server starter_pack), not the source
  // AddExp(37015056) + 新手卡大礼包.
  reward: '经验丹',
};
const PET = {
  name: '蜗牛',
  bagSlot: 63,
  equipSlot: 9,
  icon: 'item-visual/12b04c4e2da00685',
  sha256: 'dd7081a0a2978ba8210250af09f0e0a8f357158920f5796d981d616bd6b5dc70',
  lines: [
    '蜗牛[宠物]', '需要等级 1', '品质类别 下品凡兽', '等级 1', '经验 0/1',
    '生命值 112/123', '忠诚度 50/220', '命中闪避 21/21',
    '物攻物防 41/220', '法攻法防 28/148',
    '火系攻防 5/5', '电系攻防 5/5', '冰系攻防 5/5',
  ],
};
const ATTRIBUTE_MATRIX = [
  {
    slot: 58,
    name: '道光冠',
    icon: 'item-visual/b4118b4435fa966e',
    sha256: '7247ceb1b1df22a9be5bda635db7673c197381c70d38249ae21d81cfecd8df48',
    lines: [
      '道光冠[帽子]', '★☆☆☆☆☆☆☆☆☆☆', '需要职业 儒家', '需要等级 22',
      '耐久度 192/192', '品质类别 中品法器', '五行属性 金',
      '增加命中 4', '增加物攻 40', '增加法防 270',
      '增加力量 10点', '增加生命 158点', '道光辉闪的道冠',
    ],
    absent: ['电系攻击 +2点', '回复生命 5点'],
  },
  {
    slot: 59,
    name: '疾电护手',
    icon: 'item-visual/329d682e41d1646e',
    sha256: '58286f9ccd43e37ff407a5dc50c5ebf63b71f531c5fe205ccf852c5ace02e5be',
    lines: [
      '疾电护手[护腕]', '★★☆☆☆☆☆☆☆☆☆', '需要等级 54', '耐久度 308/308',
      '品质类别 上品宝器', '五行属性 木', '增加命中 17', '增加物攻 116',
      '增加敏捷 33点', '增加体力 99点',
      '电系攻击 +6点', '电系防御 +9点', '疾风闪电魂的手镯',
    ],
    absent: ['火系攻击 +4点', '回复生命 10点'],
  },
  {
    slot: 60,
    name: '雷鸣戒指',
    icon: 'item-visual/738506820f3a481d',
    sha256: 'a4b638737e32caaa147e2c83069b4967ac59610deb36a9cf5c55ab5d1e7af8f8',
    lines: [
      '雷鸣戒指[戒指]', '★★★☆☆☆☆☆☆☆☆', '需要性别 女', '需要等级 68',
      '品质类别 精品仙器', '五行属性 水', '增加命中 229', '增加物攻 161',
      '增加体质 18点', '增加法力 45点',
      '摄取生命 6点每人', '火系攻击 +12点', '火系防御 +13点', '雷公凿打造的戒指',
    ],
    absent: ['电系攻击 +5点', '回复生命 10点'],
  },
  {
    slot: 61,
    name: '天魔戒指',
    icon: 'item-visual/8e2a5e986f644bfe',
    sha256: '1b1d90be92f033269784c9e33d7543cb279cdcecf1302f844e08e5cd3f3f1d56',
    lines: [
      '天魔戒指[戒指]', '★★★★★☆☆☆☆☆☆', '需要等级 98', '品质类别 极品神器',
      '五行属性 火', '增加命中 796', '增加物攻 376',
      '增加精神 38点', '增加生命 657点', '摄取体力 18点每人',
      '回复生命 14点每秒', '冰系攻击 +28点', '冰系防御 +32点', '已经认主',
      '天魔曾经佩戴过的戒指',
    ],
    // The 所有神器极品满buff policy was removed (74e0671c5): only the seeded
    // roll bits show, so the other class-four rows are absent.
    absent: ['电系攻击 +8点', '回复体力 14点每秒', '电系攻击 +28点'],
  },
  {
    slot: 62,
    name: '屠神战盔',
    icon: 'item-visual/bd0651414a1dfa0f',
    sha256: '46b2ec96653e49f8fda3c024aeb852261683bfcd695e40e4e60860e9090b983a',
    lines: ['屠神战盔[帽子]', '需要等级 100', '需要力量 112', '品质类别 极品神器', '电系攻击 +16点', '带此头盔可屠神嗜魔.'],
    absent: ['物品未鉴定'],
  },
];

const reviewUrl = process.env.XLQY_REVIEW_URL;
const wsUrl = process.env.XLQY_SCENARIO_WS_URL;
const serverBase = process.env.XLQY_SCENARIO_SERVER_HTTP_BASE;
const account = process.env.XLQY_ACCOUNT;
const password = process.env.XLQY_PASSWORD;
const character = process.env.XLQY_CHARACTER;
const cdpUrl = process.env.XLQY_CDP_URL;
if (![reviewUrl, wsUrl, serverBase, account, password, character, cdpUrl].every(Boolean)) {
  throw new Error('character/inventory browser fixture environment is incomplete');
}

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT
  ?? `artifacts/hud/${suite}/latest`);
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });

const browser = await chromium.connectOverCDP(cdpUrl);
const errors = [];
const actions = [];
const checkpoints = [];
const assetResponses = new Map();
const assetRequestFailures = [];
// Static assets (HUD, maps, actors, item icons) come from the static asset
// origin, not the game server, which serves only the WebSocket and typed
// resources. Item icon ids resolve through the asset registry, as the client
// resolves them.
const staticAssetBaseUrl = (process.env.XLQY_STATIC_ASSET_BASE ?? serverBase).replace(/\/$/, '');
const assetRegistry = JSON.parse(await readFile(
  new URL('../../assets/asset-registry.json', import.meta.url), 'utf8')).entries;
const staticAssetBase = new URL(staticAssetBaseUrl);
const assetOrigin = staticAssetBase.origin;
const assetPrefixPath = `${staticAssetBase.pathname.replace(/\/$/, '')}/assets/`;
let active = null;

function playerUrl() {
  const url = new URL(reviewUrl);
  // serve-lib owns the versioned client build and the static asset origin;
  // the scenario server owns the authoritative world.
  url.searchParams.set('asset-base', staticAssetBaseUrl);
  url.searchParams.set('account', account);
  url.searchParams.set('password', password);
  url.searchParams.set('char', character);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', wsUrl);
  url.searchParams.set('server-http-base', serverBase);
  return url.toString();
}

async function openPlayer(label) {
  const context = await browser.newContext({ viewport: { width: 800, height: 600 }, deviceScaleFactor: 1 });
  const page = await context.newPage();
  page.on('pageerror', (error) => {
    // See the console filter below: an aborted music play() promise.
    if (String(error).includes('The play() request was interrupted by a call to pause()')) return;
    errors.push(`${label}: ${error}`);
  });
  page.on('console', (message) => {
    if (message.type() !== 'error') return;
    const source = message.location()?.url ?? '';
    // Chrome's own favicon probe (the static client ships none) and a music
    // play() promise aborted by the next track's pause() when the auto-login
    // switches from the login to the map music are not page failures.
    if (source.endsWith('/favicon.ico')
      || message.text().includes('The play() request was interrupted by a call to pause()')) {
      return;
    }
    errors.push(`${label}: ${message.text()}${source ? ` (${source})` : ''}`);
  });
  page.on('requestfailed', (request) => {
    const failure = `${label}: request failed ${request.method()} ${request.url()}: ${request.failure()?.errorText ?? 'unknown error'}`;
    assetRequestFailures.push(failure);
    errors.push(failure);
  });
  page.on('response', (response) => {
    const url = new URL(response.url());
    if (url.pathname.includes('/assets/')) {
      assetResponses.set(response.url(), {
        session: label,
        status: response.status(),
        origin: url.origin,
        path: url.pathname,
      });
    }
    if (response.status() >= 400) {
      errors.push(`${label}: HTTP ${response.status()} ${response.request().method()} ${response.url()}`);
    }
  });
  await page.goto(pinLocale(playerUrl()), { waitUntil: 'domcontentloaded', timeout });
  await page.waitForFunction((name) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true && document.getElementById('boot') == null
        && value.hud?.name === name && value.frame_rendered === true
        && value.map?.ready === true && value.map?.textures?.loaded > 0
        && value.map?.textures?.loading === 0 && value.map?.textures?.failed === 0
        && value.map?.textures?.not_loaded === 0
        && value.player?.sprite_drawn === true;
    } catch { return false; }
  }, character, { timeout });
  await waitForActorAssets(page, { timeout, label: `${label} inventory E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  active = { context, page, label };
  return active;
}

const render = () => active.page.evaluate(() => JSON.parse(window.xlqy_render()));
const uiState = () => active.page.evaluate(() => JSON.parse(window.xlqy_ui_state()));
// Generated player frames are keyed .../generated/player/<variant>/<action>/
// <direction>/<frame>/<cloth>/<weapon>[/<weapon class>].png; the outfit is the
// cloth/weapon/class tail. Shared with page-side waits as a function body.
const OUTFIT_KEY_BODY = `
  const path = String(frameUrl ?? '').split('?')[0].replace(/\\.png$/, '');
  const at = path.indexOf('generated/player/');
  if (at < 0) return null;
  const parts = path.slice(at + 'generated/player/'.length).split('/');
  return parts.length >= 6 ? parts.slice(4).join(':') : null;
`;
const outfitKey = new Function('frameUrl', OUTFIT_KEY_BODY);
const frames = () => active.page.evaluate(() => new Promise((done) => {
  requestAnimationFrame(() => requestAnimationFrame(done));
}));

async function pointer(x, y, action = 'click') {
  const canvas = active.page.locator('canvas').first();
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error('canvas has no pointer bounds');
  await active.page.mouse.move(bounds.x + x - 12, bounds.y + y - 12);
  await active.page.mouse.move(bounds.x + x, bounds.y + y, { steps: 6 });
  await frames();
  if (action === 'click') {
    await canvas.click({ position: { x, y }, delay: 50 });
    await frames();
  } else if (action === 'right-click') {
    await canvas.click({ position: { x, y }, button: 'right', delay: 50 });
    await frames();
  }
}

async function pointerSemantic(id, action = 'click') {
  const logicalCenter = await active.page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find((entry) => entry.id === semanticId);
    if (!node?.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [
      (node.rect.x + node.rect.width / 2) / 100,
      (node.rect.y + node.rect.height / 2) / 100,
    ];
  }, id);
  const bounds = await active.page.locator('canvas').first().boundingBox();
  if (!bounds) throw new Error('canvas has no pointer bounds');
  const sourceScale = Math.min(bounds.width / 800, bounds.height / 600);
  const center = [
    (bounds.width - 800 * sourceScale) / 2 + logicalCenter[0] * sourceScale,
    (bounds.height - 600 * sourceScale) / 2 + logicalCenter[1] * sourceScale,
  ];
  const hit = await active.page.evaluate(([x, y]) => {
    const element = document.elementFromPoint(x, y);
    const boot = document.getElementById('boot');
    return {
      tag: element?.tagName ?? null,
      id: element?.id ?? null,
      bootPointerEvents: boot ? getComputedStyle(boot).pointerEvents : null,
    };
  }, center);
  await pointer(center[0], center[1], action);
  const after = await render();
  const tooltip = (after.ui_trace?.nodes ?? [])
    .filter((node) => node.id === 'inventory.tooltip'
      || node.id.startsWith('inventory.tooltip.line.'))
    .map((node) => ({ id: node.id, rect: node.rect ?? null,
      text: node.components?.text_value ?? null }));
  actions.push({ session: active.label, pointerTarget: id, logicalCenter, bounds, center, hit,
    tooltip, open: (await uiState()).open });
}

async function waitTooltip(itemName, expectedLines, absentLines = []) {
  await active.page.waitForFunction(({ expectedName, lines, absent }) => {
    const nodes = JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [];
    const actual = nodes.filter((node) => node.id.startsWith('inventory.tooltip.line.'))
      .map((node) => node.components?.text_value).filter(Boolean);
    return nodes.some((node) => node.id === 'inventory.tooltip')
      && actual.some((line) => line.includes(expectedName))
      && lines.every((line) => actual.includes(line))
      && absent.every((line) => !actual.includes(line));
  }, { expectedName: itemName, lines: expectedLines, absent: absentLines }, { timeout });
}

// A packed origin (export_web_assets.py --pack, index v2 since fc6bb93f3)
// serves item icons inside per-directory packs, not at their own path. The
// export's test-only report names each pack's members in order; a pack is
// their bytes concatenated, so a member's offset is the sum of the sizes of
// the members before it.
const packReportPath = process.env.XLQY_ASSET_PACK_REPORT;
const packOfMember = new Map();
if (packReportPath) {
  const report = JSON.parse(await readFile(packReportPath, 'utf8'));
  for (const [pack, info] of Object.entries(report.packs)) {
    for (const member of info.members) packOfMember.set(member, { pack, members: info.members });
  }
}

async function servedAssetBytes(path) {
  const response = await fetch(`${staticAssetBaseUrl}/assets/${path}`);
  if (response.ok) return Buffer.from(await response.arrayBuffer());
  const packed = packOfMember.get(path);
  if (response.status !== 404 || !packed) {
    throw new Error(`failed to load ${path}: ${response.status}`);
  }
  const packResponse = await fetch(`${staticAssetBaseUrl}/assets/${packed.pack}`);
  if (!packResponse.ok) throw new Error(`failed to load ${packed.pack}: ${packResponse.status}`);
  const blob = Buffer.from(await packResponse.arrayBuffer());
  const localAssets = new URL('../../assets/', import.meta.url);
  let offset = 0;
  let size = 0;
  let total = 0;
  for (const member of packed.members) {
    const length = (await stat(new URL(member, localAssets))).size;
    if (member === path) { offset = total; size = length; }
    total += length;
  }
  if (total !== blob.length) {
    throw new Error(`${packed.pack} holds ${blob.length} bytes, its members ${total}`);
  }
  return blob.subarray(offset, offset + size);
}

async function itemIconSha256(icon) {
  const path = assetRegistry[icon];
  if (!path) throw new Error(`${icon} is absent from the asset registry`);
  return createHash('sha256').update(await servedAssetBytes(path)).digest('hex');
}

async function ui(command) {
  actions.push({ session: active.label, command });
  await active.page.evaluate((value) => window.xlqy_ui(value), command);
  await frames();
}

async function waitCharacter(predicate, argument = null) {
  await active.page.waitForFunction(({ source, expected }) => {
    try {
      const value = JSON.parse(window.xlqy_render()).window?.character;
      return value != null && Function('character', 'expected', `return (${source})`)(value, expected);
    } catch { return false; }
  }, { source: predicate, expected: argument }, { timeout });
}

async function waitInventory(predicate, argument = null) {
  await active.page.waitForFunction(({ source, expected }) => {
    try {
      const value = JSON.parse(window.xlqy_render()).window?.inventory;
      return value != null && Function('inventory', 'expected', `return (${source})`)(value, expected);
    } catch { return false; }
  }, { source: predicate, expected: argument }, { timeout });
}

// The 3.0 bag turns its page with its own two buttons, and has only the pages
// that its items reach.
async function bagPage(page) {
  for (;;) {
    const shown = (await render()).window?.inventory?.bag_page;
    if (!Number.isInteger(shown)) throw new Error('the bag window shows no page');
    if (shown === page) return;
    await pointerSemantic(page > shown ? 'inventory.next' : 'inventory.previous');
    await waitInventory('inventory.bag_page === expected', shown + (page > shown ? 1 : -1));
  }
}

async function waitCarry(predicate) {
  await active.page.waitForFunction((source) => {
    try {
      const carried = JSON.parse(window.xlqy_ui_state()).carried;
      return Function('carried', `return (${source})`)(carried);
    } catch { return false; }
  }, predicate, { timeout });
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
    id, title, session: active.label, screenshot,
    character: value.window?.character ?? null,
    characterState: value.character_state ?? null,
    inventory: value.window?.inventory ?? null,
    player: value.player ?? null,
    map: value.map ?? null,
    lastAction: value.last_action ?? null,
    carried: (await uiState()).carried,
    semanticIds: (value.semantic_ids ?? []).filter((entry) =>
      entry.startsWith('character.') || entry.startsWith('inventory.')
        || entry === 'window.Character.close' || entry === 'window.Inventory.close'),
    overflow: overflow(value),
    tooltip: (value.ui_trace?.nodes ?? [])
      .filter((node) => node.id.startsWith('inventory.tooltip.line.'))
      .map((node) => node.components?.text_value).filter(Boolean),
  });
}

let fatal = null;
try {
  await openPlayer('initial-session');
  const initialOutfit = outfitKey((await render()).player.frame_url);
  if (initialOutfit == null) throw new Error('initial player frame has no outfit key');

  await ui('open:Inventory');
  await waitInventory('inventory.bag_pages === 5 && inventory.bag.length === 40 && inventory.equip.length === 10');
  await waitInventory(
    'expected.every((item) => inventory.equip[item.slot]?.name === item.name && inventory.equip[item.slot]?.icon === item.icon)',
    EQUIPPED_SET.map(({ slot, name, icon }) => ({ slot, name, icon })),
  );
  await checkpoint('06-equipped-set', '角色已穿戴八件完整装备');

  for (const item of EQUIPPED_SET) {
    const digest = await itemIconSha256(item.icon);
    if (digest !== item.sha256) {
      throw new Error(`${item.name} icon digest ${digest} != ${item.sha256}`);
    }
    await pointerSemantic(`inventory.equip.${item.slot}`, 'hover');
    await waitTooltip(item.name, item.lines, item.absent);
    await checkpoint(
      `06-equip-${item.slot}-hover`,
      `装备 ${item.slot + 1}/8：${item.name} 图标与属性悬停`,
    );
  }

  // Unequip the weapon, verify its bag tooltip, reject an incompatible target,
  // and put it back. The full set exists before and after this cycle.
  await ui('slotclick:Equip:7');
  await waitCarry('carried?.source === "Equip:7"');
  await ui('slotclick:Bag:0');
  await waitCarry('carried == null');
  await waitInventory('inventory.equip[7] == null && inventory.bag.find((cell) => cell.index === 0)?.item?.name === "金鳞刀"');
  await active.page.waitForFunction(({ before, body }) => {
    const value = JSON.parse(window.xlqy_render());
    const key = Function('frameUrl', body)(value.player?.frame_url);
    return value.player?.sprite_drawn === true && key != null && key !== before;
  }, { before: initialOutfit, body: OUTFIT_KEY_BODY }, { timeout });
  await pointerSemantic('inventory.bag.0', 'hover');
  await waitTooltip('金鳞刀', EQUIPPED_SET[7].lines, EQUIPPED_SET[7].absent);
  await checkpoint('11-weapon-unequipped-hover', '金鳞刀卸下后背包悬停属性保持一致');
  await ui('slotclick:Bag:0');
  await waitCarry('carried?.source === "Bag:0"');
  await ui('slotclick:Equip:0');
  await waitCarry('carried?.source === "Bag:0"');
  await checkpoint('10-wrong-equip-rejected', '错误装备槽拒绝且光标保持');
  await ui('slotclick:Equip:7');
  await waitCarry('carried == null');
  await waitInventory('inventory.equip[7]?.name === "金鳞刀"');
  await active.page.waitForFunction(({ expected, body }) => {
    const frameUrl = JSON.parse(window.xlqy_render()).player?.frame_url;
    return Function('frameUrl', body)(frameUrl) === expected;
  }, { expected: initialOutfit, body: OUTFIT_KEY_BODY }, { timeout });
  await checkpoint('12-weapon-reequipped', '金鳞刀重新装备并恢复人物武器外观');

  await bagPage(1);
  await waitInventory(
    'inventory.bag_page === 1 && inventory.bag.find((cell) => cell.index === 57)?.item?.name === expected.name && inventory.bag.find((cell) => cell.index === 57)?.item?.icon === expected.icon',
    MANTOU,
  );
  const mantouDigest = await itemIconSha256(MANTOU.icon);
  if (mantouDigest !== MANTOU.sha256) {
    throw new Error(`${MANTOU.name} icon digest ${mantouDigest} != ${MANTOU.sha256}`);
  }
  await pointerSemantic('inventory.bag.57', 'hover');
  await waitTooltip(MANTOU.name, MANTOU.lines, MANTOU.absent);
  await checkpoint('13-bag-food-hover', '背包馒头显示自身物品属性');

  await pointerSemantic('inventory.bag.57', 'right-click');
  await active.page.waitForFunction(() => {
    const ids = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? []).map((node) => node.id);
    return ids.includes('inventory.item-menu')
      && Array.from({ length: 8 }, (_, index) =>
        ids.includes(`inventory.item-menu.action.${index}`)).every(Boolean);
  }, null, { timeout });
  await checkpoint('13-bag-context-menu-open', '背包物品右键打开原版七项菜单，一叠物品多一项批量使用');
  // Action 7 is the added 批量使用, drawn right under 使用.
  const menuLabels = ['使用', '装备', '命名', '认主', '拆分', '出售', '销毁', '批量使用'];
  for (const [index, label] of menuLabels.entries()) {
    await pointerSemantic(`inventory.item-menu.action.${index}`, 'hover');
    await checkpoint(
      `13-bag-context-menu-row-${index}-hover`,
      `背包右键菜单 ${index + 1}/${menuLabels.length}：${label} 悬停`,
    );
  }
  await waitInventory(
    'inventory.bag.find((cell) => cell.index === expected.slot)?.item?.name === expected.name',
    NEWCOMER_BUNDLE,
  );
  await pointerSemantic(`inventory.bag.${NEWCOMER_BUNDLE.slot}`, 'right-click');
  await active.page.waitForFunction(() => !(JSON.parse(window.xlqy_render()).semantic_ids ?? [])
    .includes('inventory.item-menu'), null, { timeout });
  await pointerSemantic(`inventory.bag.${NEWCOMER_BUNDLE.slot}`, 'right-click');
  await active.page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
    .includes('inventory.item-menu.action.0'), null, { timeout });
  await pointerSemantic('inventory.item-menu.action.0');
  await active.page.waitForFunction((bundle) => {
    const value = JSON.parse(window.xlqy_render());
    const bag = value.window?.inventory?.bag ?? [];
    return !bag.some((cell) => cell.index === bundle.slot && cell.item?.name === bundle.name)
      && value.last_action?.item_name === bundle.name
      && value.last_action?.kind === 'item_use'
      && value.last_action?.kind_code === 10
      && value.last_action?.result === 'accepted'
      && value.last_action?.result_code === 1;
  }, NEWCOMER_BUNDLE, { timeout });
  await bagPage(0);
  await waitInventory(
    'inventory.bag.some((cell) => cell.item?.name === expected.reward)',
    NEWCOMER_BUNDLE,
  );
  await checkpoint('13-newcomer-bundle-use', '右键使用新手大礼包并执行完整服务端奖励脚本');
  await bagPage(1);

  await waitInventory(
    'inventory.bag_page === 1 && inventory.bag.find((cell) => cell.index === 57)?.item?.quantity === 3',
  );
  await pointerSemantic('inventory.bag.57', 'right-click');
  await active.page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
    .includes('inventory.item-menu.action.7'), null, { timeout });
  const rowTop = async (index) => (await render()).ui_trace.nodes
    .find((node) => node.id === `inventory.item-menu.action.${index}`).rect.y;
  if (!(await rowTop(0) < await rowTop(7) && await rowTop(7) < await rowTop(1))) {
    throw new Error('批量使用 is not drawn between 使用 and 装备');
  }
  await pointerSemantic('inventory.item-menu.action.7');
  await active.page.waitForFunction(() => {
    const ids = JSON.parse(window.xlqy_render()).semantic_ids ?? [];
    return ids.includes('modal.input') && ids.includes('modal.confirm');
  }, null, { timeout });
  await pointerSemantic('modal.input');
  await active.page.keyboard.type('2', { delay: 50 });
  await active.page.waitForFunction(() =>
    JSON.parse(window.xlqy_ui_state()).modal_draft === '2', null, { timeout });
  await checkpoint('13-batch-use-prompt', '批量使用询问使用多少个');
  await pointerSemantic('modal.confirm');
  await active.page.waitForFunction((name) => {
    const value = JSON.parse(window.xlqy_render());
    const action = value.last_action;
    return value.window?.inventory?.bag?.find((cell) => cell.index === 57)?.item?.quantity === 1
      && action?.item_name === name && action?.kind === 'item_use'
      && action?.result === 'accepted' && action?.quantity === 2;
  }, MANTOU.name, { timeout });
  await checkpoint('13-batch-use-done', '三个馒头一次用掉两个，服务端只回一个结果');

  await waitInventory(
    'expected.every((item) => inventory.bag.find((cell) => cell.index === item.slot)?.item?.name === item.name && inventory.bag.find((cell) => cell.index === item.slot)?.item?.icon === item.icon)',
    ATTRIBUTE_MATRIX,
  );
  for (const [index, item] of ATTRIBUTE_MATRIX.entries()) {
    const digest = await itemIconSha256(item.icon);
    if (digest !== item.sha256) {
      throw new Error(`${item.name} icon digest ${digest} != ${item.sha256}`);
    }
    await pointerSemantic(`inventory.bag.${item.slot}`, 'hover');
    // Capture the whole matrix even when an exact line regresses; the final
    // structured assertions still fail closed and report every differing item.
    await waitTooltip(item.name, [], []);
    await checkpoint(
      `13-attribute-${index}-hover`,
      `高阶装备属性矩阵 ${index + 1}/${ATTRIBUTE_MATRIX.length}：${item.name}`,
    );
  }

  const petDigest = await itemIconSha256(PET.icon);
  if (petDigest !== PET.sha256) {
    throw new Error(`${PET.name} icon digest ${petDigest} != ${PET.sha256}`);
  }
  await pointerSemantic(`inventory.bag.${PET.bagSlot}`, 'hover');
  await waitTooltip(PET.name, [], []);
  await checkpoint('13-pet-bag-hover', '宠物在背包中的原版实际属性与非零初始生命');
  await ui(`slotclick:Bag:${PET.bagSlot}`);
  await waitCarry(`carried?.source === "Bag:${PET.bagSlot}"`);
  await ui(`slotclick:Equip:${PET.equipSlot}`);
  await waitCarry('carried == null');
  await waitInventory(`inventory.equip[${PET.equipSlot}]?.name === "${PET.name}"`);
  await pointerSemantic(`inventory.equip.${PET.equipSlot}`, 'hover');
  await waitTooltip(PET.name, [], []);
  await checkpoint('13-pet-equipped-hover', '同一宠物装备后 hover 属性保持完全一致');

  await ui('slotclick:Bag:57');
  await waitCarry('carried?.source === "Bag:57"');
  await bagPage(0);
  // A free cell of the first page takes the item exactly where it is put.
  const freeSlot = (await render()).window.inventory.bag.find((cell) => cell.item == null)?.index;
  if (!(freeSlot < 40)) throw new Error('the first bag page has no free cell');
  await checkpoint('14-cross-page-carried', '跨页携带物品');
  await pointerSemantic(`inventory.bag.${freeSlot}`);
  await waitCarry('carried == null');
  await waitInventory(
    'inventory.bag.find((cell) => cell.index === expected)?.item?.name === "馒头"', freeSlot);
  await checkpoint('15-cross-page-server-write', '跨页移动服务端回写');
  await ui('sortbag');
  // Sorting leaves no gap between the items.
  await waitInventory('inventory.bag_page === 0 && inventory.bag.some((cell) => cell.item?.name === "馒头")'
    + ' && inventory.bag.every((cell, at, cells) => at === 0 || cell.item == null || cells[at - 1].item != null)');
  await checkpoint('16-sorted-authoritative', '整理背包服务端回写');
  await ui('close:Inventory');
  await checkpoint('17-equipped-outfit', '关闭面板后验证整套装备人物外观');

  await active.context.close();
  await openPlayer('reconnected-session');
  await ui('open:Inventory');
  await waitInventory('expected.every((item) => inventory.equip[item.slot]?.name === item.name)', EQUIPPED_SET);
  await waitInventory(`inventory.equip[${PET.equipSlot}]?.name === "${PET.name}"`);
  await checkpoint('18-reconnected-authoritative', '真实断线重连后八件装备、宠物和背包恢复');
  await ui('close:Inventory');
} catch (error) {
  fatal = error;
  errors.push(error.stack ?? String(error));
} finally {
  if (active) await active.context.close().catch(() => {});
  await browser.close();
}

const ids = new Set(checkpoints.map((entry) => entry.id));
const reconnected = checkpoints.find((entry) => entry.id === '18-reconnected-authoritative');
const equippedSet = checkpoints.find((entry) => entry.id === '06-equipped-set');
const equippedHovers = EQUIPPED_SET.map((item) =>
  checkpoints.find((entry) => entry.id === `06-equip-${item.slot}-hover`));
const bagHover = checkpoints.find((entry) => entry.id === '11-weapon-unequipped-hover');
const foodHover = checkpoints.find((entry) => entry.id === '13-bag-food-hover');
const contextMenuOpen = checkpoints.find((entry) => entry.id === '13-bag-context-menu-open');
const contextMenuHovers = Array.from({ length: 8 }, (_, index) =>
  checkpoints.find((entry) => entry.id === `13-bag-context-menu-row-${index}-hover`));
const attributeHovers = ATTRIBUTE_MATRIX.map((_, index) =>
  checkpoints.find((entry) => entry.id === `13-attribute-${index}-hover`));
const petBagHover = checkpoints.find((entry) => entry.id === '13-pet-bag-hover');
const petEquippedHover = checkpoints.find((entry) => entry.id === '13-pet-equipped-hover');
const reequipped = checkpoints.find((entry) => entry.id === '12-weapon-reequipped');
const outfit = checkpoints.find((entry) => entry.id === '17-equipped-outfit');
const newcomerBundleUse = checkpoints.find((entry) => entry.id === '13-newcomer-bundle-use');
const staticAssets = [...assetResponses.values()];
const assetHealth = {
  expectedOrigin: assetOrigin,
  expectedPrefix: assetPrefixPath,
  responseCount: staticAssets.length,
  // A packed asset origin (build_web_client.sh, index v2) serves the HUD
  // art inside /assets/packs/ bundles rather than as loose files.
  hudResponseCount: staticAssets.filter((entry) =>
    entry.path.includes('/assets/ui/game-hud/') || entry.path.includes('/assets/packs/')).length,
  mapResponseCount: staticAssets.filter((entry) =>
    entry.path.includes('/assets/tiles/') || entry.path.includes('/assets/img/')).length,
  wrongPrefix: staticAssets.filter((entry) => entry.origin !== assetOrigin
    || !entry.path.startsWith(assetPrefixPath)),
  failedResponses: staticAssets.filter((entry) => entry.status >= 400),
  requestFailures: assetRequestFailures,
};
const assertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  staticAssetPrefixPreserved: assetHealth.responseCount > 0
    && assetHealth.wrongPrefix.length === 0,
  hudTexturesFetched: assetHealth.hudResponseCount > 0,
  mapTexturesFetched: assetHealth.mapResponseCount > 0,
  noAssetLoadFailures: assetHealth.failedResponses.length === 0
    && assetHealth.requestFailures.length === 0,
  mapTexturesDecoded: checkpoints.length > 0 && checkpoints.every((entry) =>
    entry.map?.ready === true && entry.map?.textures?.loaded > 0
      && entry.map?.textures?.loading === 0 && entry.map?.textures?.failed === 0
      && entry.map?.textures?.not_loaded === 0),
  fivePagesAndTenEquipmentSlots: equippedSet?.inventory?.bag_pages === 5
    && equippedSet?.inventory?.equip?.length === 10,
  completeEquippedSetCovered: EQUIPPED_SET.every((item) =>
    equippedSet?.inventory?.equip?.[item.slot]?.name === item.name
      && equippedSet?.inventory?.equip?.[item.slot]?.icon === item.icon),
  everyEquippedItemHoverIsExact: EQUIPPED_SET.every((item, index) => {
    const hover = equippedHovers[index];
    return hover?.semanticIds.includes('inventory.tooltip')
      && hover.tooltip.some((line) => line.includes(item.name))
      && item.lines.every((line) => hover.tooltip.includes(line))
      && item.absent.every((line) => !hover.tooltip.includes(line));
  }),
  correctedEquipmentIconsCovered: EQUIPPED_SET.every((item) =>
    actions.some((action) => action.pointerTarget === `inventory.equip.${item.slot}`
      && action.tooltip.some((line) => line.text?.includes(item.name)))),
  crossPageMoveAndSortCovered: ids.has('15-cross-page-server-write') && ids.has('16-sorted-authoritative'),
  wrongTargetAndEquipUnequipCovered: ids.has('10-wrong-equip-rejected')
    && ids.has('11-weapon-unequipped-hover') && ids.has('12-weapon-reequipped'),
  bagAndEquipmentHoverAttributesCovered: bagHover?.semanticIds.includes('inventory.tooltip')
    && EQUIPPED_SET[7].lines.every((line) => bagHover.tooltip.includes(line))
    && EQUIPPED_SET[7].absent.every((line) => !bagHover.tooltip.includes(line))
    && equippedHovers.every((hover) => hover?.semanticIds.includes('inventory.tooltip')),
  mantouIconAndHoverAttributesCovered: foodHover?.inventory?.bag
    ?.find((cell) => cell.index === 57)?.item?.icon === MANTOU.icon
    && foodHover.tooltip.some((line) => line.includes(MANTOU.name))
    && MANTOU.lines.every((line) => foodHover.tooltip.includes(line))
    && MANTOU.absent.every((line) => !foodHover.tooltip.includes(line)),
  originalSevenRowContextMenuCovered: contextMenuOpen?.semanticIds.includes('inventory.item-menu')
    && Array.from({ length: 8 }, (_, index) =>
      contextMenuOpen.semanticIds.includes(`inventory.item-menu.action.${index}`)).every(Boolean)
    && contextMenuHovers.every((entry, index) => entry?.semanticIds
      .includes(`inventory.item-menu.action.${index}`)),
  newcomerBundleScriptCovered: newcomerBundleUse?.lastAction?.item_name === NEWCOMER_BUNDLE.name
    && newcomerBundleUse?.lastAction?.kind === 'item_use'
    && newcomerBundleUse?.lastAction?.kind_code === 10
    && newcomerBundleUse?.lastAction?.result === 'accepted'
    && newcomerBundleUse?.lastAction?.result_code === 1
    && newcomerBundleUse?.inventory?.bag?.some((cell) => cell.item?.name === NEWCOMER_BUNDLE.reward)
    && !newcomerBundleUse?.inventory?.bag?.some((cell) =>
      cell.index === NEWCOMER_BUNDLE.slot && cell.item?.name === NEWCOMER_BUNDLE.name),
  equipmentAttributeMatrixCovered: ATTRIBUTE_MATRIX.every((item, index) => {
    const hover = attributeHovers[index];
    return hover?.inventory?.bag?.find((cell) => cell.index === item.slot)?.item?.icon === item.icon
      && hover.tooltip.some((line) => line.includes(item.name))
      && item.lines.every((line) => hover.tooltip.includes(line))
      && item.absent.every((line) => !hover.tooltip.includes(line));
  }),
  petBagAndEquipmentHoverAreIdentical: PET.lines.every((line) =>
    petBagHover?.tooltip.includes(line) && petEquippedHover?.tooltip.includes(line))
    && JSON.stringify(petBagHover?.tooltip) === JSON.stringify(petEquippedHover?.tooltip),
  petStartsAliveAndReconnectsEquipped: petBagHover?.tooltip.includes('生命值 112/123')
    && petEquippedHover?.inventory?.equip?.[PET.equipSlot]?.name === PET.name
    && reconnected?.inventory?.equip?.[PET.equipSlot]?.name === PET.name,
  userOutfitTracksEquipment: reequipped?.player?.frame_url
    && outfitKey(bagHover?.player?.frame_url) !== outfitKey(reequipped.player.frame_url)
    && outfitKey(outfit?.player?.frame_url) === outfitKey(reequipped.player.frame_url),
  reconnectRecoveredInventoryState: EQUIPPED_SET.every((item) =>
    reconnected?.inventory?.equip?.[item.slot]?.name === item.name),
  // The 3.0 bag draws its page number as plain text without a node of its own;
  // bagPage() proves the page by the two buttons and the window's state.
  originalInventoryControlsPresent: checkpoints.some((entry) => [
    'inventory.previous', 'inventory.next', 'inventory.sort', 'window.Inventory.close',
    ...Array.from({ length: 10 }, (_, index) => `inventory.equip.${index}`),
  ].every((id) => entry.semanticIds.includes(id))),
  noTextOverflow: checkpoints.every((entry) => entry.overflow.length === 0),
};
const passed = Object.values(assertions).every(Boolean);
const report = {
  schemaVersion: 1,
  suite: `hud/${suite}`,
  passed,
  transport: 'binary FlatBuffers WebSocket',
  screenshotScale: '800x600 logical viewport at scale 1',
  assetHealth,
  assertions,
  errors,
  actions,
  checkpoints,
};
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const escapeHtml = (value) => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const cards = checkpoints.map((entry) => `<article><h2>${escapeHtml(entry.title)}</h2><img src="${entry.screenshot}" alt="${escapeHtml(entry.title)}"><details><summary>查看状态</summary><pre>${escapeHtml(JSON.stringify({ character: entry.character, inventory: entry.inventory, player: entry.player, carried: entry.carried }, null, 2))}</pre></details></article>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>HUD / 背包 E2E</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.summary{color:${passed ? '#3fb950' : '#f85149'}}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}img{width:100%;height:auto;background:#000}details{margin-top:8px}pre{white-space:pre-wrap;overflow-wrap:anywhere;max-height:34rem;overflow:auto}</style></head><body><h1>HUD / 背包与装备</h1><p class="summary">${passed ? 'PASS' : 'FAIL'} · 本报告包含背包右键七项菜单、宠物及装备 hover、穿脱与人物外观</p><main>${cards}</main></body></html>`);
console.log(JSON.stringify({ passed, assertions, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
