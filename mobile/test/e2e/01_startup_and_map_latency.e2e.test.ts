import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { APP_ORIGIN, MobileDeviceHarness, sleep } from './harness';

describe('01 · Cold Startup, Asset Pack HTTP Range, 1:1 Geometry & Fast Map Load Gate', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({ recordSlug: 'e2e_01_startup_map_latency' });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-01.1..01.8: cold boots with 0 egui nodes, serves HTTP 200/206, keeps 1:1 20:9 geometry, and loads 杭州城 rapidly', async () => {
    // TC-01.1: Cold APK boot (cleared WebView cache + fresh 20MB WASM compile)
    const launchMs = await harness.launchApp({ clearData: true });
    expect(launchMs).toBeLessThan(25_000);

    // TC-01.3 (pre-game): Login background decoded & 0 PC 800x600 egui nodes
    await harness.waitUntil(
      () =>
        harness.eval<boolean>(
          `Boolean(document.querySelector('.xm-pregame-bg')?.complete && document.querySelector('.xm-pregame-bg')?.naturalWidth > 0)`,
        ),
      8_000,
      'login background image decoded',
    );
    const loginRender = await harness.renderReport();
    expect((loginRender.ui_render_tree?.nodes ?? []).length).toBe(0);

    // TC-01.2: XlqyAssetPack.kt serves both 200 OK full responses and RFC 7233 206 Partial Content
    const packCheck = await harness.eval<{
      fullStatus: number;
      rangeStatus: number;
      contentRange: string | null;
      acceptRanges: string | null;
      magic: string;
      byteLen: number;
    }>(`(async () => {
      const fullRes = await fetch("${APP_ORIGIN}/index.html");
      const res = await fetch("${APP_ORIGIN}/assets/content-index.bin", {
        headers: { Range: "bytes=0-7" },
      });
      const buf = new Uint8Array(await res.arrayBuffer());
      const magic = Array.from(buf).map((b) => String.fromCharCode(b)).join("");
      return {
        fullStatus: fullRes.status,
        rangeStatus: res.status,
        contentRange: res.headers.get("content-range"),
        acceptRanges: res.headers.get("accept-ranges"),
        magic,
        byteLen: buf.byteLength,
      };
    })()`);
    expect(packCheck.fullStatus).toBe(200);
    expect(packCheck.rangeStatus).toBe(206);
    expect(packCheck.acceptRanges).toBe('bytes');
    expect(packCheck.contentRange).toMatch(/^bytes 0-7\/\d+$/);
    expect(packCheck.byteLen).toBe(8);
    expect(packCheck.magic).toBe('XLQYWIX1');

    // TC-01.4 & TC-01.5: Register + enter 杭州城 and enforce fast map & scene load latency
    const acct = `lat${Date.now() % 1_000_000}`;
    const metrics = await harness.registerAndEnterGame({
      account: acct,
      charName: `疾风侠${Date.now() % 1000}`,
      sect: 'mage',
      female: true,
    });

    console.log(
      `[e2e:01] 杭州城 load metrics: bgReady=${metrics.bgReadyMs}ms, player=${metrics.playerReadyMs}ms, sceneVisualReady=${metrics.sceneVisualReadyMs}ms, allMapReady=${metrics.allMapReadyMs}ms`,
    );

    expect(metrics.bgReadyMs).toBeLessThan(5_000);
    expect(metrics.playerReadyMs).toBeLessThan(5_500);
    expect(metrics.sceneVisualReadyMs).toBeLessThan(5_800);
    expect(metrics.allMapReadyMs).toBeLessThan(7_200);

    await sleep(500);
    const [snap, render, geom, hud] = await Promise.all([
      harness.snap(),
      harness.renderReport(),
      harness.eval<{ vw: number; vh: number; cw: number; ch: number }>(`(() => {
        const c = document.querySelector('#game');
        const r = c ? c.getBoundingClientRect() : { width: 0, height: 0 };
        return { vw: window.innerWidth, vh: window.innerHeight, cw: r.width, ch: r.height };
      })()`),
      harness.hudMap(),
    ]);

    expect(snap.inGame).toBe(true);
    expect(snap.conn).toBe('live');
    expect(snap.reconnectMsg).toBeNull();
    expect(render.map?.name).toBe('杭州城');
    // Counted by the last drawn frame: every background tile in view is drawn
    // from its image, and none failed.
    const background = render.map?.background ?? {};
    expect(background.ready).toBe(true);
    expect(background.expected).toBeGreaterThan(0);
    expect(background.loaded).toBe(background.expected);
    expect(background.failed).toBe(0);
    // 杭州城's spawn shows buildings and props: each one in view is drawn from
    // its exported image (map files store `/png/source/image/...` references).
    // Objects decode in the background, so give the last ones a moment.
    const objects = await harness.waitUntil(
      async () => {
        const o = (await harness.renderReport()).map?.objects;
        return (o?.visible ?? 0) > 0 && o.drawn === o.visible ? o : null;
      },
      5_000,
      'every map object in view drawn',
    );
    expect(objects.failed).toBe(0);
    expect(render.map?.textures?.failed ?? 0).toBe(0);
    expect(render.asset_stream?.failures ?? 0).toBe(0);
    expect(render.asset_stream?.prefetches ?? 0).toBeGreaterThanOrEqual(2);
    expect((render.ui_render_tree?.nodes ?? []).length).toBe(0);

    // TC-01.6 & TC-01.7: 20:9 full-bleed canvas & strict 1:1 isotropic world aspect ratio
    expect(geom.vw / geom.vh).toBeGreaterThan(2.0);
    expect(Math.abs(geom.cw - geom.vw)).toBeLessThanOrEqual(2);
    expect(Math.abs(geom.ch - geom.vh)).toBeLessThanOrEqual(2);

    const wv = render.camera?.world_viewport;
    if (wv && wv.max_x > wv.min_x && wv.max_y > wv.min_y) {
      const worldRatio = (wv.max_x - wv.min_x) / (wv.max_y - wv.min_y);
      const screenRatio = geom.vw / geom.vh;
      expect(Math.abs(worldRatio - screenRatio) / screenRatio).toBeLessThan(0.03);
    }

    // TC-01.8: Unobtrusive tiny chat pill < 2.5% screen area
    const chatRect = hud['hud.chat_pill'];
    expect(chatRect).toBeDefined();
    const chatAreaPct = ((chatRect[2] * chatRect[3]) / (geom.vw * geom.vh)) * 100;
    expect(chatAreaPct).toBeLessThan(2.5);

    harness.assertNoJsExceptions();
  });
});
