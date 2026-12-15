import { isMusicSwitchAbort } from './task-lifecycle.mjs';
import { chromium } from 'playwright';
import { installCdpTargetFilter } from './cdp-target-filter.mjs';

installCdpTargetFilter();
import {
  actorAssetDiagnostic,
  actorAssetsReady,
  waitForActorAssets,
} from '../e2e/actor-asset-gate.mjs';

export function isScenarioRenderReady(render) {
  return render?.frame_rendered === true
    && Number.isFinite(render?.camera?.player_x)
    && typeof render?.map_name === 'string'
    && render.map_name.length > 0
    && render?.map?.name === render.map_name
    && render?.map?.ready === true
    && render?.map?.background?.ready === true
    && (render?.map?.background?.expected ?? 0) > 0
    && render?.map?.background?.loaded === render?.map?.background?.expected
    && ((render?.map?.visible_ground_objects ?? 0) + (render?.map?.visible_scene_objects ?? 0)) > 0
    && (render?.map?.textures?.loaded ?? 0) > 0
    && (render?.map?.textures?.failed ?? 0) === 0
    && (render?.map?.textures?.not_loaded ?? 0) === 0
    && actorAssetsReady(render);
}

export function scenarioReadinessDiagnostic(render) {
  return {
    ready: isScenarioRenderReady(render),
    frame_rendered: render?.frame_rendered ?? null,
    player_x: render?.camera?.player_x ?? null,
    map_name: render?.map_name ?? null,
    rendered_map_name: render?.map?.name ?? null,
    map_ready: render?.map?.ready ?? null,
    background: {
      ready: render?.map?.background?.ready ?? null,
      expected: render?.map?.background?.expected ?? null,
      loaded: render?.map?.background?.loaded ?? null,
    },
    visible_ground_objects: render?.map?.visible_ground_objects ?? null,
    visible_scene_objects: render?.map?.visible_scene_objects ?? null,
    textures: {
      loaded: render?.map?.textures?.loaded ?? null,
      loading: render?.map?.textures?.loading ?? null,
      failed: render?.map?.textures?.failed ?? null,
      not_loaded: render?.map?.textures?.not_loaded ?? null,
    },
    sprites_ready: render?.sprites_ready ?? null,
    actor_count: render?.actor_count ?? null,
    actor_sprites: render?.actor_sprites ?? null,
    actor_asset_gate: actorAssetDiagnostic(render),
  };
}

export async function waitForScenarioReady(page) {
  const timeout = Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
  await page.waitForFunction(() => window.xlqy_ready === true, null, { timeout });
  await waitForActorAssets(page, { timeout, label: 'scenario E2E actor asset gate' });
  const deadline = Date.now() + timeout;
  let lastRender = null;
  while (Date.now() < deadline) {
    try {
      lastRender = await page.evaluate(() => JSON.parse(window.xlqy_render()));
      if (isScenarioRenderReady(lastRender)) break;
    } catch {
      lastRender = null;
    }
    await page.waitForTimeout(100);
  }
  if (!isScenarioRenderReady(lastRender)) {
    throw new Error(`drawable scenario render did not become ready within ${timeout}ms; readiness=${JSON.stringify(scenarioReadinessDiagnostic(lastRender))}`);
  }
  await page.waitForFunction(() => document.getElementById('boot') === null, null, { timeout: 15_000 });
  await page.evaluate(() => window.xlqy_debug?.(true));
}

export function buildScenarioUrl(baseUrl, scenarioId, identity = {}, env = process.env) {
  const unique = `${Date.now()}-${scenarioId}`;
  const url = new URL(baseUrl);
  // A Trunk-only review route intentionally contains just index/JS/WASM.  Keep
  // its static runtime assets independent so the scenario harness can test the
  // exact client under review without pretending that a thin dist is a closed
  // deployment package.
  url.searchParams.set(
    'asset-base',
    identity.assetBase ?? env.XLQY_SCENARIO_ASSET_BASE ?? env.XLQY_STATIC_ASSET_BASE ?? baseUrl.replace(/\/$/, ''),
  );
  url.searchParams.set('account', identity.account
    ?? env.XLQY_SCENARIO_ACCOUNT ?? `scenario-${unique}`);
  url.searchParams.set('password', identity.password ?? env.XLQY_SCENARIO_PASSWORD ?? 'dev');
  url.searchParams.set('char', identity.character
    ?? env.XLQY_SCENARIO_CHAR ?? `测${String(Date.now()).slice(-7)}`);
  url.searchParams.set('profession', identity.profession
    ?? env.XLQY_SCENARIO_PROFESSION ?? '2');
  url.searchParams.set('debug-simulation', '1');
  // The client follows the browser language since 1c898639f; the scenarios
  // read Chinese source text, so the page locale is fixed unless overridden.
  url.searchParams.set('locale', identity.locale ?? env.XLQY_SCENARIO_LOCALE ?? 'zh');
  // 界面缩放 (decision 37): a run-only UI scale for contract runs at 80/120%.
  if (env.XLQY_SCENARIO_UI_SCALE) {
    url.searchParams.set('ui-scale', env.XLQY_SCENARIO_UI_SCALE);
  }
  if (env.XLQY_SCENARIO_WS_URL) {
    url.searchParams.set('ws-url', env.XLQY_SCENARIO_WS_URL);
  }
  if (env.XLQY_SCENARIO_SERVER_HTTP_BASE) {
    url.searchParams.set('server-http-base', env.XLQY_SCENARIO_SERVER_HTTP_BASE);
  }
  return url;
}

