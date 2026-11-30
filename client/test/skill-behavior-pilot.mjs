import { execFile } from 'node:child_process';
import { copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';

import {
  launchScenarioPage,
  readRender,
  renderedFrames,
  sendConsoleCommand,
} from './scenario-review/browser.mjs';
import { createClock } from './scenario-review/clock.mjs';
import { selectSkillShard } from './skill-behavior-sharding.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const outputDir = resolve(process.env.XLQY_SKILL_PILOT_OUTPUT
  ?? resolve(here, 'artifacts/skill-behavior-pilot'));
const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const serverBase = (process.env.XLQY_SERVER_BASE ?? 'http://127.0.0.1:7003').replace(/\/$/, '');
const manifest = JSON.parse(await readFile(resolve(here, '../../assets/skills/manifest.json'), 'utf8'));
const byId = new Map(manifest.skills.map((skill) => [skill.id, skill]));
const stepMs = 20;
const screenshotStepMs = 20;
const outputScale = 1;
const execFileAsync = promisify(execFile);
const ffmpegPath = process.env.XLQY_FFMPEG_PATH ?? 'ffmpeg';
const encodeAnimations = process.env.XLQY_SKILL_PILOT_ENCODE !== '0';
const keepFrames = process.env.XLQY_SKILL_PILOT_KEEP_FRAMES !== '0';
const allSkillsMode = process.env.XLQY_SKILL_PILOT_MODE === 'all';
const requestedSkillIds = new Set((process.env.XLQY_SKILL_PILOT_IDS ?? '')
  .split(',').map((value) => value.trim()).filter(Boolean));

const pilotDeclarations = [
  ['ATTACK', 'damage', '道家/剑术/001'],
  ['LOWER', 'debuff', '道家/咒术/002'],
  ['ENHANCE', 'buff', '道家/剑术/003'],
  ['RECOVER', 'recovery', '道家/符术/002'],
  ['REBOUND', 'reflect', '道家/剑术/009'],
  ['IMMUNITY', 'immunity', '儒家/冰系/009'],
  ['RELIVE', 'revive', '道家/符术/007'],
  ['TURN', 'element-transform', '道家/符术/014'],
  ['APPEND', 'weapon-enchant', '道家/剑术/011'],
  ['SUMMON', 'summon', '道家/咒术/001'],
  ['CATCH', 'pet-capture', '生活/捕捉'],
  ['BASIC', 'passive', '道家/剑术/002'],
  ['LIVE', 'life-operation', '生活/挖矿'],
];
const behaviorByFunction = new Map([
  ['ATTACK', 'damage'], ['LOWER', 'debuff'], ['ENHANCE', 'buff'],
  ['RECOVER', 'recovery'], ['REBOUND', 'reflect'], ['IMMUNITY', 'immunity'],
  ['RELIVE', 'revive'], ['TURN', 'element-transform'],
  ['APPEND', 'weapon-enchant'], ['SUMMON', 'summon'],
  ['CATCH', 'pet-capture'], ['BASIC', 'passive'], ['LIVE', 'life-operation'],
]);
const orderedAllSkills = manifest.layout.map((entry) => byId.get(entry.skill_id))
  .filter(Boolean);
const declarationSources = allSkillsMode
  ? orderedAllSkills.map((source) => [source.func_name,
    behaviorByFunction.get(source.func_name) ?? 'unknown', source.id])
  : pilotDeclarations;
