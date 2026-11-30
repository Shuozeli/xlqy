import assert from 'node:assert/strict';
import test from 'node:test';
import { actorAssetDiagnostic, actorAssetsReady, waitForActorAssets } from './actor-asset-gate.mjs';

function readyRender() {
  return {
    frame_rendered: true,
    actor_count: 2,
    actor_sprites: { loaded: 2, loading: 0, failed: 0, not_loaded: 0 },
    player: { name: '测试主角', sprite_drawn: true, frame_url: '/player.png' },
    entities: [{
      id: 'npc/1', name: '测试 NPC', kind: 'npc', has_sprite: true,
      rendered_as: 'sprite', frame_url: '/npc.png',
    }],
  };
}

test('actor gate accepts a drawn player and every loaded actor sprite', () => {
  // Arrange
  const render = readyRender();

  // Act
  const ready = actorAssetsReady(render);

  // Assert
  assert.equal(ready, true);
});

test('actor gate rejects a missing player even when an NPC loaded', () => {
  // Arrange
  const render = readyRender();
  render.player.sprite_drawn = false;

  // Act
  const ready = actorAssetsReady(render);

  // Assert
  assert.equal(ready, false);
});

test('actor gate rejects partial actor loading', () => {
  // Arrange
  const render = readyRender();
  render.actor_sprites = { loaded: 1, loading: 0, failed: 1, not_loaded: 0 };
  render.entities[0].rendered_as = 'dot';

  // Act
  const diagnostic = actorAssetDiagnostic(render);

  // Assert
  assert.equal(diagnostic.ready, false);
  assert.deepEqual(diagnostic.unavailable, [{
    id: 'npc/1', name: '测试 NPC', kind: 'npc', has_sprite: true,
    rendered_as: 'dot', frame_url: '/npc.png',
  }]);
});

test('actor gate fails immediately on a terminal asset failure', async () => {
  // Arrange
  const render = readyRender();
  render.actor_sprites = { loaded: 1, loading: 0, failed: 1, not_loaded: 0 };
  render.entities[0].rendered_as = 'dot';
  const page = {
    evaluate: async () => render,
    waitForTimeout: async () => assert.fail('terminal asset failure must not be polled'),
  };

  // Act
  const result = waitForActorAssets(page, { timeout: 100 });

  // Assert
  await assert.rejects(result, /failed before test actions.*测试 NPC.*\/npc\.png/);
});
