import { createHash, generateKeyPairSync, sign } from 'node:crypto';
import { createReadStream, existsSync, readFileSync, statSync } from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

describe('15 · Pre-Login Outdated Version Gate & Differential Online Hot-Update', () => {
  const harness = new MobileDeviceHarness();
  let updateServer: http.Server | null = null;
  let updatePort = 0;
  let servedReleaseTag = 'xlqy@0.99.0+hotfix1';
  let testPckPubHex = '';
  let servedPckRelPath = '';
  let servedPckBytes = Buffer.alloc(0);
  let servedPckMeta = '';
  const requestCounts = new Map<string, number>();

  beforeAll(async () => {
    const distWebDir = path.resolve(import.meta.dirname, '..', '..', 'dist-web');
    const apkAssetsPck = path.resolve(
      import.meta.dirname,
      '..',
      '..',
      'android/app/src/main/assets/main.pck',
    );
    const kp = generateKeyPairSync('ed25519');
    const spkiDer = kp.publicKey.export({ type: 'spki', format: 'der' }) as Buffer;
    testPckPubHex = spkiDer.subarray(spkiDer.length - 32).toString('hex');
    servedPckBytes = existsSync(apkAssetsPck)
      ? readFileSync(apkAssetsPck)
      : existsSync(path.join(distWebDir, 'godot/main.pck'))
        ? readFileSync(path.join(distWebDir, 'godot/main.pck'))
        : Buffer.from('GDPC\x02\x00\x00\x00', 'binary');
    const pckSha = createHash('sha256').update(servedPckBytes).digest('hex');
    servedPckRelPath = `godot/main-${pckSha.slice(0, 16)}.pck`;
    const sigMsg = Buffer.from(
      `XLQY-GODOT-PCK-V1:${servedPckRelPath}:${servedPckBytes.length}:${pckSha}`,
      'ascii',
    );
    const sigHex = sign(null, sigMsg, kp.privateKey).toString('hex');
    servedPckMeta = `${servedPckRelPath} ${servedPckBytes.length} ${pckSha} ${testPckPubHex}:${sigHex}`;

    updateServer = http.createServer((req, res) => {
      const urlObj = new URL(req.url || '/', 'http://127.0.0.1');
      const cleanPath = decodeURIComponent(urlObj.pathname).replace(/^\/+/, '') || 'index.html';
      requestCounts.set(cleanPath, (requestCounts.get(cleanPath) ?? 0) + 1);

      if (cleanPath.includes('..')) {
        res.writeHead(403);
        res.end('Forbidden');
        return;
      }

      if (cleanPath === servedPckRelPath || cleanPath === 'godot/main.pck') {
        res.writeHead(200, {
          'Content-Type': 'application/octet-stream',
          'Cache-Control': 'public, max-age=31536000, immutable',
          'Content-Length': servedPckBytes.length,
        });
        res.end(servedPckBytes);
        return;
      }

      if (cleanPath === 'index.html') {
        const rawHtml = readFileSync(path.join(distWebDir, 'index.html'), 'utf8');
        let patchedHtml = rawHtml.replace(
          /<meta\s+name="xlqy-sentry-release"\s+content="[^"]*">/,
          `<meta name="xlqy-sentry-release" content="${servedReleaseTag}">`,
        );
        if (/<meta\s+name="xlqy-godot-pck"\s+content="[^"]*">/.test(patchedHtml)) {
          patchedHtml = patchedHtml.replace(
            /<meta\s+name="xlqy-godot-pck"\s+content="[^"]*">/,
            `<meta name="xlqy-godot-pck" content="${servedPckMeta}">`,
          );
        } else {
          patchedHtml = patchedHtml.replace(
            '</head>',
            `  <meta name="xlqy-godot-pck" content="${servedPckMeta}">\n</head>`,
          );
        }
        const bytes = Buffer.from(patchedHtml, 'utf8');
        res.writeHead(200, {
          'Content-Type': 'text/html; charset=utf-8',
          'Cache-Control': 'no-cache',
          'Content-Length': bytes.length,
        });
        res.end(bytes);
        return;
      }

      const fullPath = path.join(distWebDir, cleanPath);
      if (!existsSync(fullPath) || !statSync(fullPath).isFile()) {
        res.writeHead(404);
        res.end('Not Found');
        return;
      }
      const stat = statSync(fullPath);
      res.writeHead(200, {
        'Content-Type': 'application/octet-stream',
        'Content-Length': stat.size,
      });
      createReadStream(fullPath).pipe(res);
    });

    await new Promise<void>((resolve) => {
      updateServer!.listen(0, '127.0.0.1', () => {
        const addr = updateServer!.address();
        updatePort = typeof addr === 'object' && addr ? addr.port : 0;
        resolve();
      });
    });

    await harness.start({
      recordSlug: 'e2e_15_online_hot_update_and_version_gate',
      worldJson: {
        format: 'xlqy-test-world',
        id: 'mobile/online-hot-update-and-version-gate',
        random_seed: 261205,
        clock: { kind: 'system' },
        accounts: [
          {
            id: 'hotupd01',
            password: { kind: 'test-default' },
            characters: [
              {
                id: 'hotupd-hero',
                name: '热更侠客',
                archetype: 'fresh-character',
                profession: 'buddhist',
                gender: 'male',
                level: 35,
                ascension: 0,
                currencies: { gold: 50000 },
                location: { map: '杭州城', x: 16605, y: 6309 },
              },
            ],
          },
        ],
      },
    });
    harness.adbReverse(updatePort, updatePort);
  }, 120_000);

  afterAll(async () => {
    if (updateServer) {
      updateServer.close();
      updateServer = null;
    }
    await harness.stop();
  }, 60_000);

  it(
    'TC-15.1..15.4: blocks Login UI strictly when outdated, performs in-app differential hot-update reusing 1GB local packs, and pre-flight updates on cold launch',
    async () => {
      // ── TC-15.1: Outdated LOGIN_VERSION strictly blocks Login UI (0ms flash) ──
      await harness.launchApp({
        clearData: true,
        skipWaitLogin: true,
        intentExtras: { probe_version: '1' },
      });

      let sawAnyLoginElement = false;
      const outdatedSnap = await harness.waitUntil(
        async () => {
          const check = await harness.eval<{
            hasLoginPanel: boolean;
            hasLoginAccount: boolean;
            hasOutdatedPanel: boolean;
            reasonText: string;
            eguiNodes: number;
            gate: string;
          }>(`(() => {
            const render = window.xlqy_render ? window.xlqy_render() : null;
            return {
              hasLoginPanel: Boolean(document.querySelector('[data-hud-id="login.panel"]')),
              hasLoginAccount: Boolean(document.querySelector('[data-hud-id="login.account"]')),
              hasOutdatedPanel: Boolean(document.querySelector('[data-hud-id="version.outdated_panel"]')),
              reasonText: document.querySelector('[data-hud-id="version.reason"]')?.textContent || '',
              eguiNodes: (render?.ui_render_tree?.nodes ?? []).length,
              gate: window.__xlqyMobile?.poll(0)?.session?.versionGate || '',
            };
          })()`);
          if (check.hasLoginPanel || check.hasLoginAccount) {
            sawAnyLoginElement = true;
          }
          return check.hasOutdatedPanel ? check : null;
        },
        10_000,
        'outdated version gate panel',
        60,
      );

      expect(sawAnyLoginElement).toBe(false);
      expect(outdatedSnap.hasLoginPanel).toBe(false);
      expect(outdatedSnap.hasLoginAccount).toBe(false);
      expect(outdatedSnap.eguiNodes).toBe(0);
      expect(outdatedSnap.reasonText).toContain('过期');
      await sleep(600);

      // Double-check login inputs still never appear after settling
      const postSettleHasLogin = await harness.eval<boolean>(
        `Boolean(document.querySelector('[data-hud-id="login.panel"]') || document.querySelector('[data-hud-id="login.submit"]'))`,
      );
      expect(postSettleHasLogin).toBe(false);

      // ── TC-15.2: Stored auto-login token when outdated still blocks Login UI ─
      await harness.eval(`(() => {
        localStorage.setItem('xlqy.stored-login', '1\\nhotupd01\\n热更侠客\\n' + 'a'.repeat(64));
      })()`);
      await harness.launchApp({
        clearData: false,
        skipWaitLogin: true,
        intentExtras: { probe_version: '1' },
      });
      await harness.waitForHud('version.outdated_panel', 10_000);
      const storedLoginHasLoginUi = await harness.eval<boolean>(
        `Boolean(document.querySelector('[data-hud-id="login.panel"]'))`,
      );
      expect(storedLoginHasLoginUi).toBe(false);
      await harness.eval(`localStorage.removeItem('xlqy.stored-login')`);

      // ── TC-15.3: In-app differential hot-update from Outdated screen -> Live Reload -> Enter World ─
      requestCounts.clear();
      servedReleaseTag = 'xlqy@0.99.0+hotfix1';
      harness.adbReverse(updatePort, updatePort);

      await harness.launchApp({
        clearData: false,
        skipWaitLogin: true,
        intentExtras: {
          probe_version: '1',
          update_url: `http://127.0.0.1:${updatePort}`,
          pck_pubkey: testPckPubHex,
        },
      });

      // Wait for Outdated screen -> native XlqyHotUpdater download + Ed25519/SHA256 .pck verify -> Login screen!
      const updatedRelease = await harness.waitUntil(
        async () => {
          try {
            const state = await harness.eval<{
              hasLoginPanel: boolean;
              release: string;
              tagText: string;
              loadedPck: string;
              pckLoadedOk: boolean;
            }>(`(() => {
              const st = window.XlqyUpdater ? JSON.parse(window.XlqyUpdater.stateJson()) : {};
              return {
                hasLoginPanel: Boolean(document.querySelector('[data-hud-id="login.panel"]')),
                release: window.XlqyUpdater ? window.XlqyUpdater.currentRelease() : '',
                tagText: document.querySelector('[data-hud-id="login.release_tag"]')?.textContent || '',
                loadedPck: st.loadedPck || '',
                pckLoadedOk: Boolean(st.pckLoadedOk),
              };
            })()`);
            if (
              state.hasLoginPanel &&
              state.release === 'xlqy@0.99.0+hotfix1' &&
              state.loadedPck.endsWith('godot/main.pck')
            ) {
              return state;
            }
          } catch {
            // Re-eval on next tick
          }
          return null;
        },
        45_000,
        'hot-update activation to xlqy@0.99.0+hotfix1 with Ed25519-verified godot/main.pck',
        350,
      );

      expect(updatedRelease.release).toBe('xlqy@0.99.0+hotfix1');
      expect(updatedRelease.tagText).toContain('0.99.0+hotfix1');
      expect(requestCounts.get(servedPckRelPath) ?? 0).toBeGreaterThanOrEqual(1);

      // Verify differential efficiency: 0 requests to /assets/packs/* (1GB APK shards reused locally!)
      const packFetches = [...requestCounts.entries()].filter(([k]) =>
        k.startsWith('assets/packs/'),
      );
      expect(packFetches.length).toBe(0);
      expect(requestCounts.get('index.html') ?? 0).toBeGreaterThanOrEqual(1);

      // Log into the real 0.8.26 (LOGIN_VERSION=2) server from the hot-updated bundle and enter 杭州城!
      await harness.fillInput('login.account', 'hotupd01');
      await harness.fillInput('login.password', 'pass1234');
      await sleep(150);
      await harness.tapHud('login.submit');
      await harness.waitForHud('select.enter', 10_000);
      await harness.tapHud('select.enter');
      await harness.waitUntil(
        async () => {
          const s = await harness.snap();
          return s?.inGame && s?.hero?.map === '杭州城' ? true : null;
        },
        15_000,
        'enter 杭州城 after online hot-update',
      );
      await sleep(800);

      // ── TC-15.4: Cold-launch pre-flight native boot update (0.99.0 -> 0.99.1, 0 duplicate WASM downloads!) ─
      requestCounts.clear();
      servedReleaseTag = 'xlqy@0.99.1+hotfix2';
      harness.adbReverse(updatePort, updatePort);

      await harness.launchApp({
        clearData: false,
        skipWaitLogin: false,
        intentExtras: {
          update_url: `http://127.0.0.1:${updatePort}`,
          pck_pubkey: testPckPubHex,
        },
      });

      const preflightInfo = await harness.eval<{ release: string; tagText: string }>(`(() => ({
        release: window.XlqyUpdater ? window.XlqyUpdater.currentRelease() : '',
        tagText: document.querySelector('[data-hud-id="login.release_tag"]')?.textContent || '',
      }))()`);
      expect(preflightInfo.release).toBe('xlqy@0.99.1+hotfix2');
      expect(preflightInfo.tagText).toContain('0.99.1+hotfix2');

      // Unchanged content-addressed WASM parts from 0.99.0 were reused on-device with 0 network re-downloads!
      const wasmReDownloads = [...requestCounts.entries()].filter(([k]) => k.endsWith('.wasm'));
      expect(wasmReDownloads.length).toBe(0);
      await sleep(800);
    },
    180_000,
  );
});