const declarationUniverseSize = declarationSources.length;
const allDeclarations = declarationSources.map(([funcName, behavior, skillId], globalIndex) => {
  const source = byId.get(skillId);
  if (!source) throw new Error(`missing skill ${skillId}`);
  const castDelayMs = Number(source.levels?.[0]?.timing?.cast_delay ?? 0) * 1_000;
  const visualDurationMs = Object.values(source.images ?? {}).reduce((total, image) =>
    total + Number(image.frames_per_direction ?? image.frames?.length ?? 0)
      * Number(image.frame_ms ?? 120), 0);
  const naturalSampleMs = Math.max(1_600, castDelayMs + visualDurationMs + 800);
  const sampleMs = Math.min(naturalSampleMs,
    Number.parseInt(process.env.XLQY_SKILL_PILOT_MAX_MS ?? String(naturalSampleMs), 10));
  const durationSeconds = Number(source.levels?.[0]?.timing?.duration ?? 0);
  const expectedPersistentVfx = funcName === 'ENHANCE' && source.move_type === 'OWNER'
    && durationSeconds > 2 && Object.hasOwn(source.images ?? {}, 'fly');
  return { globalIndex, funcName, behavior, skillId, name: source.name,
    profession: source.profession, school: source.school, target: source.target,
    moveType: source.move_type, stages: Object.keys(source.images ?? {}),
    castable: Boolean(source.castable), castDelayMs, visualDurationMs, sampleMs,
    durationSeconds, expectedPersistentVfx };
}).filter((sample) => !process.env.XLQY_SKILL_PILOT_FUNCTION
  || sample.funcName === process.env.XLQY_SKILL_PILOT_FUNCTION)
  .filter((sample) => !process.env.XLQY_SKILL_PILOT_ID
    || sample.skillId === process.env.XLQY_SKILL_PILOT_ID)
  .filter((sample) => requestedSkillIds.size === 0 || requestedSkillIds.has(sample.skillId));
const declarationOffset = Number.parseInt(process.env.XLQY_SKILL_PILOT_OFFSET ?? '0', 10);
const declarationLimit = Number.parseInt(process.env.XLQY_SKILL_PILOT_LIMIT
  ?? String(allSkillsMode ? allDeclarations.length : 13), 10);
const candidates = allDeclarations.slice(declarationOffset, declarationOffset + declarationLimit);
const shardTotal = Number.parseInt(process.env.XLQY_SKILL_PILOT_SHARD_TOTAL ?? '1', 10);
const shardIndex = Number.parseInt(process.env.XLQY_SKILL_PILOT_SHARD_INDEX ?? '0', 10);
const shard = selectSkillShard(candidates, shardIndex, shardTotal);
const declarations = shard.skills;

const escapeHtml = (value) => String(value).replaceAll('&', '&amp;')
  .replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const slugWidth = allSkillsMode ? 3 : 2;
const slug = (_index, sample) => `${String(sample.globalIndex + 1).padStart(slugWidth, '0')}-${sample.funcName.toLowerCase()}`;

await rm(outputDir, { recursive: true, force: true });
await mkdir(outputDir, { recursive: true });
const results = [];
console.log(`skill shard ${shardIndex + 1}/${shardTotal}: ${declarations.length} skills, ${shard.weight} estimated frames`);

