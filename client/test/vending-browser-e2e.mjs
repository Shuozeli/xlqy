import { execFile } from 'node:child_process';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { promisify } from 'node:util';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from './scenario-review/cdp-target-filter.mjs';

installCdpTargetFilter();
import { waitForActorAssets } from './e2e/actor-asset-gate.mjs';

const runFile = promisify(execFile);

const required = ['XLQY_REVIEW_URL', 'XLQY_SCENARIO_WS_URL', 'XLQY_SCENARIO_SERVER_HTTP_BASE',
  'XLQY_PASSWORD', 'XLQY_ACCOUNT_SELLER', 'XLQY_ACCOUNT_BUYER',
  'XLQY_CHARACTER_SELLER', 'XLQY_CHARACTER_BUYER'];
for (const name of required) if (!process.env[name]) throw new Error(`missing ${name}`);

const outputDir = resolve(process.env.XLQY_BROWSER_OUTPUT ?? 'artifacts/vending-browser-e2e/latest');
const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
const cdpUrl = process.env.XLQY_CDP_URL ?? 'http://127.0.0.1:9223';
await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });
const browser = await chromium.connectOverCDP(cdpUrl);
const fixtures = [
  { role: 'seller', account: process.env.XLQY_ACCOUNT_SELLER, character: process.env.XLQY_CHARACTER_SELLER },
  { role: 'buyer', account: process.env.XLQY_ACCOUNT_BUYER, character: process.env.XLQY_CHARACTER_BUYER },
];
const players = new Map();
const errors = [];
const actions = [];
const checkpoints = [];
const hoverObservations = [];
const buttonObservations = [];
const captureContracts = [];
const render = (player) => player.page.evaluate(() => JSON.parse(window.xlqy_render()));
const nextFrames = (player) => player.page.evaluate(() => new Promise((done) =>
  requestAnimationFrame(() => requestAnimationFrame(done))));

function playerUrl(fixture) {
  const url = new URL(process.env.XLQY_REVIEW_URL);
  url.searchParams.set('account', fixture.account);
  url.searchParams.set('password', process.env.XLQY_PASSWORD);
  url.searchParams.set('char', fixture.character);
  url.searchParams.set('debug-simulation', '1');
  url.searchParams.set('ws-url', process.env.XLQY_SCENARIO_WS_URL);
  url.searchParams.set('server-http-base', process.env.XLQY_SCENARIO_SERVER_HTTP_BASE);
  return url.toString();
}

async function openPlayer(fixture) {
  const context = await browser.newContext({ viewport: { width: 800, height: 600 }, deviceScaleFactor: 1 });
  const page = await context.newPage();
  page.on('pageerror', (error) => errors.push(`${fixture.role}: ${error}`));
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource:')) {
      errors.push(`${fixture.role}: ${message.text()}`);
    }
  });
  await page.goto(playerUrl(fixture), { waitUntil: 'domcontentloaded', timeout });
  await page.waitForFunction((name) => {
    try {
      const value = JSON.parse(window.xlqy_render());
      return window.xlqy_ready === true && value.hud?.name === name
        && value.frame_rendered === true && value.map?.cells_drawn > 0 && value.sprites_ready > 0;
    } catch { return false; }
  }, fixture.character, { timeout });
  await waitForActorAssets(page, { timeout, label: `${fixture.role} vending E2E actor asset gate` });
  await page.evaluate(() => window.xlqy_debug?.(true));
  captureContracts.push(await page.evaluate(() => ({
    width: innerWidth, height: innerHeight, devicePixelRatio,
  })));
  const player = { ...fixture, page, context };
  players.set(fixture.role, player);
  return player;
}

async function ui(player, command) {
  actions.push({ role: player.role, harnessCommand: command });
  await player.page.evaluate((value) => window.xlqy_ui(value), command);
  await nextFrames(player);
}

async function semanticPosition(player, id) {
  const center = await player.page.evaluate((semanticId) => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? []).find((entry) => entry.id === semanticId);
    if (!node?.visible || !node.rect) throw new Error(`missing pointer target ${semanticId}`);
    return [(node.rect.x + node.rect.width / 2) / 100, (node.rect.y + node.rect.height / 2) / 100];
  }, id);
  const canvas = player.page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error(`${player.role}: missing canvas bounds`);
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  return { canvas, center, position: {
    x: (bounds.width - 800 * scale) / 2 + center[0] * scale,
    y: (bounds.height - 600 * scale) / 2 + center[1] * scale,
  } };
}

