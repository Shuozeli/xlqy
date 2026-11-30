function count(value) {
  return Number.isFinite(value) ? value : -1;
}

export function actorAssetDiagnostic(render) {
  const entities = Array.isArray(render?.entities) ? render.entities : [];
  const unavailable = entities
    .filter((entity) => entity?.has_sprite !== true || entity?.rendered_as !== 'sprite')
    .map((entity) => ({
      id: entity?.id ?? null,
      name: entity?.name ?? null,
      kind: entity?.kind ?? null,
      has_sprite: entity?.has_sprite ?? null,
      rendered_as: entity?.rendered_as ?? null,
      frame_url: entity?.frame_url ?? null,
    }));
  return {
    ready: actorAssetsReady(render),
    frame_rendered: render?.frame_rendered ?? null,
    actor_count: render?.actor_count ?? null,
    actor_sprites: render?.actor_sprites ?? null,
    player: {
      name: render?.player?.name ?? render?.hud?.name ?? null,
      sprite_drawn: render?.player?.sprite_drawn ?? null,
      frame_url: render?.player?.frame_url ?? null,
    },
    unavailable,
  };
}

export function actorAssetsReady(render) {
  const total = count(render?.actor_count);
  const sprites = render?.actor_sprites;
  return render?.frame_rendered === true
    && render?.player?.sprite_drawn === true
    && total > 0
    && count(sprites?.loaded) === total
    && count(sprites?.loading) === 0
    && count(sprites?.failed) === 0
    && count(sprites?.not_loaded) === 0;
}

export async function waitForActorAssets(page, options = {}) {
  const timeout = options.timeout
    ?? Number.parseInt(process.env.XLQY_READY_TIMEOUT_MS ?? '90000', 10);
  const pollMilliseconds = options.pollMilliseconds ?? 100;
  const label = options.label ?? 'game E2E actor asset gate';
  const deadline = Date.now() + timeout;
  let lastRender = null;

  while (Date.now() < deadline) {
    try {
      lastRender = await page.evaluate(() => JSON.parse(window.xlqy_render()));
    } catch {
      lastRender = null;
    }
    if (actorAssetsReady(lastRender)) return lastRender;

    const failed = count(lastRender?.actor_sprites?.failed);
    if (failed > 0) {
      throw new Error(`${label} failed before test actions: ${JSON.stringify(actorAssetDiagnostic(lastRender))}`);
    }
    await page.waitForTimeout(pollMilliseconds);
  }

  throw new Error(`${label} did not become ready within ${timeout}ms; no test actions were run: ${JSON.stringify(actorAssetDiagnostic(lastRender))}`);
}