for (const [index, sample] of declarations.entries()) {
  const sampleDir = resolve(outputDir, slug(index, sample));
  const expectedFixtureProfession = sample.profession === '生活' ? '道家' : sample.profession;
  await mkdir(sampleDir, { recursive: true });
  const session = await launchScenarioPage(baseUrl, `skill-pilot-${sample.funcName.toLowerCase()}`);
  const { browser, page, cdp, errors } = session;
  const clock = createClock(page, serverBase);
  const frames = [];
  const screenshots = [];
  let target = null;
  let fixtureState = null;
  let stage = 'launch';
  try {
    stage = 'resize-output';
    // Keep the game's original 800x600 CSS layout so fixed-size widgets such
    // as the 160x120 minimap retain their intended proportions. Downscale the
    // captured surface instead of changing the layout viewport.
    await page.setViewportSize({ width: 800, height: 600 });
    await renderedFrames(page);
    stage = 'pause';
    await clock.pause();
    stage = 'setup-actors';
    await sendConsoleCommand(page, 'setupbaractors');
    await renderedFrames(page);
    await page.waitForFunction(() => {
      const entities = JSON.parse(window.xlqy_render()).entities ?? [];
      return [
        'entity/npc-spawn/debug-preview/bar-monster',
        'entity/npc-spawn/debug-preview/bar-boss',
      ].every((id) => entities.some((entity) => entity.id === id && entity.source_hp > 0));
    }, null, { timeout: 10_000 });
    stage = 'setup-skill';
    await sendConsoleCommand(page, `setupskill ${sample.skillId}`);
    await renderedFrames(page);
    await page.waitForFunction((skillId) => JSON.parse(window.xlqy_render()).combat_skill_ids
      ?.includes(skillId), sample.skillId,
    { timeout: 10_000 });
    await page.waitForFunction(({ skillId, profession, skillProfession }) => {
      const fixture = JSON.parse(window.xlqy_render()).test_character;
      const skillIds = fixture?.skill_ids ?? [];
      return fixture?.profession === profession
        && fixture.level === 90
        && fixture.asc_class === 3
        && fixture.equipped?.length === 8
        && skillIds.includes(skillId)
        && skillIds.every((id) => id.startsWith('生活/')
          || id.startsWith(`${skillProfession}/`));
    }, {
      skillId: sample.skillId,
      profession: expectedFixtureProfession,
      skillProfession: sample.profession,
    }, { timeout: 10_000 });
    if (sample.funcName === 'RELIVE') {
      stage = 'setup-relive-target';
      await page.waitForFunction(() => JSON.parse(window.xlqy_render()).entities
        ?.some((entity) => entity.kind === 'player' && entity.name === '回魂测试目标'
          && entity.source_hp === 0), null, { timeout: 10_000 });
    } else if (sample.funcName === 'CATCH') {
      stage = 'setup-capture-target';
      await page.waitForFunction(() => JSON.parse(window.xlqy_render()).entities
        ?.some((entity) => entity.name === '红蝴蝶'), null, { timeout: 10_000 });
    } else if (sample.funcName === 'RECOVER' && sample.target === 'ENTITY') {
      stage = 'setup-recovery-target';
      await page.waitForFunction(() => JSON.parse(window.xlqy_render()).entities
        ?.some((entity) => entity.kind === 'player' && entity.name === '恢复测试目标'),
      null, { timeout: 10_000 });
    }
    stage = 'read-fixture';
    const before = await readRender(page);
    const bossActors = (before.entities ?? [])
      .filter((entity) => entity.id === 'entity/npc-spawn/debug-preview/bar-boss');
    const monsterActors = (before.entities ?? [])
      .filter((entity) => entity.id === 'entity/npc-spawn/debug-preview/bar-monster');
    if (bossActors.length !== 1 || monsterActors.length !== 1) {
      errors.push(`actor fixture identity drift: bosses=${bossActors.length} monsters=${monsterActors.length}`);
    }
    fixtureState = {
      profession: before.test_character?.profession ?? null,
      level: before.test_character?.level ?? null,
      ascension: before.test_character?.asc_class ?? null,
      equipped: before.test_character?.equipped ?? [],
      skillIds: before.test_character?.skill_ids ?? [],
      bossIds: bossActors.map((entity) => entity.id),
      monsterIds: monsterActors.map((entity) => entity.id),
    };
    const wrongProfessionSkills = fixtureState.skillIds.filter((skillId) =>
      !skillId.startsWith('生活/') && !skillId.startsWith(`${sample.profession}/`));
    if (fixtureState.profession !== expectedFixtureProfession || fixtureState.level !== 90
      || fixtureState.ascension !== 3 || fixtureState.equipped.length !== 8
      || wrongProfessionSkills.length > 0) {
      errors.push(`character fixture drift: ${JSON.stringify({
        profession: fixtureState.profession,
        level: fixtureState.level,
        ascension: fixtureState.ascension,
        equipped: fixtureState.equipped.length,
        wrongProfessionSkills,
      })}`);
    }
    target = sample.funcName === 'RELIVE'
      ? (before.entities ?? []).find((entity) => entity.name === '回魂测试目标') ?? null
      : sample.funcName === 'CATCH'
        ? (before.entities ?? []).find((entity) => entity.name === '红蝴蝶') ?? null
      : sample.funcName === 'RECOVER' && sample.target === 'ENTITY'
        ? (before.entities ?? []).find((entity) => entity.name === '恢复测试目标') ?? null
      : ['ATTACK', 'LOWER'].includes(sample.funcName)
        ? (before.entities ?? []).find((entity) => entity.kind === 'enemy') ?? null
        : null;
    if (['ATTACK', 'LOWER'].includes(sample.funcName) && target && !target.has_sprite) {
      errors.push(`combat target missing sprite: ${target.id}`);
    }

    stage = 'cast';
    if (sample.funcName === 'BASIC' || sample.funcName === 'LIVE') {
      // These source functions deliberately reject the ordinary cast entry.
      // Keeping that rejection in the pilot makes the missing operation
      // driver visible instead of manufacturing a VFX event.
      await sendConsoleCommand(page, `cast ${sample.skillId}`);
    } else if ((['ATTACK', 'LOWER', 'RECOVER', 'RELIVE', 'CATCH'].includes(sample.funcName)) && target) {
      await sendConsoleCommand(page, `castat ${sample.skillId} ${target.id}`);
    } else {
      await sendConsoleCommand(page, `cast ${sample.skillId}`);
    }
    await renderedFrames(page);

    stage = 'capture';
    for (let logicalMs = 0; logicalMs <= sample.sampleMs; logicalMs += stepMs) {
      if (logicalMs > 0) await clock.advance(stepMs);
      else await renderedFrames(page);
      const render = await readRender(page);
      let file = null;
      if (logicalMs % screenshotStepMs === 0 || logicalMs === sample.sampleMs) {
        file = `frame-${String(screenshots.length).padStart(5, '0')}.png`;
        const image = await cdp.send('Page.captureScreenshot', {
          format: 'png', fromSurface: true,
          captureBeyondViewport: false, optimizeForSpeed: true,
          clip: { x: 0, y: 0, width: 800, height: 600, scale: outputScale },
        });
        await writeFile(resolve(sampleDir, file), Buffer.from(image.data, 'base64'));
        screenshots.push({ logicalMs, file });
      }
      frames.push({
        logicalMs, file,
        effects: (render.effects ?? []).filter((effect) => effect.skill_id === sample.skillId),
        presentationEvents: (render.skill_presentation_events ?? [])
          .filter((event) => event.skill_id === sample.skillId),
        statusEffects: render.status_effects ?? null,
        castPreparation: render.cast_preparation ?? null,
        player: render.player ?? null,
        authoritative: {
          player: render.player,
          status_effects: render.status_effects,
        },
        relevantEntities: (render.entities ?? []).filter((entity) =>
          entity.id === target?.id || entity.kind === 'summon'),
      });
    }
  } catch (error) {
    const diagnostics = await page.evaluate(() => ({
      state: typeof window.xlqy_state === 'function' ? window.xlqy_state() : null,
      render: typeof window.xlqy_render === 'function' ? window.xlqy_render() : null,
    })).catch((diagnosticError) => ({ diagnosticError: String(diagnosticError) }));
    errors.push(`${stage}: ${error}; diagnostics=${JSON.stringify(diagnostics)}`);
  } finally {
    await clock.resume().catch((error) => errors.push(`resume: ${error}`));
    await browser.close();
  }

  const observedPresentation = frames.some((frame) => frame.presentationEvents.length > 0);
  const observedVfx = frames.some((frame) => frame.effects.length > 0);
  const expectedActivePresentation = !['BASIC', 'LIVE'].includes(sample.funcName);
  const observedStages = [...new Set(frames.flatMap((frame) =>
    frame.effects.map((effect) => effect.stage)))].sort();
  const missingVfxStages = expectedActivePresentation
    ? sample.stages.filter((stage) => !observedStages.includes(stage))
    : [];
  const observedStatus = frames.some((frame) => frame.statusEffects?.effects
    ?.some((effect) => effect.effect_id === sample.skillId));
  const persistentFrames = frames.filter((frame) => frame.effects.some((effect) =>
    effect.playback === 'loop-while-status-active'));
  const observedPersistentVfx = persistentFrames.length > 0;
  if (screenshots.length > 0 && encodeAnimations) {
    try {
      await execFileAsync(ffmpegPath, [
        '-hide_banner', '-loglevel', 'error', '-y',
        '-framerate', String(1_000 / screenshotStepMs),
        '-i', resolve(sampleDir, 'frame-%05d.png'),
        '-vf', 'split[s0][s1];[s0]palettegen=max_colors=128[p];[s1][p]paletteuse=dither=bayer',
        resolve(sampleDir, 'animation.gif'),
      ]);
      await copyFile(
        resolve(sampleDir, screenshots[0].file),
        resolve(sampleDir, 'animation.frame-001.png'),
      );
      if (!keepFrames) {
        await Promise.all(screenshots.map(({ file }) => rm(resolve(sampleDir, file))));
      }
    } catch (error) {
      errors.push(`animation-encode:${error}`);
    }
  }
  const expectedVfx = expectedActivePresentation && sample.stages.length > 0;
  const expectedStatus = ['ENHANCE', 'REBOUND', 'IMMUNITY', 'TURN', 'APPEND']
    .includes(sample.funcName);
  if (expectedActivePresentation && !observedPresentation) {
    errors.push('missing typed skill presentation');
  }
  if (expectedVfx && missingVfxStages.length > 0) {
    errors.push(`missing VFX stages: ${missingVfxStages.join(',')}`);
  }
  if (expectedStatus && !observedStatus) {
    errors.push('missing status effect');
  }
  if (sample.expectedPersistentVfx && !observedPersistentVfx) {
    errors.push('missing persistent owner-attached VFX');
  }
  if (sample.expectedPersistentVfx) {
    const statusFrames = frames.filter((frame) => frame.statusEffects?.effects
      ?.some((effect) => effect.effect_id === sample.skillId));
    if (statusFrames.some((frame) => !frame.effects.some((effect) =>
      effect.playback === 'loop-while-status-active'))) {
      errors.push('persistent owner-attached VFX dropped while status remained active');
    }
  }
  const drawnCastFrames = frames.flatMap((frame) => {
    const frameUrl = frame.player?.frame_url;
    if (!frameUrl) return [];
    const url = new URL(frameUrl, baseUrl);
    if (url.searchParams.get('a') !== '法术') return [];
    const drawnFrame = Number.parseInt(url.searchParams.get('f') ?? '', 10);
    return Number.isFinite(drawnFrame) ? [drawnFrame] : [];
  });
  const castFrameContinuity = {
    drawnFrames: [...new Set(drawnCastFrames)],
    neverMovesBackward: drawnCastFrames.every((frame, index) =>
      index === 0 || frame >= drawnCastFrames[index - 1]),
  };
  if (!castFrameContinuity.neverMovesBackward) {
    errors.push(`cast actor frame moved backward: ${drawnCastFrames.join(',')}`);
  }
  const sourceCastAnimation = (() => {
    if (sample.castDelayMs <= 0) return { required: false };
    const holds = frames.filter((frame) => frame.player?.action_phase === 'preparing-hold');
    const holdFrames = [...new Set(holds.map((frame) => frame.player.action_frame))];
    const tails = frames.filter((frame) => frame.player?.action_phase === 'release-tail');
    const tailFrames = tails.map((frame) => frame.player.action_frame);
    const tailIsStrictlyForward = tailFrames.every((frame, index) =>
      index === 0 || frame >= tailFrames[index - 1]);
    const lastTailIndex = frames.findLastIndex((frame) =>
      frame.player?.action_phase === 'release-tail');
    const returnsToStand = lastTailIndex >= 0 && frames.slice(lastTailIndex + 1)
      .some((frame) => frame.player?.action === '站立');
    return {
      required: true,
      holdSamples: holds.length,
      holdFrames,
      tailFrames: [...new Set(tailFrames)],
      heldSingleFrame: holds.length > 1 && holdFrames.length === 1,
      tailIsStrictlyForward,
      returnsToStand,
      passed: holds.length > 1 && holdFrames.length === 1
        && tailFrames.length > 0 && tailIsStrictlyForward && returnsToStand,
    };
  })();
  if (sourceCastAnimation.required && !sourceCastAnimation.passed) {
    errors.push(`source-cast-animation:${JSON.stringify(sourceCastAnimation)}`);
  }
  const result = {
    ...sample,
    sampleMs: sample.sampleMs,
    stepMs,
    frameCount: frames.length,
    screenshotCount: screenshots.length,
    screenshots,
    target: target && { id: target.id, name: target.name },
    fixtureState,
    observedPresentation,
    observedVfx,
    observedStages,
    missingVfxStages,
    observedStatus,
    expectedActivePresentation,
    expectedVfx,
    expectedStatus,
    expectedPersistentVfx: sample.expectedPersistentVfx,
    observedPersistentVfx,
    persistentFrameCount: persistentFrames.length,
    castFrameContinuity,
    sourceCastAnimation,
    errors: [...new Set(errors)],
    passed: frames.length === sample.sampleMs / stepMs + 1
      && errors.length === 0
      && (!expectedActivePresentation || observedPresentation)
      && (!expectedVfx || missingVfxStages.length === 0)
      && (!expectedStatus || observedStatus),
    frames,
  };
  await writeFile(resolve(sampleDir, 'trace.json'), `${JSON.stringify(result, null, 2)}\n`);
  results.push(result);
  console.log(`${sample.globalIndex + 1}/${declarationUniverseSize} ${sample.skillId} ${sample.funcName}: frames=${frames.length} presentation=${observedPresentation} vfx=${observedVfx} status=${observedStatus} errors=${errors.length}`);
}