async function pointer(player, id, button = 'left') {
  const target = await semanticPosition(player, id);
  await target.canvas.hover({ position: target.position });
  await nextFrames(player);
  await target.canvas.click({ position: target.position, button, delay: 50 });
  await nextFrames(player);
  actions.push({ role: player.role, pointerTarget: id, button, logicalCenter: target.center });
}

async function inputModal(player, value) {
  await player.page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
    .includes('modal.input'), null, { timeout });
  await pointer(player, 'modal.input');
  for (let index = 0; index < 24; index += 1) await player.page.keyboard.press('Backspace');
  await player.page.keyboard.type(String(value));
  await nextFrames(player);
  actions.push({ role: player.role, keyboardInput: String(value), target: 'modal.input' });
  await pointer(player, 'modal.confirm');
}

async function hover(player, id, screenshotId) {
  const target = await semanticPosition(player, id);
  await target.canvas.hover({ position: target.position });
  await nextFrames(player);
  await player.page.waitForFunction(() => (JSON.parse(window.xlqy_render()).semantic_ids ?? [])
    .includes('vending.tooltip'), null, { timeout });
  const value = await render(player);
  const lines = (value.ui_trace?.nodes ?? []).filter((node) => node.id.startsWith('vending.tooltip.line.'))
    .sort((a, b) => a.id.localeCompare(b.id, undefined, { numeric: true }))
    .map((node) => node.components?.text_value).filter(Boolean);
  const screenshot = `${screenshotId}-${player.role}.png`;
  await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
  hoverObservations.push({ role: player.role, target: id, lines, screenshot });
  actions.push({ role: player.role, hoverTarget: id, logicalCenter: target.center });
}

async function observeButtonState(player, id, expectedState, screenshotId, pointerDown = false) {
  const target = await semanticPosition(player, id);
  await target.canvas.hover({ position: target.position });
  if (pointerDown) await player.page.mouse.down({ button: 'left' });
  await nextFrames(player);
  if (pointerDown) {
    await waitState(player, (semanticId) => {
      const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
        .find((entry) => entry.id === semanticId);
      return node?.components?.interaction_state === 'Pressed'
        && node.components.image_asset_state === 'Loaded';
    }, id);
  }
  const value = await render(player);
  const node = (value.ui_trace?.nodes ?? []).find((entry) => entry.id === id);
  const screenshot = `${screenshotId}-${player.role}.png`;
  await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
  buttonObservations.push({
    role: player.role,
    target: id,
    expectedState,
    imagePresent: node?.components?.image_present,
    imagePath: node?.components?.image_path,
    imageAssetState: node?.components?.image_asset_state,
    interactionState: node?.components?.interaction_state,
    paintRect: node?.components?.resolved_paint_rect,
    hitRect: node?.components?.resolved_hit_rect,
    text: node?.components?.text_value,
    screenshot,
  });
  if (pointerDown) {
    await player.page.mouse.up({ button: 'left' });
    await nextFrames(player);
  }
}

async function waitState(player, predicate, argument) {
  await player.page.waitForFunction(predicate, argument, { timeout });
}

async function waitVendingButtons(player, ids) {
  await waitState(player, (buttonIds) => {
    const nodes = JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [];
    return buttonIds.every((id) => {
      const node = nodes.find((entry) => entry.id === id);
      return node?.components?.image_present === true
        && node.components.image_asset_state === 'Loaded'
        && node.components.resolved_paint_rect != null
        && node.components.resolved_hit_rect != null;
    });
  }, ids);
}

async function selectNearby(player, targetName) {
  await ui(player, 'open:Nearby');
  await waitState(player, (name) => JSON.parse(window.xlqy_render()).window?.nearby?.players
    ?.some((entry) => entry.name === name), targetName);
  const value = await render(player);
  const index = value.window.nearby.players.findIndex((entry) => entry.name === targetName);
  await ui(player, `nearrow:${index}`);
}

