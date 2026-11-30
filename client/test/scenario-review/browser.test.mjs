import assert from 'node:assert/strict';
import test from 'node:test';

import {
  buildScenarioUrl,
  isScenarioRenderReady,
  scenarioReadinessDiagnostic,
} from './browser.mjs';

const drawableRender = () => ({
  frame_rendered: true,
  camera: { player_x: 24955 },
  map_name: '太湖湖底',
  map: {
    name: '太湖湖底',
    ready: true,
    cells_drawn: 20,
    background: { ready: true, expected: 6, loaded: 6 },
    visible_ground_objects: 3,
    visible_scene_objects: 2,
    textures: { loaded: 12, loading: 0, failed: 0, not_loaded: 0 },
  },
  sprites_ready: 4,
  actor_count: 4,
  actor_sprites: { loaded: 4, loading: 0, failed: 0, not_loaded: 0 },
  player: { name: '场景测试', sprite_drawn: true, frame_url: '/player.png' },
  entities: [
    { id: 'npc/1', name: '甲', kind: 'npc', has_sprite: true, rendered_as: 'sprite', frame_url: '/npc-1.png' },
    { id: 'npc/2', name: '乙', kind: 'npc', has_sprite: true, rendered_as: 'sprite', frame_url: '/npc-2.png' },
    { id: 'enemy/1', name: '丙', kind: 'enemy', has_sprite: true, rendered_as: 'sprite', frame_url: '/enemy-1.png' },
  ],
});

test('scenario readiness accepts a fully loaded background with visible map objects', () => {
  assert.equal(isScenarioRenderReady(drawableRender()), true);
});

test('scenario readiness fails closed on missing, failed, or undeclared render assets', () => {
  for (const mutate of [
    (render) => { render.map.ready = false; },
    (render) => { render.map.background.ready = false; },
    (render) => { render.map.background.expected = 0; },
    (render) => { render.map.background.loaded = 5; },
    (render) => { render.map.visible_ground_objects = 0; render.map.visible_scene_objects = 0; },
    (render) => { render.map.textures.loaded = 0; },
    (render) => { render.map.textures.failed = 1; },
    (render) => { render.map.textures.not_loaded = 1; },
    (render) => { render.player.sprite_drawn = false; },
    (render) => { render.actor_sprites.loaded = 3; render.actor_sprites.failed = 1; },
    (render) => { render.map.name = '杭州'; },
  ]) {
    const render = drawableRender();
    mutate(render);
    assert.equal(isScenarioRenderReady(render), false);
  }
});

test('scenario readiness diagnostic reports each gate without retaining the render tree', () => {
  // Arrange
  const render = drawableRender();
  render.map.visible_ground_objects = 0;
  render.map.visible_scene_objects = 0;
  render.large_unrelated_tree = { payload: 'must not leak into diagnostics' };

  // Act
  const diagnostic = scenarioReadinessDiagnostic(render);

  // Assert
  assert.equal(diagnostic.ready, false);
  assert.equal(diagnostic.visible_ground_objects, 0);
  assert.equal(diagnostic.visible_scene_objects, 0);
  assert.equal('large_unrelated_tree' in diagnostic, false);
});

test('render settling remembers a page whose animation frames are suppressed', async () => {
  let evaluations = 0;
  const page = {
    evaluate: async () => {
      evaluations += 1;
      return false;
    },
  };

  const { renderedFrames } = await import('./browser.mjs');
  await renderedFrames(page);
  await renderedFrames(page);
  assert.equal(evaluations, 1);
});

test('render settling continues sampling a page that produces animation frames', async () => {
  let evaluations = 0;
  const page = {
    evaluate: async () => {
      evaluations += 1;
      return true;
    },
  };

  const { renderedFrames } = await import('./browser.mjs');
  await renderedFrames(page);
  await renderedFrames(page);
  assert.equal(evaluations, 2);
});

test('scenario URL keeps a thin client separate from its runtime asset service', () => {
  // Arrange
  const clientUrl = 'http://macbook.tailnet:9394/current-client/';
  const env = {
    XLQY_SCENARIO_ASSET_BASE: 'http://macbook.tailnet:15023',
    XLQY_SCENARIO_WS_URL: 'ws://macbook.tailnet:15023/ws',
    XLQY_SCENARIO_SERVER_HTTP_BASE: 'http://macbook.tailnet:15023',
  };

  // Act
  const url = buildScenarioUrl(clientUrl, 'entry', {
    account: 'entry-a',
    password: 'play',
    character: '入口甲',
    profession: '1',
  }, env);

  // Assert
  assert.equal(url.origin + url.pathname, clientUrl);
  assert.equal(url.searchParams.get('asset-base'), env.XLQY_SCENARIO_ASSET_BASE);
  assert.equal(url.searchParams.get('ws-url'), env.XLQY_SCENARIO_WS_URL);
  assert.equal(
    url.searchParams.get('server-http-base'),
    env.XLQY_SCENARIO_SERVER_HTTP_BASE,
  );
  assert.equal(url.searchParams.get('account'), 'entry-a');
  assert.equal(url.searchParams.get('password'), 'play');
  assert.equal(url.searchParams.get('char'), '入口甲');
  assert.equal(url.searchParams.get('profession'), '1');
});

test('scenario URL remains self-scoped only when no external asset base is configured', () => {
  // Arrange
  const clientUrl = 'http://macbook.tailnet:9394/full-runtime/';

  // Act
  const url = buildScenarioUrl(clientUrl, 'self-contained', {}, {});

  // Assert
  assert.equal(url.searchParams.get('asset-base'), clientUrl.replace(/\/$/, ''));
  assert.equal(url.searchParams.get('password'), 'dev');
  assert.equal(url.searchParams.get('debug-simulation'), '1');
});

test('scenario URL carries a run-only UI scale only when one is configured', () => {
  // Arrange
  const clientUrl = 'http://macbook.tailnet:9394/';

  // Act
  const scaled = buildScenarioUrl(clientUrl, 'scaled', {}, { XLQY_SCENARIO_UI_SCALE: '80' });
  const source = buildScenarioUrl(clientUrl, 'source', {}, {});

  // Assert: decision 37; debug pages otherwise stay at 100%.
  assert.equal(scaled.searchParams.get('ui-scale'), '80');
  assert.equal(source.searchParams.has('ui-scale'), false);
});