const passed = results.every((result) => result.passed);
const summary = {
  generatedAt: new Date().toISOString(),
  sampleCount: results.length,
  totalFrames: results.reduce((total, result) => total + result.frameCount, 0),
  sampling: { stepMs, screenshotStepMs, outputScale },
  passed,
  results: results.map(({ frames: _frames, ...result }) => result),
};
await writeFile(resolve(outputDir, 'summary.json'), `${JSON.stringify(summary, null, 2)}\n`);

const cards = results.map((result, index) => {
  const dir = slug(index, result);
  const frameFiles = result.screenshots.map((frame) => `${dir}/${frame.file}`);
  const frameTimes = result.screenshots.map((frame) => frame.logicalMs);
  const frameControls = allSkillsMode ? '' : `<input type="range" min="0" max="${Math.max(0, frameFiles.length - 1)}" value="0">
    <button type="button" class="frames">逐帧播放</button><output>t=0ms</output>`;
  return `<article class="${result.passed ? 'pass' : 'fail'}" data-function="${escapeHtml(result.funcName)}" data-profession="${escapeHtml(result.profession)}" data-frames='${escapeHtml(JSON.stringify(allSkillsMode ? [] : frameFiles))}' data-times='${escapeHtml(JSON.stringify(allSkillsMode ? [] : frameTimes))}'>
    <h2>${result.globalIndex + 1}. ${escapeHtml(result.name)}</h2>
    <p><code>${escapeHtml(result.skillId)}</code> · ${escapeHtml(result.profession)}/${escapeHtml(result.school)} · ${escapeHtml(result.funcName)} · ${escapeHtml(result.moveType)}</p>
    <img class="animation" src="${dir}/animation.frame-001.png" data-animation="${dir}/animation.gif" loading="lazy" alt="${escapeHtml(result.name)} 20ms animation">
    <button type="button" class="animation-toggle">播放动图</button>
    ${frameControls}
    <p>读条 ${result.castDelayMs}ms · 采集 ${result.sampleMs}ms · typed presentation=${result.observedPresentation} · VFX=${result.observedVfx} [${escapeHtml(result.observedStages.join('+') || 'none')}] · missing=[${escapeHtml(result.missingVfxStages.join('+') || 'none')}] · status icon=${result.observedStatus} · 20ms frames=${result.frameCount}</p>
    ${result.errors.length ? `<pre>${escapeHtml(result.errors.join('\n'))}</pre>` : ''}
    <p><a href="${dir}/trace.json">typed frame trace</a></p>
  </article>`;
}).join('\n');