async function worldSignTarget(player, targetName) {
  const value = await render(player);
  const sign = (value.vending_signs ?? []).find((entry) => entry.name === targetName);
  if (!sign?.logical_rect) throw new Error(`${player.role}: missing vending sign for ${targetName}`);
  const canvas = player.page.locator('#game');
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error(`${player.role}: missing canvas bounds`);
  const scale = Math.min(bounds.width / 800, bounds.height / 600);
  const rect = sign.logical_rect;
  return {
    canvas,
    logicalCenter: [rect.x + rect.width / 2, rect.y + rect.height / 2],
    position: {
      x: (bounds.width - 800 * scale) / 2 + (rect.x + rect.width / 2) * scale,
      y: (bounds.height - 600 * scale) / 2 + (rect.y + rect.height / 2) * scale,
    },
  };
}

async function hoverWorldSign(player, targetName, screenshotId) {
  const target = await worldSignTarget(player, targetName);
  await target.canvas.hover({ position: target.position });
  await nextFrames(player);
  await waitState(player, (name) => (JSON.parse(window.xlqy_render()).vending_signs ?? [])
    .some((entry) => entry.name === name && entry.hovered && entry.text_color === 'yellow'), targetName);
  const screenshot = `${screenshotId}-${player.role}.png`;
  await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
  actions.push({ role: player.role, worldHoverTarget: targetName,
    logicalCenter: target.logicalCenter, screenshot });
}

async function clickWorldSign(player, targetName) {
  const target = await worldSignTarget(player, targetName);
  await target.canvas.click({ position: target.position, button: 'left', delay: 50 });
  await nextFrames(player);
  actions.push({ role: player.role, worldPointerTarget: targetName,
    button: 'left', logicalCenter: target.logicalCenter });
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
    await nextFrames(player);
    const screenshot = `${id}-${player.role}.png`;
    await player.page.screenshot({ path: resolve(outputDir, screenshot), type: 'png' });
    const value = await render(player);
    state[player.role] = {
      screenshot,
      vending: value.vending_state,
      inventory: value.inventory_state,
      gold: value.hud?.gold,
      windows: value.window?.open,
      semanticIds: (value.semantic_ids ?? []).filter((entry) =>
        entry.startsWith('vending.') || entry.startsWith('modal') || entry.startsWith('inventory.')),
      buttonVisuals: (value.ui_trace?.nodes ?? []).filter((node) =>
        ['vending.close', 'vending.message', 'vending.toggle'].includes(node.id)).map((node) => ({
        id: node.id,
        paint: node.paint,
        imagePresent: node.components?.image_present,
        imagePath: node.components?.image_path,
        imageAssetState: node.components?.image_asset_state,
        interactionState: node.components?.interaction_state,
        paintRect: node.components?.resolved_paint_rect,
        hitRect: node.components?.resolved_hit_rect,
        text: node.components?.text_value,
      })),
      modalVisuals: (value.ui_trace?.nodes ?? []).filter((node) =>
        node.id === 'modal' || node.id.startsWith('modal.')).map((node) => ({
        id: node.id,
        rect: node.rect,
        paint: node.paint,
        imagePresent: node.components?.image_present,
        imagePath: node.components?.image_path,
        imageAssetState: node.components?.image_asset_state,
        interactionState: node.components?.interaction_state,
        paintRect: node.components?.resolved_paint_rect,
        hitRect: node.components?.resolved_hit_rect,
        text: node.components?.text_value,
      })),
      vendingSigns: value.vending_signs ?? [],
      localVendingSign: value.local_vending_sign,
      playerAction: value.player?.action,
      vendingWorldVisuals: (value.world_visual_keys ?? []).filter((entry) => entry.includes('vending_')),
      playerActors: (value.entities ?? []).filter((entry) => entry.kind === 'player'),
      overflow: overflow(value),
    };
  }
  checkpoints.push({ id, state });
}

