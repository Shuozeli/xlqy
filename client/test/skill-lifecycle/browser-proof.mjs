import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  launchScenarioPage,
  readRender,
  renderedFrames,
  sendConsoleCommand,
} from '../scenario-review/browser.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const outputDir = resolve(process.env.XLQY_PHASE5_OUTPUT
  ?? resolve(here, '../artifacts/semantic-test-phase-5'));
const baseUrl = process.env.XLQY_REVIEW_URL ?? 'http://127.0.0.1:8894/';
const manifest = JSON.parse(await readFile(resolve(here, '../../../assets/skills/manifest.json'), 'utf8'));

await mkdir(outputDir, { recursive: true });
const session = await launchScenarioPage(baseUrl, 'semantic-skill-lifecycle');
const { browser, page, cdp, errors, consoleLines } = session;
let proof;

try {
  const before = await readRender(page);
  const learned = new Set(before.combat_skill_ids ?? []);
  const selected = manifest.skills.find((skill) =>
    learned.has(skill.id)
      && skill.castable
      && ['ATTACK', 'LOWER'].includes(skill.func_name)
      && skill.images?.explode);
  if (!selected) throw new Error(`no learned offensive skill with explode: ${JSON.stringify([...learned])}`);
  const skillId = selected.id;
  await sendConsoleCommand(page, `upskill ${skillId}`);
  await page.waitForTimeout(250);
  await renderedFrames(page);
  await sendConsoleCommand(page, `assignskill ${skillId} 0`);
  await page.waitForTimeout(250);
  await renderedFrames(page);
  const previewTemplateId = 'npc-template/npc-list/七彩锦鸡';
  const previewEntityId = 'entity/npc-spawn/debug-preview/actor';
  await sendConsoleCommand(page, `previewactor ${previewTemplateId}`);
  await page.waitForFunction((expectedId) => {
    const render = JSON.parse(window.xlqy_render());
    return (render.entities ?? []).some((entity) =>
      entity.id === expectedId && entity.kind === 'enemy');
  }, previewEntityId, { timeout: 10_000 });
  await renderedFrames(page);
  const withTarget = await readRender(page);
  const target = (withTarget.entities ?? []).find((entity) => entity.id === previewEntityId);
  if (!target) throw new Error(`typed debug target did not become visible for ${skillId}`);
  const priorCastIds = new Set((withTarget.skill_presentation_events ?? [])
    .filter((event) => event.skill_id === skillId)
    .map((event) => event.cast_id));
  await sendConsoleCommand(page, `castat ${skillId} ${target.id}`);

  let render;
  let castId;
  for (let step = 0; step < 80; step += 1) {
    await page.waitForTimeout(25);
    await renderedFrames(page);
    render = await readRender(page);
    const released = (render.skill_presentation_events ?? []).find((event) =>
      event.skill_id === skillId
      && event.kind === 'released'
      && !priorCastIds.has(event.cast_id));
    if (released) castId = released.cast_id;
    if (castId && (render.skill_presentation_events ?? []).some((event) =>
      event.cast_id === castId && event.kind === 'retired')) break;
  }
  if (!castId) throw new Error(`no new typed Released event reached the browser: ${JSON.stringify({
    events: render?.skill_presentation_events,
    effects: render?.effects,
    presentation_errors: render?.presentation_errors,
    selected_skill: skillId,
    selected_target: target,
    console: consoleLines.filter((line) => /skill|action|unhandled|fail|reject/i.test(line.text)).slice(-50),
  })}`);
  const lifecycle = (render.skill_presentation_events ?? [])
    .filter((event) => event.cast_id === castId);
  const released = lifecycle.find((event) => event.kind === 'released');
  const retired = lifecycle.find((event) => event.kind === 'retired');
  if (!retired) throw new Error(`cast ${castId} never received authoritative Retired`);
  if ((render.presentation_errors ?? []).length > 0) {
    throw new Error(`presentation errors: ${render.presentation_errors.join(', ')}`);
  }
  const explode = (render.effects ?? []).find((effect) =>
    effect.cast_id === castId
    && effect.geometry_phase === retired.geometry_phase
    && effect.stage === 'explode');
  if (!explode) throw new Error('Retired(explode=true) did not produce an explode render node');
  if (explode.world_position[0] !== retired.retire[0]
      || explode.world_position[1] !== retired.retire[1]) {
    throw new Error(`explode position ${explode.world_position} != retire ${retired.retire}`);
  }
  const image = await cdp.send('Page.captureScreenshot', {
    format: 'png', fromSurface: true,
    captureBeyondViewport: false, optimizeForSpeed: true,
  });
  await writeFile(resolve(outputDir, 'browser-proof.png'), Buffer.from(image.data, 'base64'));
  proof = {
    passed: true,
    skill_id: skillId,
    cast_id: castId,
    released,
    retired,
    rendered_effect: explode,
    assertions: {
      flatbuffers_released_received: true,
      flatbuffers_retired_received: true,
      same_cast_identity: released.cast_id === retired.cast_id,
      authoritative_retire_position_used: true,
      no_presentation_errors: true,
    },
    browser_errors: [...new Set(errors)],
  };
  if (proof.browser_errors.length > 0) throw new Error(proof.browser_errors.join('; '));
} finally {
  await browser.close();
}

await writeFile(resolve(outputDir, 'browser-proof.json'), `${JSON.stringify(proof, null, 2)}\n`);
console.log(`phase 5 browser proof: ${resolve(outputDir, 'browser-proof.json')}`);