const completeSkillsReport = allSkillsMode && results.length === declarationUniverseSize;
const reportTitle = completeSkillsReport
  ? 'XLQY 166 技能连续帧审核'
  : `XLQY ${results.length} 技能连续帧样片`;
const filters = completeSkillsReport ? `<nav class="filters"><button data-filter="all">全部 166</button>${['儒家', '道家', '释家', '生活'].map((profession) => `<button data-filter="profession:${profession}">${profession}</button>`).join('')}${[...new Set(results.map((result) => result.funcName))].map((funcName) => `<button data-filter="function:${funcName}">${funcName}</button>`).join('')}</nav>` : '';
await writeFile(resolve(outputDir, 'index.html'), `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${reportTitle}</title><style>
:root{color-scheme:dark}body{max-width:1500px;margin:24px auto;padding:0 20px 60px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}.gate,article{border:1px solid #30363d;border-radius:10px;background:#161b22;padding:14px}.filters{position:sticky;top:0;z-index:2;padding:8px;background:#0d1117;border-bottom:1px solid #30363d}.grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px}.pass{border-color:#238636}.fail{border-color:#da3633}img{display:block;width:100%;aspect-ratio:4/3;object-fit:contain;background:#000}input{width:70%}button{margin:4px;padding:5px 9px;background:#21262d;color:#e6edf3;border:1px solid #484f58;border-radius:6px;cursor:pointer}code{color:#79c0ff}pre{white-space:pre-wrap;color:#ff7b72}@media(max-width:800px){.grid{grid-template-columns:1fr}}</style>
<h1>${completeSkillsReport ? '166 个玩家技能' : `${results.length} 个指定技能`} · 20ms 连续动图</h1><p class="gate"><strong>${passed ? 'PASS' : 'PARTIAL / FAIL'}</strong> · typed 状态与 400×300 Rust/WASM 画面均每 20ms 采样；每段从按下持续到真实读条和源特效完成。原版底栏读条由 typed Preparing/Released 生命周期驱动。被动与生活技能不会伪造普通施法。</p>
<p>样片 ${results.length} 个，共 ${summary.totalFrames} 帧。<a href="summary.json">汇总状态</a></p>${filters}<main class="grid">${cards}</main>
<script>for(const filter of document.querySelectorAll('[data-filter]'))filter.onclick=()=>{const [kind,value]=filter.dataset.filter.split(':');for(const card of document.querySelectorAll('article'))card.hidden=kind!=='all'&&card.dataset[kind]!==value};for(const card of document.querySelectorAll('article')){const frames=JSON.parse(card.dataset.frames),times=JSON.parse(card.dataset.times);const img=card.querySelector('img'),range=card.querySelector('input'),out=card.querySelector('output'),frameButton=card.querySelector('.frames'),animationButton=card.querySelector('.animation-toggle');let timer=null;animationButton.onclick=()=>{const playing=img.src.endsWith('/animation.gif');img.src=playing?img.src.replace('animation.gif','animation.frame-001.png'):img.dataset.animation;animationButton.textContent=playing?'播放动图':'停止动图'};if(!range||!frameButton)continue;const show=()=>{const i=Number(range.value);img.src=frames[i]||'';out.value='t='+(times[i]??0)+'ms'};range.oninput=()=>{if(timer){clearInterval(timer);timer=null;frameButton.textContent='逐帧播放'}show()};frameButton.onclick=()=>{if(timer){clearInterval(timer);timer=null;frameButton.textContent='逐帧播放';img.src=img.dataset.animation;return}frameButton.textContent='暂停';timer=setInterval(()=>{range.value=(Number(range.value)+1)%Math.max(1,frames.length);show()},20)}};</script></html>`);

console.log(`skill behavior pilot: ${resolve(outputDir, 'index.html')}`);
if (!passed) process.exitCode = 2;