let fatal = null;
try {
  const seller = await openPlayer(fixtures[0]);
  const buyer = await openPlayer(fixtures[1]);
  await selectNearby(buyer, seller.character);

  await pointer(seller, 'hud.action.inventory');
  await pointer(seller, 'inventory.bag.0');
  await pointer(seller, 'inventory.vending');
  await pointer(seller, 'vending.slot.0');
  await pointer(seller, 'inventory.bag.1');
  await pointer(seller, 'vending.slot.5');
  await waitState(seller, () => JSON.parse(window.xlqy_render()).inventory_state?.sale?.length === 2);
  await waitVendingButtons(seller, ['vending.close', 'vending.message', 'vending.toggle']);
  await checkpoint('00-items-listed-original-seller-panel');
  await observeButtonState(seller, 'vending.toggle', 'Hovered', '00a-seller-toggle-hover');
  await observeButtonState(seller, 'vending.message', 'Pressed', '00b-seller-message-pressed', true);

  await pointer(seller, 'vending.slot.0', 'right');
  await inputModal(seller, 5000);
  await pointer(seller, 'vending.slot.5', 'right');
  await inputModal(seller, 120000);
  await pointer(seller, 'vending.advertisement');
  await inputModal(seller, 'HAOHUO');
  await hover(seller, 'vending.slot.0', '01-seller-food-hover');
  await hover(seller, 'vending.slot.5', '02-seller-equipment-hover');
  await checkpoint('03-priced-advertised-before-start');

  await pointer(seller, 'vending.toggle');
  await waitState(seller, () => JSON.parse(window.xlqy_render()).vending_state?.on_sale === true);
  await waitState(seller, () => {
    const value = JSON.parse(window.xlqy_render());
    return value.player?.action === '打坐'
      && value.local_vending_sign?.background_visible
      && value.local_vending_sign?.text_visible
      && value.local_vending_sign?.advertisement === 'HAOHUO';
  });
  await waitState(buyer, (name) => (JSON.parse(window.xlqy_render()).vending_signs ?? [])
    .some((entry) => entry.name === name && entry.background_visible && entry.text_visible
      && entry.advertisement === 'HAOHUO' && entry.logical_rect.width === 119
      && entry.logical_rect.height === 19), seller.character);
  await waitState(buyer, (name) => (JSON.parse(window.xlqy_render()).entities ?? [])
    .some((entry) => entry.name === name && entry.has_sprite && entry.rendered_as === 'sprite'), seller.character);
  await checkpoint('04-stall-started');

  await ui(buyer, 'close:Nearby');
  await hoverWorldSign(buyer, seller.character, '05-original-world-sign-hover');
  await checkpoint('05-original-world-sign-hover');
  await clickWorldSign(buyer, seller.character);
  await waitState(buyer, () => JSON.parse(window.xlqy_render()).vending_state?.seller?.listings?.length === 2);
  await waitVendingButtons(buyer, ['vending.close', 'vending.message']);
  await hover(buyer, 'vending.slot.0', '05-buyer-food-hover');
  await hover(buyer, 'vending.slot.5', '06-buyer-equipment-hover');
  await checkpoint('07-buyer-original-panel-and-listings');
  await observeButtonState(buyer, 'vending.message', 'Hovered', '07a-buyer-message-hover');

  await pointer(buyer, 'vending.slot.0');
  await waitState(buyer, () => {
    const nodes = JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [];
    return ['modal', 'modal.input', 'modal.confirm', 'modal.cancel'].every((id) => {
      const node = nodes.find((entry) => entry.id === id);
      return node?.components?.resolved_paint_rect != null
        && (id === 'modal.input' || (node.components.image_present === true
          && node.components.image_asset_state === 'Loaded'));
    });
  });
  await checkpoint('07b-original-purchase-input');
  await inputModal(buyer, 2);
  await Promise.all([
    waitState(buyer, () => {
      const value = JSON.parse(window.xlqy_render());
      return value.hud?.gold === 40000
        && value.inventory_state?.cursor == null
        && value.inventory_state?.bag?.some((item) => item.name === '馒头' && item.quantity === 2)
        && value.vending_state?.seller?.listings?.some((item) => item.slot === 0 && item.quantity === 1);
    }),
    waitState(seller, () => {
      const value = JSON.parse(window.xlqy_render());
      return value.hud?.gold >= 19998 && value.hud?.gold <= 20000
        && value.inventory_state?.sale?.some((item) => item.name === '馒头' && item.quantity === 1);
    }),
  ]);
  await checkpoint('08-atomic-partial-stack-purchase');
  await pointer(buyer, 'vending.close');
  await pointer(buyer, 'hud.action.inventory');
  await waitState(buyer, () => {
    const value = JSON.parse(window.xlqy_render());
    return value.window?.open?.includes('Inventory')
      && value.semantic_ids?.includes('inventory.bag.0')
      && value.inventory_state?.bag?.some((item) => item.name === '馒头' && item.quantity === 2);
  });
  await checkpoint('08b-purchased-item-visible-in-backpack');
  await pointer(seller, 'vending.toggle');
  await waitState(seller, () => JSON.parse(window.xlqy_render()).vending_state?.on_sale === false);
  await waitState(buyer, (name) => !(JSON.parse(window.xlqy_render()).vending_signs ?? [])
    .some((entry) => entry.name === name), seller.character);
  await checkpoint('09-stall-stopped');
} catch (error) {
  fatal = error;
  errors.push(error.stack ?? String(error));
  try { await checkpoint('fatal-state'); } catch (captureError) { errors.push(String(captureError)); }
} finally {
  await Promise.all([...players.values()].map((player) => player.context.close().catch(() => {})));
  await browser.close();
}