export async function launchScenarioPage(baseUrl, scenarioId, identity = {}) {
  const cdpUrl = process.env.XLQY_CDP_URL;
  const hardwareBrowser = process.env.XLQY_HARDWARE_BROWSER === '1';
  const browser = cdpUrl
    ? await chromium.connectOverCDP(cdpUrl)
    : await chromium.launch({
      headless: process.env.XLQY_BROWSER_VISIBLE !== '1',
      executablePath: process.env.XLQY_CHROMIUM_PATH || undefined,
      args: hardwareBrowser
        ? ['--no-sandbox']
        : ['--no-sandbox', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
    });
  const context = await browser.newContext({
    viewport: { width: 800, height: 600 },
    deviceScaleFactor: 1,
  });
  const page = await context.newPage();
  const errors = [];
  const consoleLines = [];
  page.on('console', (message) => {
    consoleLines.push({ type: message.type(), text: message.text() });
    // Chromium also emits this URL-less console line for every HTTP failure.
    // The response listener below records the same failure with its exact URL,
    // which lets the runner distinguish an audited on-foot /path 422 followed
    // by successful mount fallback from a real missing or broken resource.
    if (message.type() === 'error'
      && !message.text().startsWith('Failed to load resource: the server responded with a status of ')) {
      errors.push(message.text());
    }
  });
  page.on('requestfailed', (request) => {
    // A skill sound still streaming when the scenario reconnects (page
    // reload) or the audio engine drops the voice is cancelled with
    // net::ERR_ABORTED. That is not a missing or broken resource: those
    // surface as HTTP >= 400 below or as another network error.
    if (request.failure()?.errorText === 'net::ERR_ABORTED'
      && /\.(wav|mp3|ogg)$/i.test(new URL(request.url()).pathname)) {
      return;
    }
    if (isMusicSwitchAbort(request.resourceType(), request.url(), request.failure()?.errorText)) return;
    errors.push(`request failed: ${request.method()} ${request.url()}: ${request.failure()?.errorText ?? 'unknown error'}`);
  });
  page.on('response', (response) => {
    if (response.status() >= 400 && new URL(response.url()).pathname !== '/favicon.ico') {
      errors.push(`http ${response.status()}: ${response.url()}`);
    }
  });
  page.on('pageerror', (error) => errors.push(`pageerror: ${error}`));

  const url = buildScenarioUrl(baseUrl, scenarioId, identity);
  await page.goto(url.toString(), { waitUntil: 'domcontentloaded', timeout: 60_000 });
  try {
    await waitForScenarioReady(page);
  } catch (error) {
    const diagnostics = await page.evaluate(() => ({
      ready: window.xlqy_ready,
      render: typeof window.xlqy_render === 'function' ? window.xlqy_render() : null,
      state: typeof window.xlqy_state === 'function' ? window.xlqy_state() : null,
    })).catch((diagnosticError) => ({ diagnostic_error: String(diagnosticError) }));
    await context.close().catch(() => {});
    // For connectOverCDP this closes Playwright's transport, not the externally
    // managed Chrome process. Leaving it open keeps the Node runner alive.
    await browser.close();
    throw new Error(`scenario readiness failed: ${error}; ${JSON.stringify({
      url: url.toString(), diagnostics, errors, console: consoleLines.slice(-50),
    })}`);
  }
  const cdp = await page.context().newCDPSession(page);
  return {
    browser,
    context,
    page,
    cdp,
    errors,
    consoleLines,
    url: url.toString(),
  };
}

export async function reloadScenarioPage(page) {
  await page.reload({ waitUntil: 'domcontentloaded', timeout: 60_000 });
  await waitForScenarioReady(page);
}

export function readRender(page) {
  return page.evaluate(() => JSON.parse(window.xlqy_render()));
}

export function sendConsoleCommand(page, command) {
  return page.evaluate((value) => window.xlqy_cmd(value), command);
}

const frameSuppressedPages = new WeakSet();

export async function renderedFrames(page) {
  if (frameSuppressedPages.has(page)) return;
  const browserFrames = page.evaluate(() => new Promise((resolveFrame) => {
    // A two-client controlled-clock run owns one headless browser per role.
    // Chromium can occasionally suppress requestAnimationFrame for the
    // background role even with background throttling disabled.  Waiting on
    // that callback without a wall-clock escape stalls the whole chapter and
    // leaves no failed report.  Preserve the normal two-frame settle, but let
    // the next typed render/state read remain authoritative if Chromium skips
    // both callbacks.
    // Two healthy 60 Hz frames take about 33 ms. Headless Chromium may
    // throttle a non-visible page to roughly 1 Hz without suppressing rAF
    // completely, so a one-second fallback would add one wall-clock second to
    // every controlled movement tick. After 100 ms the next typed render/state
    // read is more authoritative than waiting for a presentation callback.
    const fallback = setTimeout(() => resolveFrame(false), 100);
    requestAnimationFrame(() => requestAnimationFrame(() => {
      clearTimeout(fallback);
      resolveFrame(true);
    }));
  }));
  const settled = await Promise.race([
    browserFrames,
    new Promise((resolve) => setTimeout(() => resolve(false), 500)),
  ]);
  if (!settled) frameSuppressedPages.add(page);
}
