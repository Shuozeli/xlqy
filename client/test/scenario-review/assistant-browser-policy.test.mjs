import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';

test('assistant browser E2E uses the dedicated Chrome CDP transport', async () => {
  // Arrange
  const source = await readFile(
    new URL('../assistant-browser-e2e.mjs', import.meta.url),
    'utf8',
  );

  // Act
  const connectsToCdp = source.includes('chromium.connectOverCDP(cdpUrl)');
  const launchesPrivateBrowser = source.includes('chromium.launch(');

  // Assert
  assert.equal(connectsToCdp, true);
  assert.equal(launchesPrivateBrowser, false);
});

test('character inventory browser E2E uses the dedicated Chrome CDP transport', async () => {
  // Arrange
  const source = await readFile(
    new URL('../character-inventory-browser-e2e.mjs', import.meta.url),
    'utf8',
  );

  // Act
  const requiresCdpUrl = source.includes('const cdpUrl = process.env.XLQY_CDP_URL;');
  const connectsToCdp = source.includes('chromium.connectOverCDP(cdpUrl)');
  const launchesPrivateBrowser = source.includes('chromium.launch(');
  // The game server no longer serves static files; assets come from the
  // static asset origin (XLQY_STATIC_ASSET_BASE).
  const usesStaticAssetOrigin = source.includes("url.searchParams.set('asset-base', staticAssetBaseUrl)");

  // Assert
  assert.equal(requiresCdpUrl, true);
  assert.equal(connectsToCdp, true);
  assert.equal(launchesPrivateBrowser, false);
  assert.equal(usesStaticAssetOrigin, true);
});