const ids = new Set(checkpoints.map((entry) => entry.id));
const sellerHovers = hoverObservations.filter((entry) => entry.role === 'seller');
const buyerHovers = hoverObservations.filter((entry) => entry.role === 'buyer');
const assertions = {
  noHarnessFailure: fatal == null,
  noBrowserErrors: errors.length === 0,
  sellerButtonsPaintedAtRest: checkpoints.some((entry) =>
    entry.id === '00-items-listed-original-seller-panel'
      && ['vending.close', 'vending.message', 'vending.toggle'].every((id) => {
        const button = entry.state.seller.buttonVisuals?.find((value) => value.id === id);
        return button?.imagePresent === true
          && button.imageAssetState === 'Loaded'
          && button.paintRect != null
          && button.hitRect != null
          && button.paint?.some((paint) => paint.asset_id === (id === 'vending.close'
            ? 'button-close' : 'button-character'));
      })
      && entry.state.seller.buttonVisuals?.find((value) => value.id === 'vending.message')?.text === '留言'
      && entry.state.seller.buttonVisuals?.find((value) => value.id === 'vending.toggle')?.text === '摆摊'),
  hoverKeepsNormalButtonFrameVisible: buttonObservations.some((entry) =>
    entry.role === 'seller' && entry.target === 'vending.toggle'
      && entry.expectedState === 'Hovered' && entry.interactionState === 'Hovered'
      && entry.imagePresent === true && entry.imageAssetState === 'Loaded'
      && entry.imagePath?.includes('button-character_f000.png') && entry.paintRect != null),
  pressedUsesPressedButtonFrame: buttonObservations.some((entry) =>
    entry.role === 'seller' && entry.target === 'vending.message'
      && entry.expectedState === 'Pressed' && entry.interactionState === 'Pressed'
      && entry.imagePresent === true && entry.imageAssetState === 'Loaded'
      && entry.imagePath?.includes('button-character_f001.png') && entry.paintRect != null),
  buyerMessageUsesOriginalGeometry: checkpoints.some((entry) => {
    if (entry.id !== '07-buyer-original-panel-and-listings') return false;
    const button = entry.state.buyer.buttonVisuals?.find((value) => value.id === 'vending.message');
    return button?.imagePresent === true && button.paintRect?.x === 11000
      && button.paintRect?.y === 36000 && button.text === '留言';
  }),
  originalSellerPanelCovered: ids.has('00-items-listed-original-seller-panel'),
  pricingAdvertisementAndStartCovered: ids.has('04-stall-started'),
  originalWorldSignVisible: checkpoints.some((entry) => entry.id === '04-stall-started'
    && entry.state.seller.localVendingSign?.background_visible
    && entry.state.seller.localVendingSign?.text_visible
    && entry.state.seller.localVendingSign?.advertisement === 'HAOHUO'
    && entry.state.seller.playerAction === '打坐'
    && entry.state.buyer.playerActors?.some((actor) => actor.name === fixtures[0].character
      && actor.has_sprite && actor.rendered_as === 'sprite')
    && entry.state.buyer.vendingSigns?.some((sign) => sign.name === fixtures[0].character
      && sign.background_visible && sign.text_visible && sign.logical_rect?.width === 119
      && sign.logical_rect?.height === 19)),
  originalWorldSignHover: checkpoints.some((entry) => entry.id === '05-original-world-sign-hover'
    && entry.state.buyer.vendingSigns?.some((sign) => sign.name === fixtures[0].character
      && sign.hovered && sign.text_color === 'yellow')),
  originalOverheadAnchorLayout: checkpoints.some((entry) => {
    if (entry.id !== '05-original-world-sign-hover') return false;
    const sign = entry.state.buyer.vendingSigns?.find((value) => value.name === fixtures[0].character);
    const actor = entry.state.buyer.playerActors?.find((value) => value.name === fixtures[0].character);
    return sign?.logical_rect?.x === 40 && sign.logical_rect.y === 211
      && actor?.overlay_name_logical_y === 231
      && actor?.overlay_life_logical_y === 243
      && actor?.overlay_life_rect?.x === 76
      && actor.overlay_life_rect.width === 48
      && actor.overlay_life_rect.height === 4
      && actor.overlay_life_rect.fill_height === 2
      && actor.overlay_life_rect.color === 'green'
      && actor.overlay_name_logical_y === sign.logical_rect.y + 20
      && actor.overlay_life_logical_y === actor.overlay_name_logical_y + 12;
  }),
  originalWorldSignRealPointerOpen: actions.some((entry) =>
    entry.worldPointerTarget === fixtures[0].character),
  originalBuyerPanelCovered: ids.has('07-buyer-original-panel-and-listings'),
  originalPurchaseInputGeometry: checkpoints.some((entry) => {
    if (entry.id !== '07b-original-purchase-input') return false;
    const nodes = entry.state.buyer.modalVisuals ?? [];
    const modal = nodes.find((node) => node.id === 'modal');
    const prompt = nodes.find((node) => node.id === 'modal.prompt');
    const input = nodes.find((node) => node.id === 'modal.input');
    const confirm = nodes.find((node) => node.id === 'modal.confirm');
    const cancel = nodes.find((node) => node.id === 'modal.cancel');
    return modal?.imagePresent === true && modal.imageAssetState === 'Loaded'
      && modal.imagePath?.includes('panel-input_f000.png')
      && modal.paintRect?.x === 30000 && modal.paintRect.y === 25000
      && modal.paintRect.width === 20100 && modal.paintRect.height === 10900
      && prompt?.rect?.x === 31500 && prompt.rect.y === 26200
      && input?.paintRect?.x === 34300 && input.paintRect.y === 28400
      && input.paintRect.width === 10800 && input.paintRect.height === 1300
      && confirm?.imagePresent === true && confirm.imageAssetState === 'Loaded'
      && confirm.imagePath?.includes('button-input_f000.png')
      && confirm.paintRect?.x === 32500 && confirm.paintRect.y === 31700
      && confirm.paintRect.width === 7400 && confirm.paintRect.height === 2000
      && cancel?.imagePresent === true && cancel.imageAssetState === 'Loaded'
      && cancel.imagePath?.includes('button-input_f000.png')
      && cancel.paintRect?.x === 40200 && cancel.paintRect.y === 31700;
  }),
  atomicPartialStackPurchaseCovered: ids.has('08-atomic-partial-stack-purchase'),
  purchaseLandsInBackpack: checkpoints.some((entry) =>
    entry.id === '08-atomic-partial-stack-purchase'
      && entry.state.buyer.inventory?.cursor == null
      && entry.state.buyer.inventory?.bag?.some((item) =>
        item.name === '馒头' && item.quantity === 2)),
  purchaseVisiblyAppearsInBackpackWindow: checkpoints.some((entry) =>
    entry.id === '08b-purchased-item-visible-in-backpack'
      && entry.state.buyer.windows?.includes('Inventory')
      && entry.state.buyer.semanticIds?.includes('inventory.bag.0')
      && entry.state.buyer.inventory?.bag?.some((item) =>
        item.name === '馒头' && item.quantity === 2)),
  stopCovered: ids.has('09-stall-stopped'),
  worldSignRemovedOnStop: checkpoints.some((entry) => entry.id === '09-stall-stopped'
    && entry.state.seller.localVendingSign == null
    && !entry.state.buyer.vendingSigns?.some((sign) => sign.name === fixtures[0].character)),
  sellerFoodAndEquipmentHover: sellerHovers.length === 2 && sellerHovers.every((entry) => entry.lines.length > 1),
  buyerFoodAndEquipmentHover: buyerHovers.length === 2 && buyerHovers.every((entry) => entry.lines.length > 1),
  priceVisibleInAllHoverTooltips: hoverObservations.every((entry) => entry.lines.some((line) => line.includes('摆摊标价'))),
  realPointerRightClickAndKeyboard: actions.some((entry) => entry.button === 'right')
    && actions.filter((entry) => entry.keyboardInput != null).length >= 4,
  nativeEightHundredBySixHundredEvidence: captureContracts.length === 2
    && captureContracts.every((entry) => entry.width === 800 && entry.height === 600 && entry.devicePixelRatio === 1),
  noTextOverflow: checkpoints.every((entry) => Object.values(entry.state)
    .every((state) => state.overflow.length === 0)),
};
const passed = Object.values(assertions).every(Boolean);
const report = { schemaVersion: 1, passed, transport: 'binary FlatBuffers WebSocket',
  screenshotScale: '800x600 DPR 1', assertions, errors, actions, hoverObservations, buttonObservations,
  captureContracts, checkpoints };
await writeFile(resolve(outputDir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
const gifFrames = [
  ['00-items-listed-original-seller-panel-seller.png', 1.2],
  ['03-priced-advertised-before-start-seller.png', 1.2],
  ['04-stall-started-buyer.png', 1.4],
  ['05-original-world-sign-hover-buyer.png', 1.4],
  ['07-buyer-original-panel-and-listings-buyer.png', 1.5],
  ['07b-original-purchase-input-buyer.png', 1.5],
  ['08-atomic-partial-stack-purchase-buyer.png', 1.5],
  ['08b-purchased-item-visible-in-backpack-buyer.png', 1.5],
  ['09-stall-stopped-seller.png', 1.2],
];
const concatEscape = (path) => path.replaceAll("'", "'\\''");
const concatFile = resolve(outputDir, 'vending-flow.ffconcat');
const concatLines = ['ffconcat version 1.0'];
for (const [file, duration] of gifFrames) {
  concatLines.push(`file '${concatEscape(resolve(outputDir, file))}'`, `duration ${duration}`);
}
concatLines.push(`file '${concatEscape(resolve(outputDir, gifFrames.at(-1)[0]))}'`);
await writeFile(concatFile, `${concatLines.join('\n')}\n`);
await runFile('ffmpeg', [
  '-hide_banner', '-loglevel', 'error', '-y', '-f', 'concat', '-safe', '0', '-i', concatFile,
  '-vf', 'fps=10,scale=640:-1:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=128[p];[s1][p]paletteuse=dither=bayer',
  resolve(outputDir, 'vending-flow.gif'),
]);
const cards = checkpoints.flatMap((entry) => Object.entries(entry.state).map(([role, state]) =>
  `<article><h2>${entry.id} · ${role}</h2><a href="${state.screenshot}"><img src="${state.screenshot}" alt="${entry.id} ${role}"></a><details><summary>状态数据</summary><pre>${JSON.stringify(state, null, 2)}</pre></details></article>`)).join('\n');
const hoverCards = hoverObservations.map((entry) =>
  `<article><h2>${entry.target} · ${entry.role} · hover</h2><a href="${entry.screenshot}"><img src="${entry.screenshot}" alt="${entry.target} hover"></a><details><summary>Hover 属性</summary><pre>${JSON.stringify(entry.lines, null, 2)}</pre></details></article>`).join('\n');
const buttonCards = buttonObservations.map((entry) =>
  `<article><h2>${entry.target} · ${entry.role} · ${entry.expectedState}</h2><a href="${entry.screenshot}"><img src="${entry.screenshot}" alt="${entry.target} ${entry.expectedState}"></a><details><summary>按钮 StateView</summary><pre>${JSON.stringify(entry, null, 2)}</pre></details></article>`).join('\n');
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><base href="./"><title>摆摊双浏览器 E2E</title><style>:root{color-scheme:dark}body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.45 system-ui,sans-serif}.summary{color:${passed ? '#3fb950' : '#f85149'}}.hero{max-width:960px;margin:18px 0 28px;padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:8px}img{width:100%;height:auto;image-rendering:pixelated;background:#000}summary{cursor:pointer;color:#8b949e}pre{white-space:pre-wrap;overflow-wrap:anywhere}</style></head><body><h1>摆摊双浏览器 FlatBuffers E2E</h1><p class="summary">${passed ? 'PASS' : 'FAIL'} · 上架 → 按钮 normal/hover/pressed → 定价/广告 → 原版头顶摊牌 Hover/点击 → 原版购买输入框 → 物品进入背包 → 收摊</p><section class="hero"><h2>完整摆摊流程 GIF</h2><a href="vending-flow.gif"><img src="vending-flow.gif" alt="完整摆摊流程 GIF"></a></section><main>${cards}${hoverCards}${buttonCards}</main></body></html>`);
console.log(JSON.stringify({ passed, assertions, errors, outputDir }, null, 2));
if (!passed) process.exitCode = 1;
