import { appendFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

import {
  launchScenarioPage,
  readRender,
  reloadScenarioPage,
  sendConsoleCommand,
} from './browser.mjs';
import { createClock } from './clock.mjs';
import {
  actionKindCode,
  actionResultCode,
  correlatedNavigationDestination,
  craftStartUiCommand,
  dialogueResponseAcknowledged,
  itemUseAcknowledged,
  providerTalkAcknowledged,
  providerTalkRetryCommand,
  scriptedCombatItemPreparation,
} from './action-correlation.mjs';
import {
  canAttemptCombatRecovery,
  combatActorIsStationary,
  combatRouteTargetReady,
  combatResumeCommand,
  combatResumeAcknowledged,
  dismountRetreatSegmentDecision,
  exactTargetChaseDeadline,
  inSourceBasicAttackApproachRange,
  inSourceMagicTargetRange,
  inventoryItemObjectiveReached,
  latestTypedCombatTarget,
  mainStoryPartyCombatPolicy,
  mountToggleRefusedForNow,
  navigationDismountBlockedReason,
  observedDismountRetreatDeadline,
  navigationRecoveryStopIsUnsafe,
  partnerShouldDisengageAtStopHp,
  partyCombatOwnerDeathRetreatDestination,
  partyCombatRetreatDestination,
  partyCombatShouldAbandonTargetAfterOwnerDeaths,
  partyCombatShouldDeferPartnerDeathReturn,
  partyCombatShouldPauseForOwnerDeath,
  partyCombatShouldResumeAfterOwnerReturn,
  partyRouteShouldDeferPartnerCrossMapReturn,
  rangedOpeningApproachDestination,
  quickBarSlotForSkill,
  manaRestTarget,
  skillManaFloorAfterCast,
  rangedSkillOpeningMayFallbackToBasicAttack,
  rangedSkillMayRepeat,
  recoveryItemQuantity,
  returnCityRecoveryRetryableReason,
  returnCityReviveAcknowledged,
  typedAttackTargetsEntity,
} from './combat-control.mjs';
import {
  BAG_SLOT_COUNT,
  CRAFT_SLOT_COUNT,
  completedCraftFailure,
  containerItemQuantity,
  craftWorkflowItemQuantity,
  findContainerItemSlot,
  firstEmptyContainerSlot,
} from './craft-control.mjs';
import {
  findTaskObjective,
  hasArrivedAtRoutePoint,
  idleCombatDestination,
  implicitCombatGateReached,
  inPopulationTargetDangerRectangle,
  attackNeedsAnotherClick,
  isExpectedMountFallbackPathError,
  nearestNeighborRoute,
  objectiveReached,
  partyRouteFollowDestination,
  partyRouteRendezvousDestination,
  populationObjectiveThreatsAreAcceptable,
  populationRouteAggressors,
  populationRoutePoints,
  resolvePopulationMap,
  selectLiveEnemy,
  sourcePathNavigationTarget,
  selectPopulationObjectiveAggressor,
  selectPopulationRouteAggressor,
  selectPopulationRouteEnemy,
} from './task-lifecycle.mjs';
import {
  nextMainStoryAction,
  scriptedProviderRouteKey,
  selectUnrelocatedScriptedProviderPoint,
} from './main-story-controller.mjs';
import {
  planMainStoryRoute,
  renderedPortalChoiceLabel,
  routeRequirementFailure,
  sourcePortalDrilldownIndex,
} from './main-story-route.mjs';

const PRODUCTION_POPULATION_URL = new URL('../../../data/monsters/population_by_map.json', import.meta.url);
const FIXED_MONSTERS_URL = new URL('../../../data/monsters/by_map.json', import.meta.url);
// Movement remains client-frame/checkpoint driven even when the server clock
// advances deterministically. Keep one browser sample per source movement
// window: larger jumps spend the logical route deadline without giving the
// client enough opportunities to submit its authoritative path checkpoints.
const MAIN_STORY_ROUTE_ADVANCE_MS = Math.max(1_000, Number.parseInt(
  process.env.XLQY_MAIN_STORY_ROUTE_ADVANCE_MS ?? '1000',
  10,
));
const MAIN_STORY_REGION_PORTAL_MAX_MS = Math.max(1_200_000, Number.parseInt(
  process.env.XLQY_MAIN_STORY_REGION_PORTAL_MAX_MS ?? '6000000',
  10,
));
const MAIN_STORY_NPC_NAV_MAX_MS = Math.max(1_200_000, Number.parseInt(
  process.env.XLQY_MAIN_STORY_NPC_NAV_MAX_MS ?? '6000000',
  10,
));
const MAIN_STORY_CATALOGUE_URL = new URL(
  '../../../data/tasks/main_story_e2e_catalogue.json',
  import.meta.url,
);
const MAIN_STORY_ACQUISITION_URL = new URL(
  '../../../data/tasks/main_story_acquisition_graph.json',
  import.meta.url,
);
const MAP_INTERACTIONS_URL = new URL(
  '../../../data/maps/interactions/catalogue.json',
  import.meta.url,
);
const MOUNTS_URL = new URL('../../../data/items/mounts.json', import.meta.url);
const DIALOGUE_CHANGE_TIMEOUT_MS = Number.parseInt(
  // This is a wall-clock transport deadline, not simulated dialogue time.
  // The remote Mac/browser/server loop can take more than 30 seconds to finish
  // a FadeOut/FadeIn capability pair and deliver the next typed node under
  // host load even though it advances only a few logical milliseconds.
  process.env.XLQY_DIALOGUE_CHANGE_TIMEOUT_MS ?? '90000', 10,
);
const DIALOGUE_SETTLE_BEFORE_TICK_MS = Number.parseInt(
  process.env.XLQY_DIALOGUE_SETTLE_BEFORE_TICK_MS ?? '1000', 10,
);
let productionPopulationPromise;
let fixedMonstersPromise;
let mainStoryControllerDataPromise;
let mountDefinitionsPromise;

function readProductionPopulation() {
  productionPopulationPromise ??= readFile(PRODUCTION_POPULATION_URL, 'utf8').then(JSON.parse);
  return productionPopulationPromise;
}

function readFixedMonsters() {
  fixedMonstersPromise ??= readFile(FIXED_MONSTERS_URL, 'utf8').then(JSON.parse);
  return fixedMonstersPromise;
}

function readMainStoryControllerData() {
  mainStoryControllerDataPromise ??= Promise.all([
    readFile(MAIN_STORY_CATALOGUE_URL, 'utf8').then(JSON.parse),
    readFile(MAIN_STORY_ACQUISITION_URL, 'utf8').then(JSON.parse),
    readFile(MAP_INTERACTIONS_URL, 'utf8').then(JSON.parse),
  ]).then(([catalogue, acquisitionGraph, mapInteractions]) => ({
    catalogue,
    acquisitionGraph,
    mapInteractions,
  }));
  return mainStoryControllerDataPromise;
}

function readMountDefinitions() {
  mountDefinitionsPromise ??= readFile(MOUNTS_URL, 'utf8')
    .then(JSON.parse)
    .then((catalogue) => catalogue.mounts ?? []);
  return mountDefinitionsPromise;
}

const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);

function flatbufferTableField(bytes, table, fieldIndex) {
  const vtable = table - bytes.readInt32LE(table);
  const entry = vtable + 4 + (fieldIndex * 2);
  if (entry + 2 > vtable + bytes.readUInt16LE(vtable)) return 0;
  const offset = bytes.readUInt16LE(entry);
  return offset === 0 ? 0 : table + offset;
}

function flatbufferReference(bytes, field) {
  return field === 0 ? 0 : field + bytes.readUInt32LE(field);
}

function flatbufferString(bytes, field) {
  const start = flatbufferReference(bytes, field);
  if (start === 0) return '';
  const length = bytes.readUInt32LE(start);
  return bytes.toString('utf8', start + 4, start + 4 + length);
}

function inventoryBagSlot(bytes, frameOffset, slot) {
  const body = frameOffset + 4;
  const wrapper = body + bytes.readUInt32LE(body);
  const message = flatbufferReference(bytes, flatbufferTableField(bytes, wrapper, 1));
  const inventory = flatbufferReference(bytes, flatbufferTableField(bytes, message, 0));
  const bagVector = flatbufferReference(bytes, flatbufferTableField(bytes, inventory, 1));
  if (bagVector === 0 || slot >= bytes.readUInt32LE(bagVector)) return null;
  const element = bagVector + 4 + (slot * 4);
  const item = element + bytes.readUInt32LE(element);
  const quantityField = flatbufferTableField(bytes, item, 1);
  return {
    name: flatbufferString(bytes, flatbufferTableField(bytes, item, 0)),
    quantity: quantityField === 0 ? 0 : bytes.readUInt16LE(quantityField),
  };
}

function actionResult(bytes, frameOffset) {
  const body = frameOffset + 4;
  const wrapper = body + bytes.readUInt32LE(body);
  const message = flatbufferReference(bytes, flatbufferTableField(bytes, wrapper, 1));
  const quantityField = flatbufferTableField(bytes, message, 15);
  return {
    itemName: flatbufferString(bytes, flatbufferTableField(bytes, message, 14)),
    quantity: quantityField === 0 ? 0 : bytes.readUInt32LE(quantityField),
    reason: flatbufferString(bytes, flatbufferTableField(bytes, message, 17)),
  };
}

function pickNpc(render, preferredNames = [], allowedNames = []) {
  const player = { x: render.camera.player_x, y: render.camera.player_y };
  const npcs = (render.entities ?? []).filter((entity) =>
    entity.kind === 'npc' && entity.id
      && (allowedNames.length === 0 || allowedNames.includes(entity.name)));
  return npcs.sort((left, right) => {
    const preferred = (entity) => {
      const index = preferredNames.indexOf(entity.name);
      return index < 0 ? Number.MAX_SAFE_INTEGER : index;
    };
    return preferred(left) - preferred(right)
      || distance(player, { x: left.world_x, y: left.world_y })
        - distance(player, { x: right.world_x, y: right.world_y });
  })[0] ?? null;
}

export async function runScenario({ scenario, baseUrl, serverBase, outputRoot }) {
  const outputDir = resolve(outputRoot, scenario.id);
  await mkdir(outputDir, { recursive: true });
  const controllerProgressFile = resolve(outputDir, 'controller-progress.ndjson');
  await writeFile(controllerProgressFile, '');
  const session = await launchScenarioPage(baseUrl, scenario.id, scenario.primary ?? {});
  const { browser, page, cdp, errors, consoleLines } = session;
  const websocketFrames = [];
  const websocketSentFrames = [];
  await cdp.send('Network.enable');
  cdp.on('Network.webSocketFrameReceived', ({ response }) => {
    if (response?.opcode !== 2 || typeof response.payloadData !== 'string') return;
    const bytes = Buffer.from(response.payloadData, 'base64');
    const flatbufferLengths = [];
    const flatbufferTypes = [];
    const inventoryBag11 = [];
    const actionResults = [];
    let offset = 0;
    // This is test-side evidence only: a frame this summary cannot walk
    // (for example one that is not a length-prefixed batch) is recorded as
    // incomplete instead of throwing inside the CDP event handler, which
    // killed the whole run at the reconnect step.
    try {
      while (offset + 4 <= bytes.length) {
        const length = bytes.readUInt32LE(offset);
        if (length === 0 || offset + 4 + length > bytes.length) break;
        flatbufferLengths.push(length);
        const body = offset + 4;
        const table = body + bytes.readUInt32LE(body);
        const vtable = table - bytes.readInt32LE(table);
        const vtableLength = bytes.readUInt16LE(vtable);
        const discriminatorOffset = vtableLength >= 6 ? bytes.readUInt16LE(vtable + 4) : 0;
        const discriminator = discriminatorOffset === 0 ? 0 : bytes.readUInt8(table + discriminatorOffset);
        flatbufferTypes.push(discriminator);
        if (discriminator === 11) inventoryBag11.push(inventoryBagSlot(bytes, offset, 11));
        if (discriminator === 33) actionResults.push(actionResult(bytes, offset));
        offset += 4 + length;
      }
    } catch {
      offset = -1;
    }
    websocketFrames.push({
      wallMs: Date.now(),
      payloadBytes: bytes.length,
      flatbufferLengths,
      flatbufferTypes,
      inventoryBag11,
      actionResults,
      complete: offset === bytes.length,
    });
  });
  cdp.on('Network.webSocketFrameSent', ({ response }) => {
    if (response?.opcode !== 2 || typeof response.payloadData !== 'string') return;
    const bytes = Buffer.from(response.payloadData, 'base64');
    const flatbufferLengths = [];
    const flatbufferTypes = [];
    let offset = 0;
    try {
      while (offset + 4 <= bytes.length) {
        const length = bytes.readUInt32LE(offset);
        if (length === 0 || offset + 4 + length > bytes.length) break;
        flatbufferLengths.push(length);
        const body = offset + 4;
        const table = body + bytes.readUInt32LE(body);
        const vtable = table - bytes.readInt32LE(table);
        const vtableLength = bytes.readUInt16LE(vtable);
        const discriminatorOffset = vtableLength >= 6 ? bytes.readUInt16LE(vtable + 4) : 0;
        flatbufferTypes.push(
          discriminatorOffset === 0 ? 0 : bytes.readUInt8(table + discriminatorOffset),
        );
        offset += 4 + length;
      }
    } catch {
      offset = -1;
    }
    websocketSentFrames.push({
      wallMs: Date.now(),
      payloadBytes: bytes.length,
      flatbufferLengths,
      flatbufferTypes,
      complete: offset === bytes.length,
    });
  });
  const partnerSession = scenario.partner
    ? await launchScenarioPage(baseUrl, `${scenario.id}-partner`, scenario.partner)
    : null;
  const partnerPage = partnerSession?.page ?? null;
  const baseClock = createClock(page, serverBase);
  let timelineAdvanceHook = null;
  const clock = {
    ...baseClock,
    advance: (milliseconds) => timelineAdvanceHook == null
      ? baseClock.advance(milliseconds)
      : timelineAdvanceHook(milliseconds),
  };
  if (partnerPage) clock.addClient(partnerPage);
  const frames = [];
  const commands = [];
  const controllerEvents = [];
  const reuseScreenshots = process.env.XLQY_REUSE_SCENARIO_SCREENSHOT === '1';
  let cachedPrimaryScreenshot = null;
  let cachedPartnerScreenshot = null;
  const recordControllerEvent = async (event) => {
    const entry = { logicalMs, ...event };
    controllerEvents.push(entry);
    await appendFile(controllerProgressFile, `${JSON.stringify(entry)}\n`);
  };
  let logicalMs = 0;
  let clockSegment = 0;
  let selectedNpc = null;
  let expectedTaskId = scenario.expectedTaskId ?? null;
  let previousDialogueNode = null;
  let lastWalkDestination = null;
  let selectedBoss = null;
  let selectedMonster = null;
  const timelineSnapshotMs = Math.max(20, Number.parseInt(
    process.env.XLQY_MAIN_STORY_SNAPSHOT_MS ?? '20',
    10,
  ));
  const timeline20msEnabled = process.env.XLQY_MAIN_STORY_20MS_VIDEO === '1'
    || process.env.XLQY_MAIN_STORY_VIDEO === '1';
  const timelineDirectory = `timeline-${timelineSnapshotMs}ms`;
  const timeline20msDir = resolve(outputDir, timelineDirectory);
  const timeline20msFramesDir = resolve(timeline20msDir, 'frames');
  const timeline20msAdvancesFile = resolve(timeline20msDir, 'advances.ndjson');
  const timeline20msSamplesFile = resolve(timeline20msDir, 'samples.ndjson');
  let timeline20msSourceMs = 0;
  let timeline20msFrameCount = 0;
  let timeline20msExactFrameCount = 0;
  let timeline20msCompressedFrameCount = 0;
  let timeline20msPendingCompressedMs = 0;
  const timeline20msNavigationCaptureMs = Math.max(5_000, Number.parseInt(
    process.env.XLQY_MAIN_STORY_NAV_CAPTURE_MS ?? '5000',
    10,
  ));
  let timeline20msLastSignature = null;
  if (timeline20msEnabled) {
    await mkdir(timeline20msFramesDir, { recursive: true });
  }

  const timeline20msSignature = (render) => JSON.stringify({
    map: render.map_name ?? render.map?.name ?? null,
    action: render.player?.action ?? null,
    actionFrame: render.player?.action_frame ?? null,
    dialogue: render.dialogue?.node_id ?? null,
    dialogueOptions: render.dialogue?.options ?? [],
    tasks: (render.tasks ?? []).map((task) => [
      task.title,
      task.status,
      task.step_index,
      (task.objectives ?? []).map((objective) => [
        objective.kind, objective.target, objective.progress, objective.required,
      ]),
    ]),
  });

  const renderableActorKinds = new Set(['player', 'npc', 'enemy', 'pet', 'summon']);
  const failOnMissingRuntimeAsset = () => {
    const missing = errors.find((error) => /^http (?:404|410): /u.test(error));
    if (missing) {
      throw new Error(`runtime asset is missing: ${missing}`);
    }
  };
  const failOnFailedMapTexture = (render, role) => {
    const failed = Number(render.map?.textures?.failed ?? 0);
    const notLoaded = Number(render.map?.textures?.not_loaded ?? 0);
    if (failed > 0 || notLoaded > 0) {
      throw new Error(
        `${role} map textures failed to resolve: `
        + JSON.stringify(render.map?.textures ?? null),
      );
    }
  };
  const actorSpriteEvidence = (render) => {
    const actors = (render.entities ?? []).filter((entity) =>
      renderableActorKinds.has(entity.kind));
    return {
      actorCount: actors.length,
      descriptorCount: actors.filter((entity) => entity.has_sprite === true).length,
      renderedSpriteCount: actors.filter((entity) => entity.rendered_as === 'sprite').length,
      missingDescriptors: actors
        .filter((entity) => entity.has_sprite !== true)
        .map((entity) => ({ id: entity.id, name: entity.name, kind: entity.kind })),
    };
  };
  const failOnMissingActorDescriptor = (render, role) => {
    const evidence = actorSpriteEvidence(render);
    if (evidence.missingDescriptors.length > 0) {
      throw new Error(
        `${role} has renderable world entities without sprite descriptors: `
        + JSON.stringify(evidence.missingDescriptors),
      );
    }
    return evidence;
  };

  const captureTimeline20msFrame = async (kind, sourceDeltaMs, render = null) => {
    if (!timeline20msEnabled) return;
    const state = render ?? await readRender(page);
    failOnMissingRuntimeAsset();
    failOnFailedMapTexture(state, 'primary');
    const entitySprites = failOnMissingActorDescriptor(state, 'primary');
    const file = `frame-${String(timeline20msFrameCount).padStart(6, '0')}.png`;
    const screenshot = await cdp.send('Page.captureScreenshot', {
      format: 'png', fromSurface: true,
      captureBeyondViewport: false, optimizeForSpeed: true,
    });
    await writeFile(resolve(timeline20msFramesDir, file), Buffer.from(screenshot.data, 'base64'));
    const sample = {
      frame: timeline20msFrameCount,
      file: `frames/${file}`,
      kind,
      sourceMs: timeline20msSourceMs,
      sourceDeltaMs,
      outputFrameMs: timelineSnapshotMs,
      timeline: state.timeline ?? null,
      map: state.map_name ?? state.map?.name ?? null,
      entitySprites,
      player: {
        confirmed: state.player?.confirmed ?? null,
        predicted: state.player?.predicted ?? null,
        action: state.player?.action ?? null,
        actionFrame: state.player?.action_frame ?? null,
        actionPhaseMs: state.player?.action_phase_ms ?? null,
        frameUrl: state.player?.frame_url ?? null,
      },
      dialogue: state.dialogue == null ? null : {
        nodeId: state.dialogue.node_id ?? null,
        options: state.dialogue.options ?? [],
      },
      tasks: (state.tasks ?? []).map((task) => ({
        title: task.title,
        status: task.status,
        stepIndex: task.step_index,
        objectives: task.objectives ?? [],
      })),
    };
    await appendFile(timeline20msSamplesFile, `${JSON.stringify(sample)}\n`);
    timeline20msFrameCount += 1;
    if (kind === `exact-${timelineSnapshotMs}ms` || kind === 'exact-tail') {
      timeline20msExactFrameCount += 1;
    }
    else timeline20msCompressedFrameCount += 1;
    timeline20msLastSignature = timeline20msSignature(state);
  };

  if (timeline20msEnabled) {
    timelineAdvanceHook = async (milliseconds) => {
      // One-millisecond command drains and ten-millisecond acknowledgement
      // polls are transport plumbing, not visible animation samples. Keep
      // them as a single dual-clock operation so the recorder cannot starve
      // the source dialogue transaction with extra debug-clock requests.
      if (milliseconds < timelineSnapshotMs) {
        await baseClock.advance(milliseconds);
        timeline20msSourceMs += milliseconds;
        return;
      }
      const before = await readRender(page);
      const exactVisibleAction = (
        String(before.player?.action ?? '').startsWith('攻')
        || before.player?.action === '死亡'
        || Number(before.vfx_active ?? 0) > 0
        || before.screen_fade?.active === true
      );
      await appendFile(timeline20msAdvancesFile, `${JSON.stringify({
        sourceMs: timeline20msSourceMs,
        milliseconds,
        mode: exactVisibleAction ? `exact-${timelineSnapshotMs}ms` : 'compressed-navigation',
        map: before.map_name ?? before.map?.name ?? null,
        action: before.player?.action ?? null,
        dialogue: before.dialogue?.node_id ?? null,
      })}\n`);
      if (exactVisibleAction) {
        for (let elapsed = 0; elapsed < milliseconds; elapsed += timelineSnapshotMs) {
          const delta = Math.min(timelineSnapshotMs, milliseconds - elapsed);
          await baseClock.advance(delta);
          timeline20msSourceMs += delta;
          await captureTimeline20msFrame(
            delta === timelineSnapshotMs ? `exact-${timelineSnapshotMs}ms` : 'exact-tail',
            delta,
          );
        }
        timeline20msPendingCompressedMs = 0;
        return;
      }
      await baseClock.advance(milliseconds);
      timeline20msSourceMs += milliseconds;
      timeline20msPendingCompressedMs += milliseconds;
      const after = await readRender(page);
      const signature = timeline20msSignature(after);
      if (timeline20msFrameCount === 0
        || timeline20msPendingCompressedMs >= timeline20msNavigationCaptureMs
        || signature !== timeline20msLastSignature) {
        await captureTimeline20msFrame('compressed-navigation', timeline20msPendingCompressedMs, after);
        timeline20msPendingCompressedMs = 0;
      }
    };
  }

  const advanceVisibleClientTimeline = async (milliseconds, kind) => {
    if (!timeline20msEnabled) {
      await baseClock.advanceClients(milliseconds);
      logicalMs += milliseconds;
      return;
    }
    for (let elapsed = 0; elapsed < milliseconds; elapsed += timelineSnapshotMs) {
      const delta = Math.min(timelineSnapshotMs, milliseconds - elapsed);
      await baseClock.advanceClients(delta);
      logicalMs += delta;
      timeline20msSourceMs += delta;
      await captureTimeline20msFrame(
        delta === timelineSnapshotMs ? `exact-${timelineSnapshotMs}ms` : 'exact-tail',
        delta,
      );
      await appendFile(timeline20msAdvancesFile, `${JSON.stringify({
        sourceMs: timeline20msSourceMs - delta,
        milliseconds: delta,
        mode: `client-visible-${timelineSnapshotMs}ms`,
        kind,
      })}\n`);
    }
  };

  const capture = async (label) => {
    let render = await readRender(page);
    failOnMissingRuntimeAsset();
    failOnFailedMapTexture(render, 'primary');
    failOnMissingActorDescriptor(render, 'primary');
    const observability = await page.evaluate(() => {
      const parse = (read) => {
        try { return JSON.parse(read()); } catch (error) { return { parse_error: String(error) }; }
      };
      return {
        authoritative: parse(window.xlqy_state),
        uiState: parse(window.xlqy_ui_state),
        uiText: window.xlqy_ui_text(),
      };
    });
    const file = `frame-${String(frames.length).padStart(4, '0')}-${String(logicalMs).padStart(5, '0')}ms.png`;
    if (!reuseScreenshots || !cachedPrimaryScreenshot) {
      const screenshot = await cdp.send('Page.captureScreenshot', {
        format: 'png', fromSurface: true,
        captureBeyondViewport: false, optimizeForSpeed: true,
      });
      cachedPrimaryScreenshot = Buffer.from(screenshot.data, 'base64');
    }
    await writeFile(resolve(outputDir, file), cachedPrimaryScreenshot);
    let partnerFile = null;
    let partnerRender = null;
    if (partnerSession) {
      partnerRender = await readRender(partnerSession.page);
      failOnFailedMapTexture(partnerRender, 'partner');
      failOnMissingActorDescriptor(partnerRender, 'partner');
      partnerFile = `frame-${String(frames.length).padStart(4, '0')}-${String(logicalMs).padStart(5, '0')}ms-partner.png`;
      if (!reuseScreenshots || !cachedPartnerScreenshot) {
        const partnerScreenshot = await partnerSession.cdp.send('Page.captureScreenshot', {
          format: 'png', fromSurface: true,
          captureBeyondViewport: false, optimizeForSpeed: true,
        });
        cachedPartnerScreenshot = Buffer.from(partnerScreenshot.data, 'base64');
      }
      await writeFile(resolve(outputDir, partnerFile), cachedPartnerScreenshot);
    }
    frames.push({
      file,
      partnerFile,
      label,
      logicalMs,
      clockSegment,
      timeline: render.timeline ?? null,
      mapName: render.map_name ?? render.map?.name ?? null,
      map: render.map ?? null,
      assistantServer: render.assistant_server ?? null,
      assistantStatusUi: render.assistant_status_ui ?? null,
      assistantConfigUi: render.assistant_config_ui ?? null,
      camera: render.camera ?? null,
      player: render.player ?? null,
      partner: partnerRender ? {
        player: partnerRender.player ?? null,
        characterState: partnerRender.character_state ?? null,
        inventoryState: partnerRender.inventory_state ?? null,
        team: partnerRender.window?.team ?? null,
        entities: partnerRender.entities ?? [],
      } : null,
      characterState: render.character_state ?? null,
      inventoryState: render.inventory_state ?? null,
      vfxActive: render.vfx_active ?? 0,
      dialogue: render.dialogue ?? null,
      screenFade: render.screen_fade ?? null,
      tasks: render.tasks ?? [],
      taskVariables: render.task_variables ?? {},
      chat: render.chat ?? [],
      inventory: render.window?.inventory ?? null,
      authoritative: observability.authoritative,
      uiState: observability.uiState,
      uiText: observability.uiText,
      entities: (render.entities ?? []).map((entity) => ({
        id: entity.id, name: entity.name, kind: entity.kind,
        actor_class: entity.actor_class,
        rendered_as: entity.rendered_as,
        interaction: entity.interaction,
        monster_grade: entity.monster_grade,
        boss_kind: entity.boss_kind,
        world_x: entity.world_x, world_y: entity.world_y,
        screen_x: entity.screen_x, screen_y: entity.screen_y,
        overlay_name_y: entity.overlay_name_y,
        overlay_life_y: entity.overlay_life_y,
        overlay_anchor: entity.overlay_anchor,
        has_sprite: entity.has_sprite,
        frame_url: entity.frame_url,
        hp: entity.hp, source_hp: entity.source_hp,
        hp_max: entity.hp_max, hp_frac: entity.hp_frac,
      })),
      openWindows: render.window?.open ?? [],
    });
    return render;
  };

  const command = async (value) => {
    commands.push({ logicalMs, role: 'primary', channel: 'window.xlqy_cmd', value });
    await sendConsoleCommand(page, value);
    // The client clock is paused, so a bare requestAnimationFrame wait can
    // never finish. Give the ECS one deterministic millisecond to drain the
    // console queue and render the resulting local state.
    await clock.advance(1);
    logicalMs += 1;
  };

  const submitDialogueResponse = async (value, beforeNodeId) => {
    previousDialogueNode = beforeNodeId;
    commands.push({ logicalMs, role: 'primary', channel: 'window.xlqy_cmd', value });
    await page.bringToFront();
    await sendConsoleCommand(page, value);
    // DialogueResponse and controlled-clock requests both enter the source
    // task transaction. Drain browser/ECS/network turns without submitting a
    // clock mutation, otherwise a tight clock loop can starve the response.
    await clock.advanceClients(0);
    let observedFadeId = null;
    const waitForAcknowledgement = async (waitMs) => {
      let render = await readRender(page);
      const deadline = Date.now() + waitMs;
      while (Date.now() < deadline
        && !dialogueResponseAcknowledged(render, beforeNodeId)) {
        if (render.screen_fade?.active) {
          if (observedFadeId !== render.screen_fade.fade_id) {
            observedFadeId = render.screen_fade.fade_id;
            await recordControllerEvent({
              kind: 'screen-fade-capability-observed',
              interactionId: render.screen_fade.interaction_id,
              fadeId: render.screen_fade.fade_id,
              level: render.screen_fade.level,
              targetLevel: render.screen_fade.target_level,
              stepMs: render.screen_fade.step_ms,
            });
          }
          const remainingLevels = Math.abs(
            Number(render.screen_fade.level) - Number(render.screen_fade.target_level),
          );
          const remainingMs = remainingLevels * Number(render.screen_fade.step_ms);
          if (remainingMs > 0) {
            await clock.advanceClients(remainingMs);
            logicalMs += remainingMs;
            await recordControllerEvent({
              kind: 'screen-fade-client-cadence-advanced',
              fadeId: render.screen_fade.fade_id,
              remainingLevels,
              remainingMs,
            });
          }
        }
        await clock.advanceClients(0);
        await page.waitForTimeout(20);
        render = await readRender(page);
      }
      return render;
    };
    let render = await waitForAcknowledgement(DIALOGUE_SETTLE_BEFORE_TICK_MS);
    if (!dialogueResponseAcknowledged(render, beforeNodeId)) {
      await clock.advance(1);
      logicalMs += 1;
      render = await waitForAcknowledgement(DIALOGUE_CHANGE_TIMEOUT_MS);
    }
    if (!dialogueResponseAcknowledged(render, beforeNodeId)) {
      throw new Error('timed out waiting for dialogue-change');
    }
    return render;
  };

  const partnerCommand = async (value) => {
    if (!partnerPage) throw new Error('partner command requires a second browser');
    commands.push({ logicalMs, role: 'partner', channel: 'window.xlqy_cmd', value });
    await sendConsoleCommand(partnerPage, value);
    await clock.advance(1);
    logicalMs += 1;
  };

  const recoveryCommand = (render, itemName) => {
    const slot = (render.inventory_state?.bag ?? []).find((item) =>
      item.name === itemName && (item.quantity ?? 0) > 0);
    if (!slot || !Number.isInteger(slot.index)) {
      throw new Error(`no usable ${itemName} bag slot remains`);
    }
    return `use ${slot.index}`;
  };

  // Advancing the controlled server clock releases the item deadline, but the
  // HTTP clock response can win the race against the websocket transaction and
  // the client's next ECS frame. Do not submit a second medicine against that
  // still-pending source action. Settle the typed inventory/attribute response
  // at the same logical instant first; wall time here only drains transport and
  // rendering and never advances gameplay.
  const settleItemUse = async (targetPage, render, itemName, beforeQuantity) => {
    const deadline = Date.now() + 2_000;
    let latest = render;
    while (Date.now() < deadline
      && recoveryItemQuantity(latest, itemName) >= beforeQuantity) {
      await targetPage.waitForTimeout(20);
      latest = await readRender(targetPage);
    }
    if (recoveryItemQuantity(latest, itemName) < beforeQuantity) {
      // Inventory and attributes are separate typed packets from the same
      // committed transaction. Give the following packet one render turn.
      await targetPage.waitForTimeout(40);
      latest = await readRender(targetPage);
    }
    return latest;
  };

  const submitItemUseWithAck = async (
    targetPage,
    render,
    commandValue,
    expectedItemName,
    terminalEvidence = null,
  ) => {
    const beforeSeq = Number(render.last_action_seq ?? 0);
    const actionAcknowledged = (candidate) => itemUseAcknowledged(
      candidate, beforeSeq, expectedItemName,
    );
    const terminalReached = (candidate) => terminalEvidence?.(candidate) === true;
    const acknowledged = (candidate) => actionAcknowledged(candidate) || terminalReached(candidate);
    const waitForAcknowledgement = async (initial, waitMs) => {
      let candidate = initial;
      const deadline = Date.now() + waitMs;
      while (Date.now() < deadline && !acknowledged(candidate)) {
        await clock.advanceClients(0);
        await targetPage.waitForTimeout(20);
        candidate = await readRender(targetPage);
      }
      return candidate;
    };
    const sendItemUse = async () => {
      await targetPage.bringToFront();
      commands.push({
        logicalMs,
        role: targetPage === page ? 'primary' : 'partner',
        channel: 'window.xlqy_cmd',
        value: commandValue,
      });
      await sendConsoleCommand(targetPage, commandValue);
      await clock.advanceClients(0);
    };
    await sendItemUse();
    // Let the websocket input reach the server before waking the controlled
    // simulation. A clock request issued in the same turn can win the shared
    // source-script transaction lock; a stream of such requests can starve
    // the item command entirely. One delayed 1ms tick is sufficient.
    let latest = await waitForAcknowledgement(render, 150);
    if (!acknowledged(latest)) {
      await clock.advance(1);
      logicalMs += 1;
      latest = await waitForAcknowledgement(latest, 15_000);
    }
    if (!acknowledged(latest)) {
      // Background Chromium pages can postpone the console/ECS bridge during
      // a long two-character run. First foreground and drain without sending
      // a duplicate; the original typed command may already be in flight.
      await targetPage.bringToFront();
      latest = await waitForAcknowledgement(latest, 5_000);
    }
    if (!acknowledged(latest)) {
      // Only after the original command had four wall-clock seconds to settle
      // retry the same production command once. The server remains the sole
      // authority and will return either Accepted or a typed rejection.
      await sendItemUse();
      latest = await waitForAcknowledgement(latest, 150);
      if (!acknowledged(latest)) {
        await clock.advance(1);
        logicalMs += 1;
        latest = await waitForAcknowledgement(latest, 15_000);
      }
    }
    if (!acknowledged(latest)) {
      throw new Error(`item-use command was not acknowledged: ${commandValue}`);
    }
    const acceptedByTerminalEffect = terminalReached(latest);
    return {
      render: latest,
      accepted: acceptedByTerminalEffect || actionResultCode(latest.last_action) === 1,
      outcome: acceptedByTerminalEffect && !actionAcknowledged(latest)
        ? {
            result: 1,
            reason: 'authoritative-terminal-item-effect',
            item_name: expectedItemName,
          }
        : latest.last_action,
    };
  };

  const restoreZeroLifeAfterReturnCity = async ({
    targetPage,
    role,
    render,
    context,
    preferredItemName,
    eventKind,
  }) => {
    if ((render.player?.life ?? 1) > 0) {
      return { render, revived: false };
    }
    const deathMap = render.map_name;
    const beforeReviveSeq = Number(render.last_action_seq ?? 0);
    await ui(targetPage, role, 'revive');
    let restored = await waitPageUntil(
      targetPage,
      `${role} return-city revival after ${context}`,
      30_000,
      (candidate) => returnCityReviveAcknowledged(candidate, beforeReviveSeq),
    );
    const itemName = [
      preferredItemName,
      '益元丹',
      '青埃散',
      '红升散',
      '坤灵丹',
    ].find((candidate, index, names) => candidate
      && names.indexOf(candidate) === index
      && recoveryItemQuantity(restored, candidate) > 0);
    const quantityBefore = itemName == null
      ? 0
      : recoveryItemQuantity(restored, itemName);
    const recoveryAttempts = [];
    if ((restored.player?.life ?? 0) <= 0 && itemName != null) {
      // Original SpcRelive(method=0) intentionally returns to town in Stand
      // with zero life. SpcGotoReturnMap also leaves RecvUseItem's shared
      // one-second timer untouched, so an immediate typed item-cooldown is a
      // normal retry boundary. Every other rejection remains terminal.
      for (let attempt = 1; attempt <= 3
        && (restored.player?.life ?? 0) <= 0; attempt += 1) {
        const attemptQuantity = recoveryItemQuantity(restored, itemName);
        if (attemptQuantity <= 0) break;
        const itemUse = await submitItemUseWithAck(
          targetPage,
          restored,
          recoveryCommand(restored, itemName),
          itemName,
        );
        restored = itemUse.render;
        recoveryAttempts.push({
          attempt,
          accepted: itemUse.accepted,
          reason: itemUse.outcome?.reason ?? '',
          lastActionSeq: restored.last_action_seq ?? null,
        });
        if (itemUse.accepted) {
          await clock.advance(1_000);
          logicalMs += 1_000;
          restored = await readRender(targetPage);
          restored = await settleItemUse(
            targetPage,
            restored,
            itemName,
            attemptQuantity,
          );
          continue;
        }
        if (!returnCityRecoveryRetryableReason(itemUse.outcome)) break;
        await clock.advance(1_000);
        logicalMs += 1_000;
        restored = await readRender(targetPage);
      }
    }
    if ((restored.player?.life ?? 0) <= 0) {
      const outcome = recoveryAttempts.at(-1);
      throw new Error(
        `${role} return-city revival did not restore life after ${context}`
        + ` (${outcome?.reason || 'no accepted medicine'}, attempts=${recoveryAttempts.length})`,
      );
    }
    await recordControllerEvent({
      kind: eventKind,
      role,
      context,
      deathMap,
      returnMap: restored.map_name,
      life: restored.player.life,
      itemName,
      recoveryAttempts,
      consumed: Math.max(
        0,
        quantityBefore - (itemName == null
          ? 0
          : recoveryItemQuantity(restored, itemName)),
      ),
    });
    return { render: restored, revived: true, deathMap };
  };

  const resumeCombatWithAck = async (targetPage, render, target, send) => {
    const commandValue = combatResumeCommand(render, target);
    const beforeSeq = Number(render.last_action_seq ?? 0);
    const acknowledged = (candidate) => combatResumeAcknowledged(
      candidate,
      target,
      beforeSeq,
      commandValue,
    );
    await send(commandValue);
    let latest = render;
    let deadline = Date.now() + 1_000;
    while (Date.now() < deadline && !acknowledged(latest)) {
      await clock.advance(1);
      logicalMs += 1;
      await targetPage.waitForTimeout(20);
      latest = await readRender(targetPage);
    }
    if (!acknowledged(latest)) {
      // A long two-browser run can expose a delayed ECS drain. Bring the sole
      // page in this browser forward and retry the same production command;
      // target identity and all validation remain server-authoritative.
      await targetPage.bringToFront();
      await send(commandValue);
      deadline = Date.now() + 1_000;
      while (Date.now() < deadline && !acknowledged(latest)) {
        await clock.advance(1);
        logicalMs += 1;
        await targetPage.waitForTimeout(20);
        latest = await readRender(targetPage);
      }
    }
    if (!acknowledged(latest)) {
      // A 定身/眩晕 from the last swing silently refuses DoRun/DoAttack
      // (control_state.rs), and the retained approach resumes only when the
      // lock ends on the game clock. The windows above advance ~50 ms of game
      // time, so let up to 6 s pass in source ticks before giving up.
      for (let tick = 0; tick < 150 && !acknowledged(latest); tick += 1) {
        await clock.advance(40);
        logicalMs += 40;
        latest = await readRender(targetPage);
      }
    }
    if (!acknowledged(latest)) {
      const observed = (latest.entities ?? []).find((entity) => entity.id === target.id);
      throw new Error(`combat resume command was not acknowledged for ${target.id}: ${JSON.stringify({
        command: commandValue,
        target: observed ? [observed.world_x, observed.world_y, observed.hp, observed.state] : null,
        player: {
          confirmed: latest.player?.confirmed ?? null,
          predicted: latest.player?.predicted ?? null,
          moving: latest.player?.moving ?? null,
          runActive: latest.player?.run_active ?? null,
          pathWaiting: latest.player?.path_waiting ?? null,
          waypoints: latest.player?.waypoints_remaining ?? null,
          routeDestination: latest.player?.route_destination ?? null,
          lastNavigationRequest: latest.player?.last_navigation_request ?? null,
          serverMotion: latest.player?.server_motion != null,
          mounted: latest.character_state?.mounted ?? latest.player?.mounted ?? null,
          action: latest.player?.action ?? null,
        },
        lastActionSeq: latest.last_action_seq ?? null,
        lastAction: latest.last_action ?? null,
        statusEffects: latest.status_effects ?? null,
      })}`);
    }
    return latest;
  };

  const inSourceAttackRectangle = inSourceBasicAttackApproachRange;

  const ui = async (targetPage, role, value) => {
    commands.push({ logicalMs, role, channel: 'window.xlqy_ui', value });
    await targetPage.evaluate((commandValue) => window.xlqy_ui(commandValue), value);
    await clock.advance(1);
    logicalMs += 1;
  };

  const waitPageUntil = async (targetPage, description, timeoutMs, predicate) => {
    const deadline = Date.now() + timeoutMs;
    let lastChat = null;
    while (Date.now() < deadline) {
      const render = await readRender(targetPage);
      if (await predicate(render)) return render;
      lastChat = render.chat?.at(-1)?.text ?? null;
      await clock.advance(10);
      logicalMs += 10;
    }
    // The server's refusals are chat lines.
    throw new Error(`timed out waiting for ${description}; last chat line: ${lastChat}`);
  };

  const waitPageUiStateUntil = async (targetPage, description, timeoutMs, predicate) => {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      const uiState = await targetPage.evaluate(() => {
        try { return JSON.parse(window.xlqy_ui_state()); } catch { return null; }
      });
      if (uiState != null && await predicate(uiState)) return uiState;
      await clock.advance(10);
      logicalMs += 10;
    }
    throw new Error(`timed out waiting for ${description}`);
  };

  const lastMountToggleMs = new Map();
  const lastDismountablePosition = new Map();
  const toggleMountThroughHud = async (targetPage, role) => {
    const previous = lastMountToggleMs.get(role);
    if (Number.isFinite(previous)) {
      const remaining = 1_000 - (logicalMs - previous);
      if (remaining > 0) {
        await clock.advance(remaining);
        logicalMs += remaining;
      }
    }
    await ui(targetPage, role, 'mount');
    lastMountToggleMs.set(role, logicalMs);
  };

  const lastNavigationRecoveryMs = new Map();
  const recoverDuringNavigation = async (
    targetPage,
    role,
    render,
    context,
    send,
    { allowCrossMapReturn = false } = {},
  ) => {
    const restoreNavigationDeath = async (deadRender, resumeDestination) => {
      const recovered = await restoreZeroLifeAfterReturnCity({
        targetPage,
        role,
        render: deadRender,
        context,
        preferredItemName: '益元丹',
        eventKind: 'navigation-return-city-revival',
      });
      let restored = recovered.render;
      if (restored.map_name !== recovered.deathMap) {
        if (allowCrossMapReturn) {
          await recordControllerEvent({
            role,
            kind: 'navigation-return-city-deferred-to-route-controller',
            context,
            deathMap: recovered.deathMap,
            returnMap: restored.map_name,
          });
          return restored;
        }
        throw new Error(
          `${role} return-city revival changed map during ${context}: `
          + `${recovered.deathMap} -> ${restored.map_name}`,
        );
      }
      if (!await ensureMountedForNavigation(targetPage, role, restored, context)) {
        throw new Error(`${role} could not remount after return-city revival to ${context}`);
      }
      restored = await readRender(targetPage);
      if (Array.isArray(resumeDestination) && resumeDestination.length === 2) {
        await send(`walk ${resumeDestination[0]} ${resumeDestination[1]}`);
        restored = await readRender(targetPage);
      }
      return restored;
    };
    if ((render.player?.life ?? 1) <= 0) {
      return await restoreNavigationDeath(
        render,
        render.player?.last_navigation_request,
      );
    }
    if (!Number.isFinite(render.player?.life)
      || !Number.isFinite(render.player?.life_max)) return render;
    const triggerFraction = role === 'partner' ? 0.85 : 0.8;
    const triggerLife = Math.floor(render.player.life_max * triggerFraction);
    if (render.player.life > triggerLife) return render;
    if (logicalMs - (lastNavigationRecoveryMs.get(role) ?? Number.NEGATIVE_INFINITY) < 1_000) {
      return render;
    }
    // Source recovery values are 益元丹=880, 青埃散=240,
    // 红升散=150, 坤灵丹=60. Navigation must cover both the one-second
    // mount cadence and an observed hostile hit, so prefer the strongest
    // medicine that actually exists in the authoritative bag.
    const itemName = ['益元丹', '青埃散', '红升散', '坤灵丹']
      .find((candidate) => canAttemptCombatRecovery(render, candidate));
    if (!itemName) {
      throw new Error(`${role} has no recovery item while navigating to ${context}`);
    }
    const resumeDestination = render.player?.last_navigation_request;
    const wasMounted = render.character_state?.mounted === true;
    // A mounted player normally outruns a population actor.  Stopping at the
    // first low-life sample instead lets the pursuer enter its source action
    // rectangle during Stand/dismount and land again throughout the medicine
    // preparation window.  Continue only along the already-authoritative
    // destination until one complete hostile cadence has passed without a
    // hit; this is ordinary gameplay movement, not a test teleport or guard.
    let escaped = render;
    let escapeElapsedMs = 0;
    let lastDamageElapsedMs = 0;
    let escapeDamageEvents = 0;
    let escapeStable = false;
    if (wasMounted
      && Array.isArray(resumeDestination)
      && resumeDestination.length === 2) {
      let observedLife = render.player.life;
      for (; escapeElapsedMs < 6_000; escapeElapsedMs += 100) {
        await clock.advance(100);
        logicalMs += 100;
        escaped = await readRender(targetPage);
        if ((escaped.player?.life ?? 1) <= 0) {
          await recordControllerEvent({
            role,
            kind: 'navigation-recovery-aggro-escape-death',
            context,
            destination: resumeDestination,
            elapsedMs: escapeElapsedMs + 100,
            damageEvents: escapeDamageEvents,
            lifeBefore: render.player.life,
          });
          return await restoreNavigationDeath(escaped, resumeDestination);
        }
        if (escaped.player.life < observedLife) {
          observedLife = escaped.player.life;
          lastDamageElapsedMs = escapeElapsedMs + 100;
          escapeDamageEvents += 1;
        }
        if (escapeElapsedMs + 100 - lastDamageElapsedMs >= 1_500) {
          escapeStable = true;
          break;
        }
        const stillFollowingRoute = escaped.player?.moving === true
          || escaped.player?.run_active === true
          || escaped.player?.path_waiting === true
          || Number(escaped.player?.waypoints_remaining ?? 0) > 0
          || escaped.player?.server_motion != null;
        if (!stillFollowingRoute) {
          await send(`walk ${resumeDestination[0]} ${resumeDestination[1]}`);
        }
      }
      await recordControllerEvent({
        kind: 'navigation-recovery-aggro-escape',
        role,
        context,
        destination: resumeDestination,
        elapsedMs: escapeElapsedMs + 100,
        damageEvents: escapeDamageEvents,
        lifeBefore: render.player.life,
        lifeAfter: escaped.player?.life ?? null,
      });
      if (!escapeStable) return escaped;
    }
    // The source rejects consumables while mounted.  Stop the authoritative
    // run, dismount through the production HUD, consume, then restore the
    // mount and the same typed navigation request.  Merely retrying UseItem
    // while still riding turns a recoverable route hit into certain death.
    await send('disengage');
    let current = await waitPageUntil(
      targetPage,
      `${role} stationary for navigation recovery to ${context}`,
      30_000,
      (candidate) => candidate.player?.server_motion == null
        && candidate.player?.moving === false
        && candidate.player?.run_active === false
        && candidate.player?.path_waiting === false
        && Number(candidate.player?.waypoints_remaining ?? 0) === 0,
    );
    if (wasMounted) {
      const chatBeforeDismount = current.chat ?? [];
      await toggleMountThroughHud(targetPage, role);
      const dismountDeadline = Date.now() + 5_000;
      let dismountBlocked = null;
      while (Date.now() < dismountDeadline) {
        current = await readRender(targetPage);
        if (current.character_state?.mounted === false) break;
        dismountBlocked = navigationDismountBlockedReason(
          chatBeforeDismount,
          current.chat,
        );
        if (dismountBlocked) break;
        await clock.advance(10);
        logicalMs += 10;
      }
      if (dismountBlocked) {
        await recordControllerEvent({
          kind: 'navigation-recovery-dismount-deferred',
          role,
          context,
          reason: dismountBlocked,
          confirmed: current.player?.confirmed ?? null,
          life: current.player?.life ?? null,
        });
        if (!Array.isArray(resumeDestination) || resumeDestination.length !== 2) {
          throw new Error(`${role} has no route after deferred dismount to ${context}`);
        }
        await send(`walk ${resumeDestination[0]} ${resumeDestination[1]}`);
        return await readRender(targetPage);
      }
      if (current.character_state?.mounted !== false) {
        throw new Error(`timed out waiting for ${role} dismounted for navigation recovery to ${context}`);
      }
    }
    if (navigationRecoveryStopIsUnsafe(escaped.player?.life, current.player?.life)) {
      await recordControllerEvent({
        kind: 'navigation-recovery-unsafe-stop',
        role,
        context,
        lifeAfterEscape: escaped.player?.life ?? null,
        lifeAfterStop: current.player?.life ?? null,
      });
      if ((current.player?.life ?? 1) <= 0) {
        current = (await restoreZeroLifeAfterReturnCity({
          targetPage,
          role,
          render: current,
          context,
          preferredItemName: itemName,
          eventKind: 'navigation-return-city-revival',
        })).render;
      }
      if (!Array.isArray(resumeDestination) || resumeDestination.length !== 2) {
        throw new Error(`${role} has no route to resume after unsafe recovery stop to ${context}`);
      }
      if (wasMounted) {
        if (!await ensureMountedForNavigation(targetPage, role, current, context)) {
          throw new Error(`${role} could not remount after unsafe recovery stop to ${context}`);
        }
        current = await readRender(targetPage);
      }
      await send(`walk ${resumeDestination[0]} ${resumeDestination[1]}`);
      return await readRender(targetPage);
    }
    const lifeBefore = current.player.life;
    const quantityBefore = recoveryItemQuantity(current, itemName);
    const itemUse = await submitItemUseWithAck(
      targetPage,
      current,
      recoveryCommand(current, itemName),
      itemName,
    );
    lastNavigationRecoveryMs.set(role, logicalMs);
    current = itemUse.render;
    if (itemUse.accepted) {
      await clock.advance(1_000);
      logicalMs += 1_000;
      current = await readRender(targetPage);
      current = await settleItemUse(targetPage, current, itemName, quantityBefore);
    }
    await recordControllerEvent({
      kind: 'navigation-recovery-window',
      role,
      context,
      itemName,
      accepted: itemUse.accepted,
      reason: itemUse.outcome?.reason ?? null,
      consumed: Math.max(0, quantityBefore - recoveryItemQuantity(current, itemName)),
      lifeBefore,
      lifeAfter: current.player?.life ?? null,
    });
    if ((current.player?.life ?? 1) <= 0) {
      current = (await restoreZeroLifeAfterReturnCity({
        targetPage,
        role,
        render: current,
        context,
        preferredItemName: itemName,
        eventKind: 'navigation-return-city-revival',
      })).render;
    }
    if (wasMounted) {
      if (!await ensureMountedForNavigation(targetPage, role, current, context)) {
        throw new Error(`${role} could not remount after navigation recovery to ${context}`);
      }
      current = await readRender(targetPage);
    }
    if (Array.isArray(resumeDestination) && resumeDestination.length === 2) {
      await send(`walk ${resumeDestination[0]} ${resumeDestination[1]}`);
      current = await readRender(targetPage);
    }
    return current;
  };

  const setupPartnerTeam = async () => {
    if (!partnerPage || !scenario.partner) return;
    const primaryRender = await readRender(page);
    const destination = primaryRender.player?.confirmed;
    if (!Array.isArray(destination) || destination.length !== 2) {
      throw new Error('party setup requires the primary authoritative position');
    }
    const partnerBefore = await readRender(partnerPage);
    const partnerConfirmed = partnerBefore.player?.confirmed;
    // A rendezvous is a same-map walk. Coordinates alone are not a position:
    // a partner bounced by a source map trap (KmNpc::OnRun) can stand at the
    // primary's coordinates on another map.
    const mapOf = (render) => render.map_name ?? render.map?.name ?? null;
    const primaryMap = mapOf(primaryRender);
    const sameMap = (render) => mapOf(render) === primaryMap;
    if (!sameMap(partnerBefore)) {
      throw new Error(`party rendezvous needs both clients on one map: primary=${primaryMap} partner=${mapOf(partnerBefore)}`);
    }
    const alreadyAtRendezvous = Array.isArray(partnerConfirmed)
      && Math.abs(partnerConfirmed[0] - destination[0]) < 96
      && Math.abs(partnerConfirmed[1] - destination[1]) < 64;
    if (!alreadyAtRendezvous) {
      await partnerCommand(`walk ${destination[0]} ${destination[1]}`);
    }
    let settledSamples = 0;
    let routeSegments = alreadyAtRendezvous ? 0 : 1;
    for (let elapsed = 0; elapsed <= 1_200_000; elapsed += 1_000) {
      const render = await readRender(partnerPage);
      const confirmed = render.player?.confirmed;
      if (!sameMap(render)) {
        throw new Error(`partner left ${primaryMap} for ${mapOf(render)} during party rendezvous`);
      }
      const nearDestination = Array.isArray(confirmed)
        && Math.abs(confirmed[0] - destination[0]) < 96
        && Math.abs(confirmed[1] - destination[1]) < 64;
      const settled = Array.isArray(confirmed)
        && nearDestination
        && render.player?.server_motion == null
        && render.player?.moving === false
        && render.player?.run_active === false;
      settledSamples = settled ? settledSamples + 1 : 0;
      if (settledSamples >= 2) break;
      const routeSegmentEnded = !nearDestination
        && render.player?.server_motion == null
        && render.player?.moving === false
        && render.player?.run_active === false
        && render.player?.path_waiting === false
        && render.player?.waypoints_remaining === 0;
      if (elapsed > 0 && routeSegmentEnded) {
        routeSegments += 1;
        await recordControllerEvent({
          role: 'partner',
          kind: 'continue-route-segment',
          segment: routeSegments,
          destination,
        });
        await partnerCommand(`walk ${destination[0]} ${destination[1]}`);
      }
      if (elapsed === 1_200_000) throw new Error('partner did not reach party rendezvous');
      await clock.advance(1_000);
      logicalMs += 1_000;
    }
    // A party formed for an earlier chapter survives into the next one: the
    // primary still leads it with the partner as its member. Since
    // f99c407b0 (SOC-06/07, source InviteJoinTeam) the server refuses both a
    // second 新建队伍 (你已经组队了) and an invite to a member of a team
    // (对方已经组队了), so reuse the existing party instead of re-forming it.
    const primaryName = (await readRender(page)).player?.name;
    const [primaryTeam, partnerTeam] = await Promise.all([
      readRender(page).then((render) => render.team_state),
      readRender(partnerPage).then((render) => render.team_state),
    ]);
    const memberNames = (team) => (team?.members ?? []).map((member) => member.name);
    if (primaryTeam?.is_leader === true
      && memberNames(primaryTeam).includes(scenario.partner.character)
      && partnerTeam?.leader === primaryName
      && memberNames(partnerTeam).includes(primaryName)) {
      await recordControllerEvent({ role: 'partner', kind: 'reuse-existing-party', leader: primaryName });
    } else {
      await formParty(primaryName);
    }
    // Both 队伍 windows show the party, as after a fresh formation, so the
    // captured frames prove the two-player team either way.
    await ui(page, 'primary', 'open:Team');
    await ui(partnerPage, 'partner', 'open:Team');
    await waitPageUntil(page, 'two-player party convergence', 30_000, async () => {
      const [primary, partner] = await Promise.all([readRender(page), readRender(partnerPage)]);
      return primary.window?.team?.members?.length === 2
        && partner.window?.team?.members?.length === 2;
    });
  };

  const formParty = async (primaryName) => {
    await ui(page, 'primary', 'open:Nearby');
    await ui(partnerPage, 'partner', 'open:Nearby');
    const selectNearby = async (targetPage, role, name) => {
      const render = await waitPageUntil(targetPage, `${role} nearby ${name}`, 30_000, (value) =>
        value.window?.nearby?.players?.some((entry) => entry.name === name));
      const index = render.window.nearby.players.findIndex((entry) => entry.name === name);
      await ui(targetPage, role, `nearrow:${index}`);
    };
    await selectNearby(page, 'primary', scenario.partner.character);
    await selectNearby(partnerPage, 'partner', primaryName);
    // Since f99c407b0 (SOC-07) an invite needs a team the inviter already
    // leads: the primary creates it first (新建队伍) from the 队伍 window,
    // then reselects the partner in 附近, as social-browser-e2e does
    // (6551f3294).
    await ui(page, 'primary', 'open:Team');
    await ui(page, 'primary', 'team:New');
    await waitPageUntil(page, 'primary leads a new team', 30_000, async (render) =>
      render.team_state?.is_leader === true);
    await ui(page, 'primary', 'open:Nearby');
    await selectNearby(page, 'primary', scenario.partner.character);
    await ui(page, 'primary', 'social:组队');
    try {
      await waitPageUntil(partnerPage, 'partner team invitation', 30_000, async (render) => {
        return render.window?.message_tip?.kind === 'team-invitation'
          && render.window.message_tip.actor === primaryName;
      });
    } catch (error) {
      // Name the refusal: the inviter's own system lines say why the server
      // sent no TeamInvitation (SOC-07 rules, map, rate limit, ...).
      const [primary, partner] = await Promise.all([readRender(page), readRender(partnerPage)]);
      const tail = (render) => (render.chat ?? []).slice(-6);
      throw new Error(`${error.message}; primary=${JSON.stringify({
        map: primary.map?.name,
        team: primary.team_state,
        nearby: primary.window?.nearby,
        chat: tail(primary),
      })}; partner=${JSON.stringify({
        map: partner.map?.name,
        team: partner.team_state,
        message_tip: partner.window?.message_tip,
        chat: tail(partner),
      })}`);
    }
    await ui(partnerPage, 'partner', `teaminvite:accept:${primaryName}`);
  };

  const waitUntil = async (description, timeoutMs, predicate) => {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      const render = await readRender(page);
      if (await predicate(render)) return render;
      await clock.advance(10);
      logicalMs += 10;
    }
    throw new Error(`timed out waiting for ${description}`);
  };

  const chooseDialogueOption = async (text, maxResponses = 16, exact = false) => {
    for (let index = 0; index < maxResponses; index += 1) {
      const before = await readRender(page);
      if (!before.dialogue?.requires_response) {
        throw new Error(`dialogue closed before option appeared: ${text}`);
      }
      const options = before.dialogue.options ?? [];
      const matching = options
        .map((option, optionIndex) => ({ option, optionIndex }))
        .filter(({ option }) => exact ? option === text : option.includes(text));
      if (matching.length === 1) {
        await submitDialogueResponse(
          `say ${matching[0].optionIndex}`,
          before.dialogue.node_id,
        );
        await clock.advance(50);
        logicalMs += 50;
        await capture(`selected-option-${text}`);
        return;
      }
      if (matching.length > 1) {
        throw new Error(`dialogue option is ambiguous: ${text}; options=${options.join(' | ')}`);
      }
      // Automatically advance only a single capability-bound continuation.
      // A multi-choice node without the requested semantic label fails closed.
      if (options.length > 1) {
        throw new Error(`dialogue option not found: ${text}; options=${options.join(' | ')}`);
      }
      await submitDialogueResponse('say 0', before.dialogue.node_id);
      await clock.advance(50);
      logicalMs += 50;
      await capture(`dialogue-continue-${index + 1}`);
    }
    throw new Error(`dialogue option did not appear within ${maxResponses} responses: ${text}`);
  };

  const waitFor = async (condition, timeoutMs, optional = false, entityName = null) => {
    try {
      await waitUntil(condition, timeoutMs, (render) => {
        if (condition === 'dialogue-open') return Boolean(render.dialogue?.node_id);
        if (condition === 'dialogue-change') {
          return !render.dialogue || render.dialogue.node_id !== previousDialogueNode;
        }
        if (condition === 'actor-bars-ready') {
          const classes = (render.entities ?? []).map((entity) => entity.actor_class);
          return classes.includes('boss') && classes.includes('monster');
        }
        if (condition === 'local-motion-idle') {
          return render.player?.moving === false
            && render.player?.path_waiting === false
            && render.player?.run_active === false
            && render.player?.server_motion == null;
        }
        if (condition === 'server-motion-active') {
          return render.player?.server_motion?.source === 'assistant'
            && render.player?.moving === true;
        }
        if (condition === 'assistant-config-saved') {
          return render.assistant_server?.config_revision > 0
            && render.assistant_server?.last_control_kind === 0;
        }
        if (condition === 'assistant-config-dirty') {
          return render.assistant_config_ui?.dirty === true
            && render.assistant_config_ui?.can_save === true;
        }
        if (condition === 'assistant-config-committed') {
          return render.assistant_config_ui?.dirty === false
            && render.assistant_config_ui?.saving === false
            && render.assistant_config_ui?.feedback?.includes('已保存');
        }
        if (condition === 'assistant-config-conflict') {
          return render.assistant_config_ui?.conflict === true
            && render.assistant_config_ui?.dirty === true;
        }
        if (condition === 'assistant-config-clean') {
          return render.assistant_config_ui?.dirty === false
            && render.assistant_config_ui?.conflict === false;
        }
        if (condition === 'assistant-status-synchronized') {
          return render.assistant_status_ui?.synchronized === true;
        }
        if (condition === 'assistant-server-active') {
          return render.assistant_status_ui?.synchronized === true
            && render.assistant_status_ui?.running === true
            && render.assistant_status_ui?.phase !== 'idle';
        }
        if (condition === 'assistant-server-target-selected') {
          return typeof render.assistant_status_ui?.target_entity_id === 'string'
            && render.assistant_status_ui.target_entity_id.length > 0
            && render.assistant_status_ui?.target_name !== '无';
        }
        if (condition === 'assistant-manual-override') {
          return render.assistant_status_ui?.phase === 'idle'
            && render.assistant_status_ui?.stop_reason === 'manual_override';
        }
        if (condition === 'server-motion-stopped') {
          return render.player?.server_motion == null
            && render.player?.moving === false
            && render.player?.run_active === false
            && render.player?.path_waiting === false
            && render.player?.waypoints_remaining === 0;
        }
        if (condition === 'actor-preview-ready') {
          return (render.entities ?? []).some((entity) =>
            entity.id === 'entity/npc-spawn/debug-preview/actor'
              && entity.name === scenario.previewName);
        }
        if (condition === 'actor-preview-sprite') {
          return (render.entities ?? []).some((entity) =>
            entity.id === 'entity/npc-spawn/debug-preview/actor'
              && entity.name === scenario.previewName && entity.rendered_as === 'sprite');
        }
        if (condition === 'named-entity-sprite') {
          return (render.entities ?? []).some((entity) =>
            entity.name === entityName && entity.rendered_as === 'sprite');
        }
        return false;
      });
    } catch (error) {
      if (!optional) throw error;
    }
  };

  const ensureMountedForNavigation = async (targetPage, role, render, npcName) => {
    let current = render;
    // A teammate can remain at a hostile map entrance while the task owner
    // completes a long source dialogue.  By the time the next shared route
    // starts, that idle teammate may already be in the original Death state.
    // Mount is rejected in that state, so perform the same UI return-city and
    // source medicine recovery used by in-flight navigation before attempting
    // to equip or toggle a mount.
    if ((current.player?.life ?? 1) <= 0) {
      const recovered = await restoreZeroLifeAfterReturnCity({
        targetPage,
        role,
        render: current,
        context: `${npcName} pre-mount`,
        preferredItemName: '益元丹',
        eventKind: 'navigation-pre-mount-return-city-revival',
      });
      current = recovered.render;
    }
    const confirmedBeforeMount = current.player?.confirmed;
    if (current.character_state?.mounted !== true
      && Array.isArray(confirmedBeforeMount)
      && confirmedBeforeMount.length === 2) {
      lastDismountablePosition.set(role, {
        map: current.map_name,
        x: confirmedBeforeMount[0],
        y: confirmedBeforeMount[1],
      });
    }
    const profession = current.character_state?.profession;
    const level = current.character_state?.level ?? 0;
    const mountNames = new Set((await readMountDefinitions())
      .filter((mount) => mount.profession === profession && mount.level <= level)
      .map((mount) => mount.name));
    let equippedMount = (current.inventory_state?.equip ?? [])
      .find((item) => item.index === 8 && mountNames.has(item.name));
    if (!equippedMount) {
      const bagMount = (current.inventory_state?.bag ?? [])
        .find((item) => mountNames.has(item.name));
      if (!bagMount) return false;
      await recordControllerEvent({
        role,
        kind: 'navigation-mount-equip-request',
        npcName,
        item: bagMount.name,
        bagSlot: bagMount.index,
      });
      // Exercise the same cursor -> paper-doll reducer and typed Equip command
      // as a real inventory drag; do not mutate the test world or inventory.
      await ui(targetPage, role, 'open:Inventory');
      await waitPageUiStateUntil(targetPage, `${role} inventory opened for mount equip`, 30_000, (uiState) =>
        uiState.open?.includes('Inventory'));
      await ui(targetPage, role, `slotclick:Bag:${bagMount.index}`);
      const carried = await waitPageUiStateUntil(
        targetPage,
        `${role} carrying mount ${bagMount.name}`,
        30_000,
        (uiState) => uiState.carried?.source === `Bag:${bagMount.index}`
          && uiState.carried?.name === bagMount.name,
      );
      await recordControllerEvent({
        role,
        kind: 'navigation-mount-cursor-authoritative',
        npcName,
        item: bagMount.name,
        source: carried.carried.source,
      });
      await ui(targetPage, role, 'slotclick:Equip:8');
      current = await waitPageUntil(targetPage, `mount ${bagMount.name} equipped`, 30_000, (candidate) =>
        (candidate.inventory_state?.equip ?? [])
          .some((item) => item.index === 8 && item.name === bagMount.name));
      equippedMount = (current.inventory_state?.equip ?? [])
        .find((item) => item.index === 8 && item.name === bagMount.name);
    }
    if (current.character_state?.mounted !== true) {
      await recordControllerEvent({
        role,
        kind: 'navigation-mount-toggle-request',
        npcName,
        item: equippedMount.name,
      });
      await toggleMountThroughHud(targetPage, role);
      // The server refuses a mount while a combat 变速 effect runs
      // (`减速时不能上坐骑`, TIMER_SPEED_TIME) and in the second after a hit
      // knocked the rider off (`刚被打下坐骑，1 秒后才能再上`). The clock is paused, so let
      // that time pass on the game clock and toggle again.
      const refusedForNow = (candidate) => mountToggleRefusedForNow(candidate.chat);
      for (let attempt = 0; attempt < 30; attempt += 1) {
        const settleBy = Date.now() + 2_000;
        do {
          await targetPage.waitForTimeout(50);
          current = await readRender(targetPage);
        } while (Date.now() < settleBy
          && current.character_state?.mounted !== true
          && !refusedForNow(current));
        if (current.character_state?.mounted === true || !refusedForNow(current)) break;
        await clock.advance(1_000);
        logicalMs += 1_000;
        await toggleMountThroughHud(targetPage, role);
      }
      current = await waitPageUntil(targetPage, `mounted for ${npcName}`, 30_000, (candidate) =>
        candidate.character_state?.mounted === true);
    }
    current = await waitPageUntil(
      targetPage,
      `${role} source mount sprite rendered for ${npcName}`,
      30_000,
      (candidate) => candidate.character_state?.mounted === true
        && candidate.player?.mount_sprite_drawn === true
        && String(candidate.player?.frame_url ?? '').includes('/mount/'),
    );
    await recordControllerEvent({
      role,
      kind: 'navigation-mount-authoritative',
      npcName,
      item: equippedMount.name,
      mounted: current.character_state.mounted,
      action: current.player?.action ?? null,
      frameUrl: current.player?.frame_url ?? null,
      confirmed: current.player?.confirmed ?? null,
    });
    return true;
  };

  const ensureDismountedForCombat = async (targetPage, role, enemyName) => {
    let current = await readRender(targetPage);
    if (current.character_state?.mounted !== true) {
      const confirmed = current.player?.confirmed;
      if (Array.isArray(confirmed) && confirmed.length === 2) {
        lastDismountablePosition.set(role, {
          map: current.map_name,
          x: confirmed[0],
          y: confirmed[1],
        });
      }
      return current;
    }
    if (current.player?.moving === true
      || current.player?.run_active === true
      || current.player?.server_motion != null
      || Number(current.player?.waypoints_remaining ?? 0) > 0) {
      current = await waitPageUntil(targetPage, `${role} stationary before dismounting for ${enemyName}`,
        30_000, (candidate) => candidate.player?.moving === false
          && candidate.player?.run_active === false
          && candidate.player?.server_motion == null
          && Number(candidate.player?.waypoints_remaining ?? 0) === 0);
    }
    await recordControllerEvent({
      kind: 'combat-dismount-request',
      role,
      enemyName,
      confirmed: current.player?.confirmed ?? null,
    });
    // Use the production HUD mount toggle and wait for the authoritative
    // character snapshot. Mounted actors may navigate across LOW_OBST cells,
    // but the original server rejects their basic attacks.
    const chatBeforeDismount = current.chat ?? [];
    await toggleMountThroughHud(targetPage, role);
    const rejectionDeadline = Date.now() + 5_000;
    let dismountBlocked = null;
    while (Date.now() < rejectionDeadline) {
      current = await readRender(targetPage);
      if (current.character_state?.mounted === false) break;
      dismountBlocked = navigationDismountBlockedReason(
        chatBeforeDismount,
        current.chat,
      );
      if (dismountBlocked) break;
      await clock.advance(10);
      logicalMs += 10;
    }
    // A 加速 effect also blocks the dismount (`加速时不能上下坐骑`,
    // TIMER_SPEED_TIME); a monster's 减速 no longer does. Retreating does not help, and
    // the on-foot route back can be longer than the combat budget; let the
    // effect expire on the paused game clock and toggle again, as the mount
    // path above does.
    for (let attempt = 0;
      attempt < 30 && !dismountBlocked
        && current.character_state?.mounted === true && mountToggleRefusedForNow(current.chat);
      attempt += 1) {
      await clock.advance(1_000);
      logicalMs += 1_000;
      await toggleMountThroughHud(targetPage, role);
      const settleBy = Date.now() + 2_000;
      do {
        await targetPage.waitForTimeout(50);
        current = await readRender(targetPage);
      } while (Date.now() < settleBy && current.character_state?.mounted !== false);
      await recordControllerEvent({
        kind: 'combat-dismount-speed-effect-retry',
        role,
        enemyName,
        attempt: attempt + 1,
        mounted: current.character_state?.mounted ?? null,
      });
    }
    if (current.character_state?.mounted === true && !dismountBlocked) {
      dismountBlocked = 'authoritative-dismount-remained-mounted';
    }
    if (dismountBlocked) {
      const safe = lastDismountablePosition.get(role);
      if (!safe || safe.map !== current.map_name) {
        throw new Error(
          `${role} cannot dismount for ${enemyName} at ${current.player?.confirmed}: `
          + `${dismountBlocked}; no observed on-foot position exists on ${current.map_name}`,
        );
      }
      await recordControllerEvent({
        kind: 'combat-dismount-retreat-selected',
        role,
        enemyName,
        reason: dismountBlocked,
        from: current.player?.confirmed ?? null,
        destination: [safe.x, safe.y],
        destinationEvidence: 'authoritative-position-observed-before-mount',
      });
      const send = role === 'partner' ? partnerCommand : command;
      await send(`walk ${safe.x} ${safe.y}`);
      let arrived = false;
      let dismountedDuringRetreat = false;
      let previousProbeKey = null;
      const retreatDeadlineMs = observedDismountRetreatDeadline(
        current.player?.confirmed,
        [safe.x, safe.y],
      );
      for (let elapsed = 0; elapsed <= retreatDeadlineMs; elapsed += 1_000) {
        current = await readRender(targetPage);
        const confirmed = current.player?.confirmed;
        const stationary = current.player?.server_motion == null
          && current.player?.moving === false
          && current.player?.run_active === false
          && current.player?.path_waiting === false
          && Number(current.player?.waypoints_remaining ?? 0) === 0;
        const destination = current.player?.last_navigation_request;
        const segmentDecision = dismountRetreatSegmentDecision({
          confirmed,
          safe: [safe.x, safe.y],
          destination,
          stationary,
          previousProbeKey,
        });
        arrived = segmentDecision.atSafe && stationary;
        if (arrived) break;
        if (segmentDecision.shouldProbe) {
          previousProbeKey = segmentDecision.probeKey;
          await recordControllerEvent({
            kind: 'combat-dismount-retreat-probe',
            role,
            enemyName,
            confirmed: confirmed ?? null,
            destination,
          });
          const chatBeforeProbe = current.chat ?? [];
          await toggleMountThroughHud(targetPage, role);
          let probeReason = null;
          for (let probeElapsed = 0; probeElapsed <= 5_000; probeElapsed += 10) {
            current = await readRender(targetPage);
            if (current.character_state?.mounted === false) {
              dismountedDuringRetreat = true;
              arrived = true;
              break;
            }
            probeReason = navigationDismountBlockedReason(
              chatBeforeProbe,
              current.chat,
            );
            if (probeReason) break;
            if (probeElapsed === 5_000) break;
            await clock.advance(10);
            logicalMs += 10;
          }
          await recordControllerEvent({
            kind: dismountedDuringRetreat
              ? 'combat-dismount-retreat-probe-succeeded'
              : 'combat-dismount-retreat-probe-rejected',
            role,
            enemyName,
            confirmed: current.player?.confirmed ?? confirmed ?? null,
            reason: dismountedDuringRetreat
              ? null
              : (probeReason ?? 'authoritative-dismount-remained-mounted'),
          });
          if (dismountedDuringRetreat) break;
        }
        if (elapsed > 0
          && Array.isArray(destination)
          && destination.length === 2
          && stationary) {
          await recordControllerEvent({
            kind: 'combat-dismount-retreat-segment-continued',
            role,
            enemyName,
            confirmed: confirmed ?? null,
            destination,
          });
          await send(`walk ${destination[0]} ${destination[1]}`);
        }
        if (elapsed === retreatDeadlineMs) break;
        await clock.advance(1_000);
        logicalMs += 1_000;
      }
      if (!arrived) {
        throw new Error(`${role} could not reach an observed on-foot position for ${enemyName}`);
      }
      await recordControllerEvent({
        kind: 'combat-dismount-retreat-arrived',
        role,
        enemyName,
        confirmed: current.player?.confirmed ?? null,
        destinationReached: !dismountedDuringRetreat,
      });
      if (!dismountedDuringRetreat) {
        await toggleMountThroughHud(targetPage, role);
      }
    }
    if (current.character_state?.mounted !== false) {
      current = await waitPageUntil(targetPage, `${role} dismounted for ${enemyName}`, 30_000,
        (candidate) => candidate.character_state?.mounted === false);
    }
    const confirmedAfterDismount = current.player?.confirmed;
    if (Array.isArray(confirmedAfterDismount) && confirmedAfterDismount.length === 2) {
      lastDismountablePosition.set(role, {
        map: current.map_name,
        x: confirmedAfterDismount[0],
        y: confirmedAfterDismount[1],
      });
    }
    await recordControllerEvent({
      kind: 'combat-dismount-authoritative',
      role,
      enemyName,
      mounted: current.character_state.mounted,
      confirmed: current.player?.confirmed ?? null,
    });
    return current;
  };

  const runCommand = async (step) => {
    if (step.command === 'advance-clock') {
      await clock.advance(step.milliseconds);
      logicalMs += step.milliseconds;
      return;
    }
    if (step.command === 'debug-combat-showcase') {
      const query = new URLSearchParams({
        map: step.map,
        name: step.name,
        x: String(step.x),
        y: String(step.y),
        count: String(step.count),
        reset: String(step.reset === true),
      });
      const response = await fetch(`${serverBase}/debug/simulation/combat/showcase?${query}`, {
        method: 'POST',
      });
      if (!response.ok) {
        throw new Error(`combat showcase setup failed: ${response.status} ${await response.text()}`);
      }
      await recordControllerEvent({
        kind: 'debug-combat-showcase',
        map: step.map,
        name: step.name,
        count: step.count,
        reset: step.reset === true,
      });
      return;
    }
    if (step.command === 'debug-dialogue-showcase') {
      const query = new URLSearchParams({
        source_map: step.sourceMap,
        map: step.map,
        name: step.name,
        x: String(step.x),
        y: String(step.y),
      });
      const response = await fetch(`${serverBase}/debug/simulation/dialogue/showcase?${query}`, {
        method: 'POST',
      });
      if (!response.ok) {
        throw new Error(`dialogue showcase setup failed: ${response.status} ${await response.text()}`);
      }
      await recordControllerEvent({
        kind: 'debug-dialogue-showcase',
        sourceMap: step.sourceMap,
        map: step.map,
        name: step.name,
      });
      return;
    }
    if (step.command === 'set-unix-ms') {
      await clock.setUnixMs(step.unixMs);
      await recordControllerEvent({
        kind: 'controlled-unix-clock-set',
        unixMs: step.unixMs,
      });
      return;
    }
    if (step.command === 'walk-by') {
      const render = await readRender(page);
      await command(`walk ${Math.round(render.camera.player_x + step.dx)} ${Math.round(render.camera.player_y + step.dy)}`);
      return;
    }
    if (step.command === 'walk-map-center') {
      const render = await readRender(page);
      await command(`walk ${Math.round(render.map.world_w / 2)} ${Math.round(render.map.world_h / 2)}`);
      return;
    }
    if (step.command === 'walk-to') {
      lastWalkDestination = [Math.round(step.x), Math.round(step.y)];
      await command(`walk ${lastWalkDestination[0]} ${lastWalkDestination[1]}`);
      // withPartner: the partner stands where the shared portal put it, so a
      // source-faithful step (e.g. out of an arrival trap quad) is its own walk.
      if (step.withPartner) {
        await partnerCommand(`walk ${lastWalkDestination[0]} ${lastWalkDestination[1]}`);
      }
      return;
    }
    if (step.command === 'travel-via-region-portal') {
      const destination = [Math.round(step.x), Math.round(step.y)];
      if (!step.portalId) throw new Error('travel-via-region-portal requires an authoritative portalId');
      const portalRequested = new Set();
      const inactiveRouteRoles = new Set();
      const explicitlyExcludedRoles = new Set(step.excludedRoles ?? []);
      for (const role of explicitlyExcludedRoles) inactiveRouteRoles.add(role);
      const previousStoppedPosition = new Map();
      const repeatedStoppedPosition = new Map();
      const mountFallbackAttempted = new Set();
      const sendBoundedRouteLeg = async (render, role, send) => {
        const confirmed = render?.player?.confirmed;
        const leg = sourcePathNavigationTarget(destination);
        if (!leg) throw new Error(`invalid region portal destination for ${step.portalId}`);
        await recordControllerEvent({
          role,
          kind: 'region-portal-navigation-leg',
          sourceMap: step.sourceMap,
          destinationMap: step.destinationMap,
          portalId: step.portalId,
          confirmed: confirmed ?? null,
          leg,
          finalDestination: destination,
        });
        await send(`walk ${leg[0]} ${leg[1]}`);
      };
      if (step.routeFinalDestinationMap) {
        const primaryAtRouteStart = await readRender(page);
        if (primaryAtRouteStart.map_name === step.routeFinalDestinationMap
          && primaryAtRouteStart.map_name !== step.sourceMap) {
          inactiveRouteRoles.add('primary');
        }
        if (partnerPage) {
          const partnerAtRouteStart = await readRender(partnerPage);
          if (partnerAtRouteStart.map_name === step.routeFinalDestinationMap
            && partnerAtRouteStart.map_name !== step.sourceMap) {
            inactiveRouteRoles.add('partner');
          }
        }
      }
      if (step.requireMountBeforeRoute === true) {
        // Combat and item pickup may leave a persistent source attack lock
        // even after the objective completes.  Clear it through typed Stand
        // before exercising the HUD mount control.
        await command('disengage');
        if (partnerPage) await partnerCommand('disengage');
        await clock.advance(1);
        logicalMs += 1;
        if (!inactiveRouteRoles.has('primary')) {
          const primaryReady = await ensureMountedForNavigation(
            page,
            'primary',
            await readRender(page),
            step.destinationMap,
          );
          if (!primaryReady) {
            throw new Error(`region portal route requires a source mount: primary/${step.sourceMap}`);
          }
          const primaryAfterMount = await readRender(page);
          if (primaryAfterMount.map_name !== step.sourceMap) {
            if (primaryAfterMount.map_name !== step.destinationMap) {
              throw new Error(
                `primary pre-route recovery left ${step.sourceMap} for unrelated map `
                + `${primaryAfterMount.map_name} while navigating to ${step.destinationMap}`,
              );
            }
            inactiveRouteRoles.add('primary');
          }
          mountFallbackAttempted.add('primary');
        }
        if (partnerPage && !inactiveRouteRoles.has('partner')) {
          const partnerReady = await ensureMountedForNavigation(
            partnerPage,
            'partner',
            await readRender(partnerPage),
            step.destinationMap,
          );
          if (!partnerReady) {
            throw new Error(`region portal route requires a source mount: partner/${step.sourceMap}`);
          }
          const partnerAfterMount = await readRender(partnerPage);
          if (partnerAfterMount.map_name !== step.sourceMap) {
            inactiveRouteRoles.add('partner');
            await recordControllerEvent({
              role: 'partner',
              kind: partnerAfterMount.map_name === step.destinationMap
                ? 'region-portal-partner-already-at-destination'
                : 'region-portal-partner-deferred-after-return-city',
              sourceMap: step.sourceMap,
              destinationMap: step.destinationMap,
              returnMap: partnerAfterMount.map_name,
              portalId: step.portalId,
            });
          }
          mountFallbackAttempted.add('partner');
        }
      }
      if (!inactiveRouteRoles.has('primary')) {
        await sendBoundedRouteLeg(await readRender(page), 'primary', command);
      }
      if (partnerPage && !inactiveRouteRoles.has('partner')) {
        await sendBoundedRouteLeg(await readRender(partnerPage), 'partner', partnerCommand);
      }
      for (let elapsed = 0; elapsed <= step.maxAdvanceMs; elapsed += step.advanceEveryMs) {
        let primaryRender = await readRender(page);
        let partnerRender = partnerPage ? await readRender(partnerPage) : null;
        if (step.navigationRecovery === true) {
          const inactivePrimaryNeedsSurvival = inactiveRouteRoles.has('primary')
            && !explicitlyExcludedRoles.has('primary')
            && primaryRender?.map_name === step.routeFinalDestinationMap
            && Number.isFinite(primaryRender.player?.life)
            && Number.isFinite(primaryRender.player?.life_max)
            && primaryRender.player.life
              <= Math.floor(primaryRender.player.life_max * 0.8);
          if (!inactiveRouteRoles.has('primary') || inactivePrimaryNeedsSurvival) {
            primaryRender = await recoverDuringNavigation(
              page,
              'primary',
              primaryRender,
              inactivePrimaryNeedsSurvival
                ? step.routeFinalDestinationMap
                : step.destinationMap,
              command,
              { allowCrossMapReturn: true },
            );
          }
          const inactivePartnerNeedsSurvival = partnerPage
            && inactiveRouteRoles.has('partner')
            && !explicitlyExcludedRoles.has('partner')
            && partnerRender?.map_name === step.routeFinalDestinationMap
            && Number.isFinite(partnerRender.player?.life)
            && Number.isFinite(partnerRender.player?.life_max)
            && partnerRender.player.life
              <= Math.floor(partnerRender.player.life_max * 0.85);
          if (partnerPage
            && (!inactiveRouteRoles.has('partner') || inactivePartnerNeedsSurvival)) {
            partnerRender = await recoverDuringNavigation(
              partnerPage,
              'partner',
              partnerRender,
              inactivePartnerNeedsSurvival
                ? step.routeFinalDestinationMap
                : step.destinationMap,
              partnerCommand,
              { allowCrossMapReturn: true },
            );
          }
        }
        const reactivateDeferredRole = async (render, role, send) => {
          if (explicitlyExcludedRoles.has(role)
            || !inactiveRouteRoles.has(role)
            || render?.map_name !== step.sourceMap) return;
          // A teammate deferred because they were already on another route
          // stage can die there while the primary crosses this segment.  The
          // original Return City action may then place them back on this very
          // source map.  Rejoin them to the active segment immediately rather
          // than carrying a stale inactive flag into the next portal and
          // falsely accepting a split party.
          inactiveRouteRoles.delete(role);
          await recordControllerEvent({
            role,
            kind: 'region-portal-deferred-role-rejoined-source',
            sourceMap: step.sourceMap,
            destinationMap: step.destinationMap,
            portalId: step.portalId,
            confirmed: render.player?.confirmed ?? null,
          });
          await sendBoundedRouteLeg(render, role, send);
        };
        await reactivateDeferredRole(primaryRender, 'primary', command);
        if (partnerPage) {
          await reactivateDeferredRole(partnerRender, 'partner', partnerCommand);
        }
        // `map.ready` intentionally means every texture referenced anywhere in
        // the complete source map has finished decoding. Large maps can keep
        // distant, off-camera tiles in `loading` while the destination scene is
        // already fully drawable and gameplay-authoritative. Portal completion
        // therefore uses visible/renderable evidence and still fails closed on
        // a missing URL, failed decode, or unresolved declared texture.
        const arrived = (render) => render?.map_name === step.destinationMap
          && render?.map?.name === step.destinationMap
          && (render?.map?.cells_drawn ?? 0) > 0
          && (render?.map?.textures?.loaded ?? 0) > 0
          && (render?.map?.textures?.failed ?? 0) === 0
          && (render?.map?.textures?.not_loaded ?? 0) === 0;
        if ((inactiveRouteRoles.has('primary') || arrived(primaryRender))
          && (!partnerPage
            || inactiveRouteRoles.has('partner')
            || arrived(partnerRender))) {
          failOnMissingRuntimeAsset();
          failOnFailedMapTexture(primaryRender, 'primary');
          const primaryEntitySprites = failOnMissingActorDescriptor(primaryRender, 'primary');
          const partnerEntitySprites = partnerRender == null
            ? null
            : failOnMissingActorDescriptor(partnerRender, 'partner');
          if (partnerRender) failOnFailedMapTexture(partnerRender, 'partner');
          await recordControllerEvent({
            kind: 'region-portal-arrived',
            sourceMap: step.sourceMap,
            destinationMap: step.destinationMap,
            primary: {
              map: primaryRender?.map_name ?? null,
              confirmed: primaryRender?.player?.confirmed ?? null,
              mapReady: primaryRender?.map?.ready ?? false,
              textures: primaryRender?.map?.textures ?? null,
              cellsDrawn: primaryRender?.map?.cells_drawn ?? 0,
              entitySprites: primaryEntitySprites,
            },
            partner: partnerRender == null ? null : {
              map: partnerRender.map_name ?? null,
              confirmed: partnerRender.player?.confirmed ?? null,
              mapReady: partnerRender.map?.ready ?? false,
              textures: partnerRender.map?.textures ?? null,
              cellsDrawn: partnerRender.map?.cells_drawn ?? 0,
              entitySprites: partnerEntitySprites,
            },
          });
          return;
        }
        const continueSourceRoute = async (render, role, send, targetPage) => {
          if (render?.map_name !== step.sourceMap) return;
          const stopped = render.player?.server_motion == null
            && render.player?.moving === false
            && render.player?.run_active === false
            && render.player?.path_waiting === false
            && render.player?.waypoints_remaining === 0;
          if (elapsed > 0 && stopped) {
            const confirmed = render.player?.confirmed;
            const insideTrigger = Array.isArray(confirmed)
              && Math.abs(confirmed[0] - destination[0]) <= 2
              && Math.abs(confirmed[1] - destination[1]) <= 2;
            if (insideTrigger && !portalRequested.has(role)) {
              portalRequested.add(role);
              await recordControllerEvent({
                role,
                kind: 'request-authoritative-region-portal',
                portalId: step.portalId,
                sourceMap: step.sourceMap,
                destinationMap: step.destinationMap,
                confirmed,
              });
              await send(`portal ${step.portalId}`);
              return;
            }
            const stoppedPosition = Array.isArray(confirmed) ? confirmed.join(',') : 'unknown';
            const positionChanged = stoppedPosition !== previousStoppedPosition.get(role);
            if (positionChanged) {
              previousStoppedPosition.set(role, stoppedPosition);
              repeatedStoppedPosition.set(role, 0);
            } else {
              repeatedStoppedPosition.set(role, (repeatedStoppedPosition.get(role) ?? 0) + 1);
            }
            if (!mountFallbackAttempted.has(role)
              && (repeatedStoppedPosition.get(role) ?? 0) >= 2) {
              mountFallbackAttempted.add(role);
              await recordControllerEvent({
                role,
                kind: 'region-portal-foot-path-stalled',
                sourceMap: step.sourceMap,
                destinationMap: step.destinationMap,
                portalId: step.portalId,
                confirmed,
                destination,
                repeatedSamples: (repeatedStoppedPosition.get(role) ?? 0) + 1,
              });
              if (!await ensureMountedForNavigation(targetPage, role, render, step.destinationMap)) {
                throw new Error(
                  `region portal route requires a source mount but none is available: ${role}/${step.sourceMap}`,
                );
              }
              previousStoppedPosition.delete(role);
              repeatedStoppedPosition.set(role, 0);
            }
            if (positionChanged || elapsed % 10_000 === 0) {
              await recordControllerEvent({
                role,
                kind: 'continue-region-portal-navigation-segment',
                sourceMap: step.sourceMap,
                destinationMap: step.destinationMap,
                confirmed: render.player?.confirmed ?? null,
                destination,
              });
            }
            await sendBoundedRouteLeg(render, role, send);
          }
        };
        if (!inactiveRouteRoles.has('primary')) {
          await continueSourceRoute(primaryRender, 'primary', command, page);
        }
        if (partnerPage && !inactiveRouteRoles.has('partner')) {
          await continueSourceRoute(partnerRender, 'partner', partnerCommand, partnerPage);
        }
        if (elapsed === step.maxAdvanceMs) break;
        const delta = Math.min(step.advanceEveryMs, step.maxAdvanceMs - elapsed);
        await clock.advance(delta);
        logicalMs += delta;
      }
      const finalPrimary = await readRender(page);
      const finalPartner = partnerPage ? await readRender(partnerPage) : null;
      throw new Error(
        `region portal did not move both clients from ${step.sourceMap} to ${step.destinationMap}: `
        + `primary=${finalPrimary.map_name}@${JSON.stringify(finalPrimary.player?.confirmed ?? null)}`
        + `/map=${JSON.stringify(finalPrimary.map ?? null)}, `
        + `partner=${finalPartner?.map_name ?? 'none'}@`
        + `${JSON.stringify(finalPartner?.player?.confirmed ?? null)}`
        + `/map=${JSON.stringify(finalPartner?.map ?? null)}`,
      );
    }
    if (step.command === 'set-actor-bars') {
      const render = await readRender(page);
      const visible = render.entities ?? [];
      selectedBoss = visible.find((entity) => entity.actor_class === 'boss') ?? null;
      selectedMonster = visible.find((entity) => entity.actor_class === 'monster') ?? null;
      if (!selectedBoss) throw new Error('no source-classified BOSS is visible for actor bars');
      if (!selectedMonster) throw new Error('no ordinary monster is visible for actor bars');
      await command(`barhp player ${step.percent}`);
      await command(`barhp entity ${selectedBoss.id} ${step.percent}`);
      await command(`barhp entity ${selectedMonster.id} ${step.percent}`);
      return;
    }
    if (step.command === 'setup-actor-bars') {
      await command('setupbaractors');
      return;
    }
    if (step.command === 'open-assistant') {
      await command('assistant');
      return;
    }
    if (step.command === 'start-assistant') {
      await command('autoplay');
      return;
    }
    if (step.command === 'assistant-config-server') {
      await command('assistantconfigcombat');
      return;
    }
    if (step.command === 'assistant-config-draft') {
      await command('assistantconfigdraft');
      return;
    }
    if (step.command === 'assistant-config-save') {
      await command('assistantconfigsave');
      return;
    }
    if (step.command === 'assistant-config-stale') {
      await command('assistantconfigstale');
      return;
    }
    if (step.command === 'assistant-config-reload') {
      await command('assistantconfigreload');
      return;
    }
    if (step.command === 'assistant-tab-basic') {
      await command('assistanttabbasic');
      return;
    }
    if (step.command === 'assistant-tab-skills') {
      await command('assistanttabskills');
      return;
    }
    if (step.command === 'assistant-tab-filters') {
      await command('assistanttabfilters');
      return;
    }
    if (step.command === 'assistant-filter-combat') {
      await command('assistantfiltercombat');
      return;
    }
    if (step.command === 'assistant-skill-attack-picker') {
      await command('assistantskillattack1');
      return;
    }
    if (step.command === 'assistant-popup-cancel') {
      await command('assistantpopupcancel');
      return;
    }
    if (step.command === 'assistant-start-server') {
      await command('assistantstartserver');
      return;
    }
    if (step.command === 'assistant-tab-statistics') {
      await command('assistanttabstats');
      return;
    }
    if (step.command === 'preview-actor') {
      await command(`previewactor ${step.templateId}`);
      return;
    }
    if (step.command === 'cast') {
      await command(`cast ${step.skillId}`);
      return;
    }
    if (step.command === 'cast-at-enemy') {
      const render = await readRender(page);
      const target = render.entities?.find((entity) => entity.kind === 'enemy');
      if (!target) throw new Error(`cast-at-enemy requires a typed enemy for ${step.skillId}`);
      await command(`castat ${step.skillId} ${target.id}`);
      return;
    }
    if (step.command === 'setup-skill') {
      await command(`setupskill ${step.skillId}`);
      await waitUntil(`skill fixture ${step.skillId}`, 10_000, (render) =>
        render.combat_skill_ids?.includes(step.skillId)
          && render.test_character?.skill_ids?.includes(step.skillId));
      return;
    }
    if (step.command === 'attack-enemy') {
      const render = await readRender(page);
      const target = selectLiveEnemy(render, step.name);
      if (!target) throw new Error(`no live typed enemy is visible: ${step.name}`);
      // `clickid` is the real client interaction intent: it retains the typed
      // runtime identity, auto-paths into source attack range, then emits the
      // normal binary basic-attack command.
      await command(`clickid ${target.id}`);
      return;
    }
    if (step.command === 'defeat-enemy') {
      let render = await readRender(page);
      let target = selectLiveEnemy(render, step.name);
      if (!target) throw new Error(`no live typed enemy is visible: ${step.name}`);
      render = await ensureDismountedForCombat(page, 'primary', step.name);
      target = selectLiveEnemy(render, step.name);
      if (!target) throw new Error(`enemy disappeared before combat: ${step.name}`);
      const targetId = target.id;
      await command(`clickid ${targetId}`);
      let lastAttackMs = logicalMs;
      const advanceEveryMs = step.advanceEveryMs ?? 500;
      for (let elapsed = 0; elapsed <= (step.maxAdvanceMs ?? 300_000); elapsed += advanceEveryMs) {
        render = await readRender(page);
        const current = (render.entities ?? []).find((entity) => entity.id === targetId);
        if (!current || Number(current.hp) <= 0) {
          await command('disengage');
          await recordControllerEvent({
            kind: 'enemy-defeated', name: step.name, targetId, elapsed,
          });
          return;
        }
        if ((render.player?.life ?? 1) <= 0) {
          throw new Error(`player died fighting ${step.name}`);
        }
        if (logicalMs - lastAttackMs >= (step.retryEveryMs ?? 4_000)) {
          await command(`clickid ${targetId}`);
          lastAttackMs = logicalMs;
        }
        if (elapsed === (step.maxAdvanceMs ?? 300_000)) break;
        const delta = Math.min(
          advanceEveryMs,
          (step.maxAdvanceMs ?? 300_000) - elapsed,
        );
        await clock.advance(delta);
        logicalMs += delta;
      }
      throw new Error(`enemy did not die within the combat deadline: ${step.name}`);
    }
    if (step.command === 'advance-until-enemy-visible') {
      const advanceEveryMs = step.advanceEveryMs ?? 500;
      const captureEveryMs = step.captureEveryMs ?? 10_000;
      let sinceCaptureMs = 0;
      for (let elapsed = 0; elapsed <= step.maxAdvanceMs; elapsed += advanceEveryMs) {
        const render = await readRender(page);
        if (selectLiveEnemy(render, step.name)) return;
        if (elapsed === step.maxAdvanceMs) break;
        const delta = Math.min(advanceEveryMs, step.maxAdvanceMs - elapsed);
        await clock.advance(delta);
        logicalMs += delta;
        sinceCaptureMs += delta;
        if (sinceCaptureMs >= captureEveryMs) {
          await capture(`seeking-${step.name}`);
          sinceCaptureMs = 0;
        }
      }
      throw new Error(`no live typed enemy became visible within ${step.maxAdvanceMs}ms: ${step.name}`);
    }
    if (step.command === 'capture-pet') {
      // Client-originated casts are source-authorized only from the quick bar.
      // Catch starts at source level zero: take its free first proficiency
      // level, then exercise the normal typed quick-bar path before casting.
      await command(`upskill ${step.skillId}`);
      await clock.advance(100);
      logicalMs += 100;
      await command(`assignskill ${step.skillId} 0`);
      await clock.advance(100);
      logicalMs += 100;
      let initialRender = await readRender(page);
      const equippedWeapon = (initialRender.inventory_state?.equip ?? [])
        .find((item) => item.index === 7 && item.name);
      if (equippedWeapon) {
        // The durable main-story character carries a legal end-game build for
        // later chapters. Use the normal typed inventory boundary to fight
        // unarmed during the source half-health capture gate, then restore the
        // same weapon after the live target has entered the bag.
        await command('unequip 7');
        await clock.advance(100);
        logicalMs += 100;
        initialRender = await waitUntil('capture weapon unequip', 10_000, (candidate) =>
          !(candidate.inventory_state?.equip ?? []).some((item) => item.index === 7)
            && (candidate.inventory_state?.bag ?? []).some((item) =>
              item.name === equippedWeapon.name));
      }
      const restoreCaptureWeapon = async () => {
        if (!equippedWeapon) return;
        const current = await readRender(page);
        const bagWeapon = (current.inventory_state?.bag ?? [])
          .find((item) => item.name === equippedWeapon.name);
        if (!bagWeapon) {
          throw new Error(`capturing ${step.name} lost equipped weapon ${equippedWeapon.name}`);
        }
        await command(`equip ${bagWeapon.index}`);
        await clock.advance(100);
        logicalMs += 100;
        await waitUntil('capture weapon restore', 10_000, (candidate) =>
          (candidate.inventory_state?.equip ?? []).some((item) =>
            item.index === 7 && item.name === equippedWeapon.name));
      };
      const route = nearestNeighborRoute(
        populationRoutePoints(
          await readProductionPopulation(),
          step.productionPopulation.map,
          step.productionPopulation.name,
        ),
        {
          x: initialRender.camera?.player_x ?? 0,
          y: initialRender.camera?.player_y ?? 0,
        },
      );
      let routeCursor = 0;
      for (let targetAttempt = 1; targetAttempt <= step.maxTargetAttempts; targetAttempt += 1) {
        let render = await readRender(page);
        let target = selectLiveEnemy(render, step.name);
        while (!target && routeCursor < route.length) {
          const routePoint = route[routeCursor];
          routeCursor += 1;
          await command(`walk ${routePoint.x} ${routePoint.y}`);
          for (let elapsed = 0; elapsed <= step.maxRouteAdvanceMs; elapsed += step.routeAdvanceMs) {
            render = await readRender(page);
            target = selectLiveEnemy(render, step.name);
            if (target) break;
            if (hasArrivedAtRoutePoint(render, routePoint, elapsed)) break;
            if (elapsed === step.maxRouteAdvanceMs) break;
            const delta = Math.min(step.routeAdvanceMs, step.maxRouteAdvanceMs - elapsed);
            await clock.advance(delta);
            logicalMs += delta;
          }
        }
        if (!target) throw new Error(`no live ${step.name} is available for source capture`);

        await command(`clickid ${target.id}`);
        let weakened = null;
        for (let elapsed = 0; elapsed <= step.maxWeakenMs; elapsed += step.weakenAdvanceMs) {
          render = await readRender(page);
          const current = (render.entities ?? []).find((entity) => entity.id === target.id);
          if (!current || current.hp <= 0) break;
          if (Number.isFinite(current.hp_max) && current.hp * 2 <= current.hp_max) {
            weakened = current;
            break;
          }
          if (elapsed === step.maxWeakenMs) break;
          const delta = Math.min(step.weakenAdvanceMs, step.maxWeakenMs - elapsed);
          await clock.advance(delta);
          logicalMs += delta;
        }
        if (!weakened) continue;

        await capture(`capture-ready-${step.name}`);
        let basicAttackInterrupted = false;
        for (let castAttempt = 1; castAttempt <= step.maxCastAttempts; castAttempt += 1) {
          await command(`castat ${step.skillId} ${target.id}`);
          const castAdvanceMs = basicAttackInterrupted
            ? step.castAdvanceMs
            : (step.interruptCastAdvanceMs ?? 500);
          await clock.advance(castAdvanceMs);
          logicalMs += castAdvanceMs;
          render = await readRender(page);
          const quantity = (render.inventory_state?.bag ?? [])
            .filter((item) => item.name === step.name)
            .reduce((total, item) => total + item.quantity, 0);
          if (quantity >= step.required) {
            await capture(`captured-${step.name}`);
            await restoreCaptureWeapon();
            return;
          }
          if ((render.player?.life ?? 1) <= 0) {
            throw new Error(`player died while source-capturing ${step.name}`);
          }
          const current = (render.entities ?? []).find((entity) => entity.id === target.id);
          if (!current || current.hp <= 0 || current.hp * 2 > current.hp_max) {
            throw new Error(`${step.name} left the source half-health gate during capture retries`);
          }
          basicAttackInterrupted ||= !String(render.player?.action ?? '').startsWith('攻');
          if (basicAttackInterrupted
            && Number.isFinite(render.player?.life)
            && Number.isFinite(render.player?.life_max)
            && render.player.life * 2 <= render.player.life_max) {
            await command(recoveryCommand(render, step.recoveryItem ?? '坤灵丹'));
            const recoveryAdvanceMs = step.recoveryAdvanceMs ?? 1_000;
            await clock.advance(recoveryAdvanceMs);
            logicalMs += recoveryAdvanceMs;
          }
        }
        throw new Error(`source capture did not acquire ${step.name} after ${step.maxCastAttempts} casts`);
      }
      throw new Error(`${step.name} died before reaching the source capture health gate`);
    }
    if (step.command === 'advance-until-server-motion-stopped') {
      const advanceEveryMs = step.advanceEveryMs ?? 250;
      const captureEveryMs = step.captureEveryMs ?? advanceEveryMs;
      let sinceCaptureMs = 0;
      const motionStopped = (render) => render.player?.server_motion == null
        && render.player?.moving === false
        && render.player?.run_active === false
        && render.player?.path_waiting === false
        && render.player?.waypoints_remaining === 0;
      for (let elapsed = 0; elapsed <= step.maxAdvanceMs; elapsed += advanceEveryMs) {
        const render = await readRender(page);
        const partnerStopped = !step.withPartner || motionStopped(await readRender(partnerPage));
        if (motionStopped(render) && partnerStopped) return;
        if (elapsed === step.maxAdvanceMs) break;
        const delta = Math.min(advanceEveryMs, step.maxAdvanceMs - elapsed);
        await clock.advance(delta);
        logicalMs += delta;
        sinceCaptureMs += delta;
        if (sinceCaptureMs >= captureEveryMs) {
          await capture('server-motion-progress');
          sinceCaptureMs = 0;
        }
      }
      throw new Error(`server motion did not stop within ${step.maxAdvanceMs}ms`);
    }
    if (step.command === 'advance-until-objective-progress') {
      const advanceEveryMs = step.advanceEveryMs ?? 250;
      const captureEveryMs = step.captureEveryMs ?? 1_000;
      let sinceCaptureMs = 0;
      for (let elapsed = 0; elapsed <= step.maxAdvanceMs; elapsed += advanceEveryMs) {
        const framesWithCurrent = [...frames, { tasks: (await readRender(page)).tasks ?? [] }];
        if (objectiveReached(framesWithCurrent, expectedTaskId, step.objective)) return;
        if (elapsed === step.maxAdvanceMs) break;
        const delta = Math.min(advanceEveryMs, step.maxAdvanceMs - elapsed);
        await clock.advance(delta);
        logicalMs += delta;
        sinceCaptureMs += delta;
        if (sinceCaptureMs >= captureEveryMs) {
          await capture(`fighting-${step.objective.target}`);
          sinceCaptureMs = 0;
        }
      }
      throw new Error(`objective did not reach ${step.objective.progress} within ${step.maxAdvanceMs}ms: ${step.objective.target}`);
      return;
    }
    if (step.command === 'kill-enemies') {
      const milestones = new Set(step.captureAt ?? []);
      const initialRender = await readRender(page);
      const declaredRoute = step.productionPopulation
        ? populationRoutePoints(
          await readProductionPopulation(),
          step.productionPopulation.map,
          step.productionPopulation.name,
          {
            preferSafest: true,
            targetId: step.productionPopulation.targetId ?? null,
          },
        )
        : (step.route ?? []);
      const route = nearestNeighborRoute(declaredRoute, {
        x: initialRender.camera?.player_x ?? 0,
        y: initialRender.camera?.player_y ?? 0,
      });
      let routeCursor = 0;
      for (let progress = 1; progress <= step.count; progress += 1) {
        let render = await readRender(page);
        let target = selectLiveEnemy(render, step.name);
        while (!target && routeCursor < route.length) {
          const routePoint = route[routeCursor];
          routeCursor += 1;
          await command(`walk ${routePoint.x} ${routePoint.y}`);
          for (let elapsed = 0; elapsed <= step.maxRouteAdvanceMs; elapsed += step.routeAdvanceMs) {
            render = await readRender(page);
            target = selectLiveEnemy(render, step.name);
            if (target) break;
            if (hasArrivedAtRoutePoint(render, routePoint, elapsed)) break;
            if (elapsed === step.maxRouteAdvanceMs) break;
            const delta = Math.min(step.routeAdvanceMs, step.maxRouteAdvanceMs - elapsed);
            await clock.advance(delta);
            logicalMs += delta;
          }
        }
        for (let elapsed = 0; !target && elapsed <= step.maxRespawnMs; elapsed += step.respawnAdvanceMs) {
          render = await readRender(page);
          target = selectLiveEnemy(render, step.name);
          if (target) break;
          if (elapsed === step.maxRespawnMs) break;
          const delta = Math.min(step.respawnAdvanceMs, step.maxRespawnMs - elapsed);
          await clock.advance(delta);
          logicalMs += delta;
        }
        if (!target) {
          throw new Error(`no live ${step.name} available for kill ${progress}/${step.count}`);
        }
        await command(`clickid ${target.id}`);
        let reached = false;
        let idleMs = 0;
        let lastHp = target.hp;
        for (let elapsed = 0; elapsed <= step.maxKillMs; elapsed += step.killAdvanceMs) {
          const render = await readRender(page);
          if (objectiveReached(
            [{ tasks: render.tasks ?? [] }],
            expectedTaskId,
            { kind: 'kill', target: step.name, progress },
          )) {
            reached = true;
            break;
          }
          const hp = render.entities?.find((entity) => entity.id === target.id)?.hp;
          idleMs = render.player?.moving === false && hp === lastHp
            ? idleMs + step.killAdvanceMs : 0;
          lastHp = hp;
          if (attackNeedsAnotherClick(render, target.id, lastHp, idleMs)) {
            await command(`clickid ${target.id}`);
            idleMs = 0;
          }
          if (elapsed === step.maxKillMs) break;
          const delta = Math.min(step.killAdvanceMs, step.maxKillMs - elapsed);
          await clock.advance(delta);
          logicalMs += delta;
        }
        if (!reached) {
          throw new Error(`typed task progress did not reach ${progress}/${step.count}`);
        }
        if (milestones.has(progress)) await capture(`kill-progress-${progress}-of-${step.count}`);
      }
      return;
    }
    if (step.command === 'acquire-task-drops' || step.command === 'complete-combat-objectives') {
      const initialRender = await readRender(page);
      if (scenario.id.startsWith('main-story-') && step.requireCombatSkillCast == null) {
        const initialPartnerRender = partnerPage ? await readRender(partnerPage) : null;
        step = {
          ...mainStoryPartyCombatPolicy(null, {
            primaryProfession: initialRender.character_state?.profession,
            partnerProfession: initialPartnerRender?.character_state?.profession,
          }),
          ...step,
        };
      }
      const manaWanted = step.requireCombatSkillCast === true
        ? manaRestTarget(initialRender)
        : null;
      if (manaWanted != null) {
        // The opening must be a skill cast: sit first instead of arriving
        // with what the previous skill fights left (0.8.9 prologue
        // 守月火蟾精: refused insufficient-resources after a long walk).
        const manaBefore = initialRender.hud?.mana ?? null;
        let restRender = initialRender;
        await command('rest');
        for (let waited = 0; waited < (step.maxManaRestMs ?? 120_000); waited += 1_000) {
          await clock.advance(1_000);
          logicalMs += 1_000;
          restRender = await readRender(page);
          if ((restRender.hud?.mana ?? 0) >= manaWanted) break;
          // Refused (mounted, moving) or interrupted (attacked): fight anyway.
          if (waited >= 2_000 && restRender.player?.action !== '打坐') break;
        }
        await command('disengage');
        await recordControllerEvent({
          kind: 'combat-mana-rest',
          name: step.name,
          manaBefore,
          manaAfter: restRender.hud?.mana ?? null,
          manaMax: restRender.hud?.mana_max ?? null,
        });
      }
      const objectiveTaskId = step.taskId ?? expectedTaskId;
      const combatObjectiveReached = (candidateRender, objective) =>
        objective.completion === 'inventory'
          ? inventoryItemObjectiveReached(candidateRender, objective)
          : objectiveReached(
            [{ tasks: candidateRender.tasks ?? [] }],
            objectiveTaskId,
            objective,
          );
      for (const objective of step.objectives) {
        if (objective.completion === 'inventory') {
          if (objective.kind !== 'item') {
            throw new Error(
              `inventory combat completion requires an item objective: `
              + `${objectiveTaskId}/${objective.kind}/${objective.target}`,
            );
          }
          continue;
        }
        if (!step.implicitCombatGate
          && !findTaskObjective([{ tasks: initialRender.tasks ?? [] }], objectiveTaskId, objective)) {
          throw new Error(
            `combat objective is not registered: ${objectiveTaskId}/${objective.kind}/${objective.target}; `
            + 'the scenario checkpoint must enter the source task step before combat',
          );
        }
      }
      if (step.objectives.every((objective) =>
        combatObjectiveReached(initialRender, objective)) || (step.implicitCombatGate
        && implicitCombatGateReached(initialRender, step.implicitCombatGate))) {
        await recordControllerEvent({
          kind: 'combat-objectives-already-complete',
          taskId: objectiveTaskId,
          objectives: step.objectives,
        });
        return;
      }
      const declaredRoute = step.productionPopulation
        ? populationRoutePoints(
          await readProductionPopulation(),
          step.productionPopulation.map,
          step.productionPopulation.name,
          {
            preferSafest: true,
            targetId: step.productionPopulation.targetId ?? null,
          },
        )
        : (step.route ?? []);
      const route = nearestNeighborRoute(
        declaredRoute,
        {
          x: initialRender.camera?.player_x ?? 0,
          y: initialRender.camera?.player_y ?? 0,
        },
      );
      const abandonedCombatTargetIds = new Set();
      const primaryDeathsByTarget = new Map();
      const selectObjectiveEnemy = (candidateRender) => selectLiveEnemy(
        {
          ...candidateRender,
          entities: (candidateRender.entities ?? [])
            .filter((entity) => !abandonedCombatTargetIds.has(entity.id)),
        },
        step.name,
        step.productionPopulation
          ? {
            maxNearbyThreats: step.maxNearbyThreats ?? 1,
            targetId: step.productionPopulation.targetId ?? null,
          }
          : undefined,
      );
      let routeCursor = 0;
      let render = initialRender;
      let partnerRetiredDuringRoute = false;
      let precombatPopulationTransitTarget = null;
      const routeMountFallbackAttempted = new Set();
      const deferredAggroRouteKeys = new Set();
      const initiallyVisibleTarget = selectObjectiveEnemy(render);
      const combatPartnerPage = step.partnerMayAttack === false ? null : partnerPage;
      const initialPartnerRender = combatPartnerPage
        ? await readRender(combatPartnerPage)
        : null;
      const initialPartnerTarget = initialPartnerRender
        ? selectObjectiveEnemy(initialPartnerRender)
        : initiallyVisibleTarget;
      const primaryRangedSkillReady = typeof step.combatSkillId === 'string'
        && initialRender.combat_skill_ids?.includes(step.combatSkillId)
        && inSourceMagicTargetRange(initialRender, initiallyVisibleTarget);
      const partnerRangedSkillReady = !initialPartnerRender
        || (typeof step.partnerCombatSkillId === 'string'
          && initialPartnerRender.combat_skill_ids?.includes(step.partnerCombatSkillId)
          && inSourceMagicTargetRange(initialPartnerRender, initialPartnerTarget));
      // Source visibility is deliberately wider than the 128x64 basic-attack
      // rectangle. A newly visible target still needs the production approach
      // route; clickid does not acknowledge an Attack until that route arrives.
      let target = initiallyVisibleTarget
        && ((inSourceAttackRectangle(render, initiallyVisibleTarget)
          && (!initialPartnerRender
            || (initialPartnerTarget
              && inSourceAttackRectangle(initialPartnerRender, initialPartnerTarget))))
          || (primaryRangedSkillReady
            && partnerRangedSkillReady
            && (!initialPartnerTarget
              || initialPartnerTarget.id === initiallyVisibleTarget.id)))
        ? initiallyVisibleTarget
        : null;
      while (!target && routeCursor < route.length) {
        const routePoint = route[routeCursor];
        routeCursor += 1;
        let targetRegroupActive = false;
        let targetRegroupDestination = null;
        let lastTargetRegroupCommandMs = Number.NEGATIVE_INFINITY;
        let transitRegroupActive = false;
        let transitRegroupDestination = null;
        let lastTransitRegroupCommandMs = Number.NEGATIVE_INFINITY;
        let lastExactTargetChaseMs = Number.NEGATIVE_INFINITY;
        let lastExactTargetChasePosition = null;
        let routeAdvanceDeadlineMs = step.maxRouteAdvanceMs;
        let exactTargetChaseGraceGranted = false;
        await command(`walk ${routePoint.x} ${routePoint.y}`);
        if (combatPartnerPage && !partnerRetiredDuringRoute) {
          await partnerCommand(`walk ${routePoint.x} ${routePoint.y}`);
        }
        for (let elapsed = 0; elapsed <= routeAdvanceDeadlineMs; elapsed += step.routeAdvanceMs) {
          render = await readRender(page);
          let routePartnerRender = combatPartnerPage && !partnerRetiredDuringRoute
            ? await readRender(combatPartnerPage)
            : null;
          let regroupResumedThisTick = false;
          if (step.navigationRecovery !== false) {
            render = await recoverDuringNavigation(
              page,
              'primary',
              render,
              `${step.name} population route`,
              command,
              { allowCrossMapReturn: true },
            );
            if (routePartnerRender) {
              routePartnerRender = await recoverDuringNavigation(
                combatPartnerPage,
                'partner',
                routePartnerRender,
                `${step.name} population route`,
                partnerCommand,
                { allowCrossMapReturn: true },
              );
            }
          }
          if (routePartnerRender && partyRouteShouldDeferPartnerCrossMapReturn({
            expectedMap: initialRender.map_name,
            primaryMap: render.map_name,
            partnerMap: routePartnerRender.map_name,
            primaryLife: render.player?.life,
          })) {
            partnerRetiredDuringRoute = true;
            await partnerCommand('disengage');
            await recordControllerEvent({
              kind: 'task-drop-route-partner-return-deferred',
              name: step.name,
              expectedMap: initialRender.map_name,
              primaryMap: render.map_name,
              partnerMap: routePartnerRender.map_name,
              primaryLife: render.player?.life ?? null,
            });
            routePartnerRender = null;
          } else if (render.map_name !== initialRender.map_name
            || (routePartnerRender
              && routePartnerRender.map_name !== initialRender.map_name)) {
            const regrouped = await regroupControllerPartyAfterNavigationReturn({
              expectedMap: initialRender.map_name,
              context: `${step.name} population route`,
              primaryRender: render,
              partnerRender: routePartnerRender,
            });
            render = regrouped.primaryRender;
            routePartnerRender = combatPartnerPage ? regrouped.partnerRender : null;
            if (partnerRetiredDuringRoute
              && routePartnerRender?.map_name === initialRender.map_name
              && (routePartnerRender.player?.life ?? 0) > 0) {
              partnerRetiredDuringRoute = false;
              await recordControllerEvent({
                kind: 'task-drop-route-partner-return-defer-cleared',
                name: step.name,
                map: routePartnerRender.map_name,
                partnerLife: routePartnerRender.player.life,
                partnerConfirmed: routePartnerRender.player?.confirmed ?? null,
              });
            }
            // Return City clears the original movement request. Resume the
            // exact audited population point after the party has traversed
            // the production portal graph back to the encounter map.
            await command(`walk ${routePoint.x} ${routePoint.y}`);
            if (combatPartnerPage && !partnerRetiredDuringRoute) {
              await partnerCommand(`walk ${routePoint.x} ${routePoint.y}`);
            }
          }
          if (render.map_name !== initialRender.map_name) {
            throw new Error(
              `primary changed map during ${step.name} route: `
              + `${initialRender.map_name} -> ${render.map_name}`,
            );
          }
          if (routePartnerRender && routePartnerRender.map_name !== render.map_name) {
            throw new Error(
              `party map drift during ${step.name} route: `
              + `primary=${render.map_name} partner=${routePartnerRender.map_name}`,
            );
          }
          const selectionOptions = step.productionPopulation
            ? { maxNearbyThreats: step.maxNearbyThreats ?? 1 }
            : undefined;
          const primaryTarget = selectPopulationRouteEnemy(
            render,
            step.name,
            routePoint,
            selectionOptions,
          );
          const partnerTarget = routePartnerRender
            ? selectPopulationRouteEnemy(
              routePartnerRender,
              step.name,
              routePoint,
              selectionOptions,
            )
            : primaryTarget;
          const observedRouteTarget = primaryTarget ?? partnerTarget;
          if (transitRegroupActive && routePartnerRender) {
            const gap = partyRouteFollowDestination(
              render,
              routePartnerRender,
              step.partyFollowThreshold ?? 512,
            );
            if (!gap) {
              transitRegroupActive = false;
              transitRegroupDestination = null;
              await recordControllerEvent({
                kind: 'task-drop-route-party-transit-regroup-complete',
                name: step.name,
                targetId: routePoint.targetId ?? observedRouteTarget?.id ?? null,
                primary: render.player?.confirmed ?? null,
                partner: routePartnerRender.player?.confirmed ?? null,
              });
              const resumeTarget = observedRouteTarget ?? routePoint;
              const resumeX = resumeTarget.world_x ?? resumeTarget.x;
              const resumeY = resumeTarget.world_y ?? resumeTarget.y;
              await command(`walk ${resumeX} ${resumeY}`);
              await partnerCommand(`walk ${resumeX} ${resumeY}`);
              // The renders above still describe the stationary rendezvous.
              // Do not let that stale zero-waypoint sample trigger mount/path
              // recovery after these authoritative walk commands resume.
              regroupResumedThisTick = true;
            } else if (logicalMs - lastTransitRegroupCommandMs
              >= (step.partyFollowEveryMs ?? 5_000)) {
              const proposedRendezvous = partyRouteRendezvousDestination(
                render,
                routePartnerRender,
                observedRouteTarget ?? routePoint,
                step.partyFollowThreshold ?? 512,
              );
              if (proposedRendezvous) {
                const anchorMoved = !transitRegroupDestination
                  || Math.hypot(
                    proposedRendezvous.x - transitRegroupDestination.x,
                    proposedRendezvous.y - transitRegroupDestination.y,
                  ) >= 512;
                if (anchorMoved) transitRegroupDestination = proposedRendezvous;
                await command(
                  `walk ${transitRegroupDestination.x} ${transitRegroupDestination.y}`,
                );
                await partnerCommand(
                  `walk ${transitRegroupDestination.x} ${transitRegroupDestination.y}`,
                );
                lastTransitRegroupCommandMs = logicalMs;
                await recordControllerEvent({
                  kind: 'task-drop-route-party-transit-regroup-progress',
                  name: step.name,
                  targetId: routePoint.targetId ?? observedRouteTarget?.id ?? null,
                  primary: render.player?.confirmed ?? null,
                  partner: routePartnerRender.player?.confirmed ?? null,
                  lag: [gap.lagX, gap.lagY],
                  rendezvous: [transitRegroupDestination.x, transitRegroupDestination.y],
                  anchorRole: transitRegroupDestination.role,
                  anchorMoved,
                });
              }
            }
          }
          if (targetRegroupActive && routePartnerRender) {
            const gap = partyRouteFollowDestination(
              render,
              routePartnerRender,
              step.partyTargetRegroupThreshold ?? 160,
            );
            if (!gap) {
              targetRegroupActive = false;
              targetRegroupDestination = null;
              await recordControllerEvent({
                kind: 'task-drop-route-party-regroup-complete',
                name: step.name,
                targetId: routePoint.targetId ?? primaryTarget?.id ?? null,
                primary: render.player?.confirmed ?? null,
                partner: routePartnerRender.player?.confirmed ?? null,
              });
              // Both clients have met on the already-authoritative route.
              // Resume the exact audited actor together so the leading
              // player does not wait inside its action rectangle.
              await command(`walk ${routePoint.x} ${routePoint.y}`);
              await partnerCommand(`walk ${routePoint.x} ${routePoint.y}`);
              regroupResumedThisTick = true;
            } else if (logicalMs - lastTargetRegroupCommandMs
              >= (step.partyFollowEveryMs ?? 5_000)) {
              const proposedRendezvous = partyRouteRendezvousDestination(
                render,
                routePartnerRender,
                primaryTarget ?? partnerTarget ?? routePoint,
                step.partyTargetRegroupThreshold ?? 160,
              );
              if (proposedRendezvous) {
                const anchorMoved = !targetRegroupDestination
                  || Math.hypot(
                    proposedRendezvous.x - targetRegroupDestination.x,
                    proposedRendezvous.y - targetRegroupDestination.y,
                  ) >= 512;
                if (anchorMoved) targetRegroupDestination = proposedRendezvous;
                await command(
                  `walk ${targetRegroupDestination.x} ${targetRegroupDestination.y}`,
                );
                await partnerCommand(
                  `walk ${targetRegroupDestination.x} ${targetRegroupDestination.y}`,
                );
                lastTargetRegroupCommandMs = logicalMs;
                await recordControllerEvent({
                  kind: 'task-drop-route-party-regroup-progress',
                  name: step.name,
                  targetId: routePoint.targetId ?? primaryTarget?.id ?? null,
                  primary: render.player?.confirmed ?? null,
                  partner: routePartnerRender.player?.confirmed ?? null,
                  lag: [gap.lagX, gap.lagY],
                  rendezvous: [targetRegroupDestination.x, targetRegroupDestination.y],
                  anchorRole: targetRegroupDestination.role,
                  anchorMoved,
                });
              }
            }
          }
          // Visibility is wider than the original 128x64 basic-attack
          // rectangle. Keep following the declared production route until
          // both real clients are inside that strict rectangle; otherwise a
          // final zero-length click path can stop at a visibility/obstacle
          // edge without ever emitting the attack.
          const primaryInAttackRectangle = primaryTarget
            && inSourceAttackRectangle(render, primaryTarget);
          const primaryInTargetDangerRectangle = primaryTarget
            && inPopulationTargetDangerRectangle(render, primaryTarget);
          const partnerInAttackRectangle = !routePartnerRender
            || (partnerTarget
              && inSourceAttackRectangle(routePartnerRender, partnerTarget));
          const primaryRangedRouteReady = primaryTarget
            && typeof step.combatSkillId === 'string'
            && inSourceMagicTargetRange(render, primaryTarget);
          const partnerRangedRouteReady = !routePartnerRender
            || (partnerTarget
              && typeof step.partnerCombatSkillId === 'string'
              && inSourceMagicTargetRange(routePartnerRender, partnerTarget));
          if (primaryInTargetDangerRectangle
            && routePartnerRender
            && !regroupResumedThisTick
            && !transitRegroupActive
            && !targetRegroupActive) {
            const partnerConfirmed = routePartnerRender.player?.confirmed;
            const gap = partyRouteFollowDestination(
              render,
              routePartnerRender,
              step.partyTargetRegroupThreshold ?? 160,
            );
            if (gap
              && Array.isArray(partnerConfirmed)
              && partnerConfirmed.length === 2) {
              targetRegroupDestination = partyRouteRendezvousDestination(
                render,
                routePartnerRender,
                primaryTarget,
                step.partyTargetRegroupThreshold ?? 160,
              );
              targetRegroupActive = true;
              lastTargetRegroupCommandMs = logicalMs;
              await command(
                `walk ${targetRegroupDestination.x} ${targetRegroupDestination.y}`,
              );
              await partnerCommand(
                `walk ${targetRegroupDestination.x} ${targetRegroupDestination.y}`,
              );
              await recordControllerEvent({
                kind: 'task-drop-route-party-regroup-start',
                name: step.name,
                targetId: primaryTarget.id,
                targetPosition: [primaryTarget.world_x, primaryTarget.world_y],
                primary: render.player?.confirmed ?? null,
                partner: partnerConfirmed,
                lag: [gap.lagX, gap.lagY],
                rendezvous: [targetRegroupDestination.x, targetRegroupDestination.y],
                anchorRole: targetRegroupDestination.role,
              });
            }
          }
          if (!transitRegroupActive
            && !targetRegroupActive
            && !regroupResumedThisTick
            && combatRouteTargetReady({
              primaryBasicReady: primaryInAttackRectangle,
              partnerBasicReady: partnerInAttackRectangle,
              primaryRangedReady: primaryRangedRouteReady,
              partnerRangedReady: partnerRangedRouteReady,
              sharedRangedTarget: !partnerTarget || partnerTarget.id === primaryTarget?.id,
            })) {
            const exactRoutePoint = {
              ...routePoint,
              targetId: primaryTarget.id,
            };
            const rawPrimaryAggressor = selectPopulationRouteAggressor(
              render,
              exactRoutePoint,
            );
            const primaryAggressors = populationRouteAggressors(
              render,
              exactRoutePoint,
              { ignoredName: step.name },
            );
            const primaryAggressor = primaryAggressors[0] ?? null;
            const partnerAggressor = routePartnerRender
              ? selectPopulationRouteAggressor(
                routePartnerRender,
                exactRoutePoint,
                { ignoredName: step.name },
              )
              : null;
            if (rawPrimaryAggressor?.name === step.name) {
              await recordControllerEvent({
                kind: 'task-drop-route-objective-aggressor-accepted',
                name: step.name,
                targetId: primaryTarget.id,
                objectiveAggressorId: rawPrimaryAggressor.id,
                objectiveAggressorPosition: [
                  rawPrimaryAggressor.world_x,
                  rawPrimaryAggressor.world_y,
                ],
                partnerUnrelatedAggressor: partnerAggressor ? {
                  id: partnerAggressor.id,
                  name: partnerAggressor.name,
                } : null,
              });
            }
            // The task owner determines whether this exact encounter is safe
            // to start. A same-name aggressor is itself a valid acquisition
            // source, while the teammate has an explicit one-hit/withdrawal
            // survival policy. Letting a teammate-only add defer the owner
            // makes dense same-name populations flee from their own drops.
            const maxNearbyThreats = step.maxNearbyThreats ?? 1;
            if (primaryAggressors.length > maxNearbyThreats
              && routeCursor < route.length) {
              const routeKey = routePoint.targetId
                ?? `${routePoint.x}:${routePoint.y}`;
              const revisitQueued = !deferredAggroRouteKeys.has(routeKey);
              if (revisitQueued) {
                deferredAggroRouteKeys.add(routeKey);
                // Revisit this exact audited actor after the mounted circuit.
                // The original active-NPC AI drops a player outside 400×200;
                // keeping the party moving to the next declared actor avoids
                // dismounting under a carried high-level aggressor without
                // inventing a test-only safe coordinate.
                route.push(routePoint);
              }
              const nextRoutePoint = route[routeCursor];
              await recordControllerEvent({
                kind: 'task-drop-route-target-deferred-for-aggro',
                name: step.name,
                targetId: primaryTarget.id,
                targetPosition: [primaryTarget.world_x, primaryTarget.world_y],
                primaryAggressor: primaryAggressor ? {
                  id: primaryAggressor.id,
                  name: primaryAggressor.name,
                  position: [primaryAggressor.world_x, primaryAggressor.world_y],
                } : null,
                primaryAggressorCount: primaryAggressors.length,
                maxNearbyThreats,
                partnerAggressor: partnerAggressor ? {
                  id: partnerAggressor.id,
                  name: partnerAggressor.name,
                  position: [partnerAggressor.world_x, partnerAggressor.world_y],
                } : null,
                nextRoutePoint,
                revisitQueued,
              });
              await command(`walk ${nextRoutePoint.x} ${nextRoutePoint.y}`);
              if (combatPartnerPage && !partnerRetiredDuringRoute) {
                await partnerCommand(`walk ${nextRoutePoint.x} ${nextRoutePoint.y}`);
              }
              break;
            }
            if (primaryAggressors.length > maxNearbyThreats && primaryAggressor) {
              precombatPopulationTransitTarget = exactRoutePoint;
              target = primaryAggressor;
              const primaryStop = render.player?.confirmed;
              if (Array.isArray(primaryStop) && primaryStop.length === 2) {
                await command(`walk ${primaryStop[0]} ${primaryStop[1]}`);
              }
              const partnerStop = routePartnerRender?.player?.confirmed;
              if (combatPartnerPage
                && !partnerRetiredDuringRoute
                && Array.isArray(partnerStop)
                && partnerStop.length === 2) {
                await partnerCommand(`walk ${partnerStop[0]} ${partnerStop[1]}`);
              }
              await recordControllerEvent({
                kind: 'task-drop-route-aggressor-selected-before-objective',
                name: step.name,
                targetId: primaryAggressor.id,
                targetName: primaryAggressor.name,
                targetPosition: [
                  primaryAggressor.world_x,
                  primaryAggressor.world_y,
                ],
                routeTargetId: primaryTarget.id,
                routeTargetPosition: [primaryTarget.world_x, primaryTarget.world_y],
                primaryAggressorCount: primaryAggressors.length,
                maxNearbyThreats,
              });
              break;
            }
            if (primaryAggressor) {
              await recordControllerEvent({
                kind: 'task-drop-route-single-unrelated-aggressor-accepted',
                name: step.name,
                targetId: primaryTarget.id,
                targetPosition: [primaryTarget.world_x, primaryTarget.world_y],
                primaryAggressor: {
                  id: primaryAggressor.id,
                  name: primaryAggressor.name,
                  position: [primaryAggressor.world_x, primaryAggressor.world_y],
                },
                primaryAggressorCount: primaryAggressors.length,
                maxNearbyThreats,
              });
            }
            // The source server rejects a mount toggle while movement is still
            // active. Stop at the first authoritative point inside the attack
            // rectangle instead of letting the mounted route coast onto the
            // monster's (potentially LOW_OBST) source cell.
            const primaryStop = render.player?.confirmed;
            if (Array.isArray(primaryStop) && primaryStop.length === 2) {
              await command(`walk ${primaryStop[0]} ${primaryStop[1]}`);
            }
            const partnerStop = routePartnerRender?.player?.confirmed;
            if (combatPartnerPage
              && Array.isArray(partnerStop)
              && partnerStop.length === 2) {
              await partnerCommand(`walk ${partnerStop[0]} ${partnerStop[1]}`);
            }
            target = primaryTarget;
            break;
          }
          const hasObservedRouteTargetPosition = observedRouteTarget
            && Number.isFinite(observedRouteTarget.world_x)
            && Number.isFinite(observedRouteTarget.world_y);
          const routeDestination = hasObservedRouteTargetPosition
            && !targetRegroupActive
            && !transitRegroupActive
            && !regroupResumedThisTick
            ? {
              x: observedRouteTarget.world_x,
              y: observedRouteTarget.world_y,
              targetId: observedRouteTarget.id,
            }
            : routePoint;
          if (hasObservedRouteTargetPosition
            && !targetRegroupActive
            && !transitRegroupActive
            && !regroupResumedThisTick) {
            const moved = !lastExactTargetChasePosition
              || Math.abs(observedRouteTarget.world_x - lastExactTargetChasePosition[0]) >= 32
              || Math.abs(observedRouteTarget.world_y - lastExactTargetChasePosition[1]) >= 32;
            if (moved && logicalMs - lastExactTargetChaseMs >= 1_000) {
              await command(`walk ${routeDestination.x} ${routeDestination.y}`);
              if (combatPartnerPage && !partnerRetiredDuringRoute) {
                await partnerCommand(`walk ${routeDestination.x} ${routeDestination.y}`);
              }
              lastExactTargetChaseMs = logicalMs;
              lastExactTargetChasePosition = [routeDestination.x, routeDestination.y];
              if (!exactTargetChaseGraceGranted) {
                routeAdvanceDeadlineMs = exactTargetChaseDeadline(
                  routeAdvanceDeadlineMs,
                  exactTargetChaseGraceGranted,
                  step.exactTargetChaseGraceMs ?? 30_000,
                );
                exactTargetChaseGraceGranted = true;
              }
              await recordControllerEvent({
                kind: 'task-drop-route-exact-target-chase',
                name: step.name,
                targetId: observedRouteTarget.id,
                targetPosition: [routeDestination.x, routeDestination.y],
                observedBy: primaryTarget ? 'primary' : 'partner',
                primary: render.player?.confirmed ?? null,
                partner: routePartnerRender?.player?.confirmed ?? null,
              });
            }
          }
          const primaryArrived = hasArrivedAtRoutePoint(render, routeDestination, elapsed);
          const partnerArrived = routePartnerRender
            ? hasArrivedAtRoutePoint(routePartnerRender, routeDestination, elapsed)
            : true;
          const routeEndedBeforeTarget = (value, arrived) => !arrived
            && value?.player?.server_motion == null
            && value?.player?.moving === false
            && value?.player?.run_active === false
            && value?.player?.path_waiting === false
            && value?.player?.waypoints_remaining === 0;
          if (!targetRegroupActive
            && !transitRegroupActive
            && !regroupResumedThisTick
            && elapsed > 0
            && routeEndedBeforeTarget(render, primaryArrived)) {
            // A dense same-name population can stop the source foot path when
            // an earlier actor acquires the player before the currently
            // tracked actor is inside attack range. Mounting is then correctly
            // rejected by the server because combat is active. Treat that
            // nearby same-objective aggressor as the encounter target instead
            // of misclassifying the combat stop as a navigation failure.
            const stalledObjectiveAggressor = selectPopulationRouteAggressor(
              render,
              routeDestination,
            );
            if (stalledObjectiveAggressor?.name === step.name) {
              target = stalledObjectiveAggressor;
              const primaryStop = render.player?.confirmed;
              if (Array.isArray(primaryStop) && primaryStop.length === 2) {
                await command(`walk ${primaryStop[0]} ${primaryStop[1]}`);
              }
              await recordControllerEvent({
                role: 'primary',
                kind: 'task-drop-route-stalled-objective-aggressor-accepted',
                name: step.name,
                targetId: stalledObjectiveAggressor.id,
                targetPosition: [
                  stalledObjectiveAggressor.world_x,
                  stalledObjectiveAggressor.world_y,
                ],
                routeTargetId: routeDestination.targetId ?? null,
                confirmed: render.player?.confirmed ?? null,
              });
              break;
            }
            if (!routeMountFallbackAttempted.has('primary')) {
              routeMountFallbackAttempted.add('primary');
              await recordControllerEvent({
                role: 'primary',
                kind: 'production-route-foot-path-stalled',
                name: step.name,
                confirmed: render.player?.confirmed ?? null,
                destination: [routeDestination.x, routeDestination.y],
              });
              await ensureMountedForNavigation(page, 'primary', render, step.name);
            }
            await recordControllerEvent({
              role: 'primary',
              kind: 'continue-production-route-segment',
              destination: [routeDestination.x, routeDestination.y],
            });
            await command(`walk ${routeDestination.x} ${routeDestination.y}`);
          }
          const followPrimary = !targetRegroupActive
            && !transitRegroupActive
            && !regroupResumedThisTick
            && routePartnerRender
            && elapsed > 0
            && !partnerArrived
            && elapsed % (step.partyFollowEveryMs ?? 5_000) === 0
            ? partyRouteFollowDestination(
              render,
              routePartnerRender,
              step.partyFollowThreshold ?? 512,
            )
            : null;
          if (followPrimary) {
            transitRegroupDestination = partyRouteRendezvousDestination(
              render,
              routePartnerRender,
              routeDestination,
              step.partyFollowThreshold ?? 512,
            );
            transitRegroupActive = true;
            lastTransitRegroupCommandMs = logicalMs;
            await recordControllerEvent({
              kind: 'task-drop-route-party-transit-regroup-start',
              name: step.name,
              targetId: routePoint.targetId ?? observedRouteTarget?.id ?? null,
              destination: [transitRegroupDestination.x, transitRegroupDestination.y],
              finalDestination: [routeDestination.x, routeDestination.y],
              lag: [followPrimary.lagX, followPrimary.lagY],
              anchorRole: transitRegroupDestination.role,
            });
            await command(
              `walk ${transitRegroupDestination.x} ${transitRegroupDestination.y}`,
            );
            await partnerCommand(
              `walk ${transitRegroupDestination.x} ${transitRegroupDestination.y}`,
            );
          } else if (routePartnerRender
            && !targetRegroupActive
            && !transitRegroupActive
            && !regroupResumedThisTick
            && elapsed > 0
            && routeEndedBeforeTarget(routePartnerRender, partnerArrived)) {
            if (!routeMountFallbackAttempted.has('partner')) {
              routeMountFallbackAttempted.add('partner');
              await recordControllerEvent({
                role: 'partner',
                kind: 'production-route-foot-path-stalled',
                name: step.name,
                confirmed: routePartnerRender.player?.confirmed ?? null,
                destination: [routeDestination.x, routeDestination.y],
              });
              await ensureMountedForNavigation(
                combatPartnerPage,
                'partner',
                routePartnerRender,
                step.name,
              );
            }
            await recordControllerEvent({
              role: 'partner',
              kind: 'continue-production-route-segment',
              destination: [routeDestination.x, routeDestination.y],
            });
            await partnerCommand(`walk ${routeDestination.x} ${routeDestination.y}`);
          }
          if (elapsed % 30_000 === 0) {
            await recordControllerEvent({
              kind: 'production-route-sample',
              routePoint,
              routeDestination,
              elapsed,
              primary: {
                map: render.map_name,
                confirmed: render.player?.confirmed,
                moving: render.player?.moving,
                waypoints: render.player?.waypoints_remaining,
                target: primaryTarget?.id ?? null,
              },
              partner: routePartnerRender ? {
                map: routePartnerRender.map_name,
                confirmed: routePartnerRender.player?.confirmed,
                moving: routePartnerRender.player?.moving,
                waypoints: routePartnerRender.player?.waypoints_remaining,
                target: partnerTarget?.id ?? null,
              } : null,
            });
          }
          if (primaryArrived && partnerArrived) {
            // The source path stops one cell short of an occupied monster
            // cell: inside the 128x64 route tolerance but outside the strict
            // 64x32 approach. The combat loop's entity click performs that
            // final approach, so an observed live objective is the target.
            if (!target && primaryTarget) {
              target = primaryTarget;
              await recordControllerEvent({
                kind: 'task-drop-route-arrived-outside-approach',
                name: step.name,
                targetId: primaryTarget.id,
                targetPosition: [primaryTarget.world_x, primaryTarget.world_y],
                primary: render.player?.confirmed ?? null,
              });
            }
            break;
          }
          if (elapsed === routeAdvanceDeadlineMs) break;
          const delta = Math.min(step.routeAdvanceMs, routeAdvanceDeadlineMs - elapsed);
          await clock.advance(delta);
          logicalMs += delta;
        }
      }
      if (!target) throw new Error(`no live ${step.name} is available for combat objectives`);
      if (step.stopAfterRoute === true) {
        const finalPartnerRender = combatPartnerPage
          ? await readRender(combatPartnerPage)
          : null;
        await recordControllerEvent({
          kind: 'party-production-route-complete',
          name: step.name,
          target: {
            id: target.id,
            position: [target.world_x, target.world_y],
          },
          primary: {
            map: render.map_name,
            confirmed: render.player?.confirmed ?? null,
          },
          partner: finalPartnerRender ? {
            map: finalPartnerRender.map_name,
            confirmed: finalPartnerRender.player?.confirmed ?? null,
          } : null,
        });
        return;
      }
      render = await ensureDismountedForCombat(page, 'primary', step.name);
      if (combatPartnerPage && !partnerRetiredDuringRoute) {
        await ensureDismountedForCombat(combatPartnerPage, 'partner', step.name);
      }
      if ((render.player?.life ?? 1) <= 0) {
        throw new Error(`primary died before starting combat objectives against ${step.name}`);
      }
      const precombatRecoveryThreshold = Number.isFinite(render.player?.life_max)
        ? Math.min(
          step.recoveryTriggerLife ?? Number.POSITIVE_INFINITY,
          Math.max(
            render.player.life_max - (step.recoveryAmount ?? 60),
            Math.floor(render.player.life_max * (step.recoveryTriggerFraction ?? 0.8)),
          ),
        )
        : Number.NEGATIVE_INFINITY;
      while (Number.isFinite(render.player?.life)
        && Number.isFinite(render.player?.life_max)
        && render.player.life < render.player.life_max
        && render.player.life <= precombatRecoveryThreshold) {
        const beforeQuantity = (render.inventory_state?.bag ?? [])
          .filter((item) => item.name === (step.recoveryItem ?? '坤灵丹'))
          .reduce((total, item) => total + item.quantity, 0);
        if (beforeQuantity <= 0) break;
        const itemUse = await submitItemUseWithAck(
          page,
          render,
          recoveryCommand(render, step.recoveryItem ?? '坤灵丹'),
          step.recoveryItem ?? '坤灵丹',
        );
        render = itemUse.render;
        if (!itemUse.accepted) break;
        await clock.advance(step.recoveryAdvanceMs ?? 100);
        logicalMs += step.recoveryAdvanceMs ?? 100;
        render = await readRender(page);
        render = await settleItemUse(
          page,
          render,
          step.recoveryItem ?? '坤灵丹',
          beforeQuantity,
        );
        const afterQuantity = (render.inventory_state?.bag ?? [])
          .filter((item) => item.name === (step.recoveryItem ?? '坤灵丹'))
          .reduce((total, item) => total + item.quantity, 0);
        if (afterQuantity >= beforeQuantity) break;
      }
      let partnerRender = combatPartnerPage && !partnerRetiredDuringRoute
        ? await readRender(combatPartnerPage)
        : null;
      const submitCombatSkillWithAck = async ({
        targetPage,
        roleCommand,
        skillId,
        targetId,
      }) => {
        // Source RecvSpcMagic only accepts a skill from m_QuickSkill: put it
        // on the F1–F10 bar through the normal typed assignment first.
        const quickSlot = quickBarSlotForSkill(
          (await readRender(targetPage)).hud?.quick_skill_ids,
          skillId,
        );
        if (quickSlot != null) {
          await roleCommand(`assignskill ${skillId} ${quickSlot}`);
          let placed = false;
          for (let waitMs = 0; waitMs <= 5_000 && !placed; waitMs += 100) {
            await clock.advance(100);
            logicalMs += 100;
            placed = ((await readRender(targetPage)).hud?.quick_skill_ids ?? [])
              .includes(skillId);
          }
          if (!placed) {
            throw new Error(`quick-bar assignment was not applied: ${skillId}/${quickSlot}`);
          }
          await recordControllerEvent({
            kind: 'combat-skill-assigned-to-quick-bar',
            skillId,
            slot: quickSlot,
          });
        }
        for (let attempt = 1; attempt <= 3; attempt += 1) {
          const before = await readRender(targetPage);
          const beforeSequence = before.last_action_seq ?? 0;
          await roleCommand(`castat ${skillId} ${targetId}`);
          let current = before;
          let acknowledged = false;
          for (let waitMs = 0; waitMs <= 5_000; waitMs += 100) {
            current = await readRender(targetPage);
            if ((current.last_action_seq ?? 0) > beforeSequence
              && actionKindCode(current.last_action) === 2
              && current.last_action?.target_id === targetId) {
              acknowledged = true;
              break;
            }
            if (waitMs === 5_000) break;
            await clock.advance(100);
            logicalMs += 100;
          }
          if (!acknowledged) {
            throw new Error(`skill cast action was not acknowledged: ${skillId}/${targetId}`);
          }
          if (current.last_action?.reason !== 'invalid-target' || attempt === 3) {
            return { render: current, beforeSequence, attempts: attempt };
          }
          // A source-script spawn and its presentation can cross the response
          // boundary one event-loop turn before the map entity index becomes
          // queryable. Retry only that exact non-leaking identity rejection;
          // every other server reason is authoritative and returned at once.
          await clock.advance(100);
          logicalMs += 100;
        }
        throw new Error(`skill cast retry exhausted: ${skillId}/${targetId}`);
      };
      let lastPrimarySkillCommandMs = Number.NEGATIVE_INFINITY;
      let lastPrimarySkillTargetId = null;
      let lastPrimarySkillTargetHp = null;
      let acceptedPrimarySkillCasts = 0;
      // Mana the next primary skill waits for after an insufficient-resources
      // refusal: each cast stands the hero first, so re-sending a starved
      // cast every cycle stopped the basic attack (三叶花魔 death).
      let primarySkillManaFloor = 0;
      let lastPartnerSkillCommandMs = Number.NEGATIVE_INFINITY;
      let primaryObjectiveClaimEstablished = false;
      // A learned skill starts at source level zero and cannot be cast or put
      // on the quick bar until its free first proficiency level is taken
      // (the same upskill capture-pet uses).
      const workflowSkillLevel = (candidateRender, skillId) =>
        (candidateRender.test_character?.skill_levels ?? [])
          .find(([id]) => id === skillId)?.[1];
      if (step.requireCombatSkillCast === true
        && typeof step.combatSkillId === 'string'
        && workflowSkillLevel(render, step.combatSkillId) === 0) {
        await command(`upskill ${step.combatSkillId}`);
        for (let waitMs = 0; waitMs <= 5_000
          && !render.combat_skill_ids?.includes(step.combatSkillId); waitMs += 100) {
          await clock.advance(100);
          logicalMs += 100;
          render = await readRender(page);
        }
        await recordControllerEvent({
          kind: 'combat-skill-first-level-taken',
          skillId: step.combatSkillId,
          level: workflowSkillLevel(render, step.combatSkillId) ?? null,
        });
      }
      if (step.requireCombatSkillCast === true
        && (typeof step.combatSkillId !== 'string'
          || !render.combat_skill_ids?.includes(step.combatSkillId))) {
        throw new Error(
          `workflow combat skill is not learned by ${render.character_state?.profession ?? 'unknown'}: `
          + `${step.combatSkillId ?? 'unresolved'}`,
        );
      }
      const rangedOpeningDestination = step.requireCombatSkillCast === true
        ? rangedOpeningApproachDestination(render, target)
        : null;
      if (rangedOpeningDestination) {
        await recordControllerEvent({
          kind: 'combat-dismount-reapproach-selected',
          role: 'primary',
          enemyName: step.name,
          targetId: target.id,
          from: render.player?.confirmed ?? null,
          destination: [rangedOpeningDestination.x, rangedOpeningDestination.y],
        });
        await command(`walk ${rangedOpeningDestination.x} ${rangedOpeningDestination.y}`);
        let previousStationary = null;
        let reached = false;
        const maxReapproachMs = step.maxRouteAdvanceMs ?? 1_200_000;
        const reapproachAdvanceMs = step.routeAdvanceMs ?? 1_000;
        for (let elapsed = 0; elapsed <= maxReapproachMs; elapsed += reapproachAdvanceMs) {
          render = await readRender(page);
          const liveTarget = (render.entities ?? []).find((entity) => entity.id === target.id);
          if (liveTarget) target = liveTarget;
          if (inSourceMagicTargetRange(render, target)) {
            // Source CastSkill is itself authoritative for interrupting the
            // walk/cast transition. Sending an extra stop-walk here lets an
            // actively pursuing monster pull the actor between adjacent cells
            // forever even though the inclusive spell rectangle was reached.
            reached = true;
            break;
          }
          const confirmed = render.player?.confirmed;
          const stationaryKey = combatActorIsStationary(render)
            && Array.isArray(confirmed)
            && confirmed.length === 2
            ? `${confirmed[0]}:${confirmed[1]}`
            : null;
          if (elapsed > 0 && stationaryKey && stationaryKey !== previousStationary) {
            previousStationary = stationaryKey;
            await recordControllerEvent({
              kind: 'combat-dismount-reapproach-segment-continued',
              role: 'primary',
              enemyName: step.name,
              targetId: target.id,
              confirmed,
              destination: [rangedOpeningDestination.x, rangedOpeningDestination.y],
            });
            await command(`walk ${rangedOpeningDestination.x} ${rangedOpeningDestination.y}`);
          }
          if (elapsed === maxReapproachMs) break;
          const delta = Math.min(reapproachAdvanceMs, maxReapproachMs - elapsed);
          await clock.advance(delta);
          logicalMs += delta;
        }
        if (!reached) {
          throw new Error(
            `primary could not reapproach ${step.name} after retreat dismount: ${target.id}`,
          );
        }
        await recordControllerEvent({
          kind: 'combat-dismount-reapproach-succeeded',
          role: 'primary',
          enemyName: step.name,
          targetId: target.id,
          confirmed: render.player?.confirmed ?? null,
        });
      }
      // Since ea6c38ca3 the client casts like KmGame::UseQuickSkill: only
      // from NPC_STAND, and while running it first stops at the next path
      // point. Judge the 400x300 opening range from where the player will
      // actually cast, after the run has settled, against the target's
      // current position.
      if (typeof step.combatSkillId === 'string'
        && render.combat_skill_ids?.includes(step.combatSkillId)) {
        const standing = (value) => value.player?.moving !== true
          && value.player?.run_active !== true && value.player?.server_motion == null;
        for (let settleMs = 0; settleMs < 20_000; settleMs += 100) {
          target = render.entities?.find((entity) => entity.id === target.id) ?? target;
          if (standing(render)) {
            if (inSourceMagicTargetRange(render, target)) break;
            // Stopped short (or the target moved): walk on into the opening
            // rectangle and settle again before casting.
            const next = rangedOpeningApproachDestination(render, target);
            if (!next) break;
            await command(`walk ${next.x} ${next.y}`);
          }
          await clock.advance(100);
          logicalMs += 100;
          render = await readRender(page);
        }
        target = render.entities?.find((entity) => entity.id === target.id) ?? target;
      }
      if (step.requireCombatSkillCast === true
        && !inSourceMagicTargetRange(render, target)) {
        throw new Error(
          `workflow combat skill target is outside source range: ${step.combatSkillId}/${target.id}`,
        );
      }
      if (typeof step.combatSkillId === 'string'
        && render.combat_skill_ids?.includes(step.combatSkillId)
        && inSourceMagicTargetRange(render, target)) {
        const skillCast = await submitCombatSkillWithAck({
          targetPage: page,
          roleCommand: command,
          skillId: step.combatSkillId,
          targetId: target.id,
        });
        render = skillCast.render;
        const { beforeSequence } = skillCast;
        lastPrimarySkillCommandMs = logicalMs;
        lastPrimarySkillTargetId = target.id;
        lastPrimarySkillTargetHp = Number(target.hp);
        primaryObjectiveClaimEstablished = (render.last_action_seq ?? 0) > beforeSequence
          && actionKindCode(render.last_action) === 2
          && actionResultCode(render.last_action) === 1
          && render.last_action?.target_id === target.id;
        if (primaryObjectiveClaimEstablished) acceptedPrimarySkillCasts += 1;
        primarySkillManaFloor = skillManaFloorAfterCast(render, primarySkillManaFloor);
        await recordControllerEvent({
          kind: 'combat-primary-ranged-skill-opened',
          skillId: step.combatSkillId,
          targetId: target.id,
          beforeSequence,
          afterSequence: render.last_action_seq ?? null,
          attempts: skillCast.attempts,
          lastAction: render.last_action ?? null,
        });
        if (!primaryObjectiveClaimEstablished) {
          if (rangedSkillOpeningMayFallbackToBasicAttack(render, target, {
            required: step.requireCombatSkillCast === true,
          })) {
            await recordControllerEvent({
              kind: 'combat-primary-ranged-skill-cooldown-fallback',
              skillId: step.combatSkillId,
              targetId: target.id,
              beforeSequence,
              afterSequence: render.last_action_seq ?? null,
              lastAction: render.last_action ?? null,
            });
            render = await resumeCombatWithAck(page, render, target, command);
          } else {
            throw new Error(
              `primary ranged skill opening was rejected: ${step.combatSkillId}/`
              + `${render.last_action?.reason ?? 'unacknowledged'}`,
            );
          }
        }
      } else {
        render = await resumeCombatWithAck(page, render, target, command);
      }
      let lastAttackCommandMs = logicalMs;
      // Consecutive attack retries that produced neither an action outcome
      // nor any movement (see the unreachable-target rule below).
      let unansweredAttackRetries = 0;
      let lastRetryObservation = null;
      let lastPartnerAttackCommandMs = Number.NEGATIVE_INFINITY;
      let lastRecoveryCommandMs = Number.NEGATIVE_INFINITY;
      let lastPartnerRecoveryCommandMs = Number.NEGATIVE_INFINITY;
      let recoveryBlockedUntilMs = Number.NEGATIVE_INFINITY;
      let partnerRecoveryBlockedUntilMs = Number.NEGATIVE_INFINITY;
      let partnerDisengaged = partnerRetiredDuringRoute;
      let partnerRetiredFromCombat = partnerRetiredDuringRoute;
      let partnerContributionStartHp = null;
      let partnerContributionStartedMs = Number.NEGATIVE_INFINITY;
      let partnerContributionOrigin = null;
      let partnerReacquireOrigin = null;
      let partnerReturnDeferredTargetId = null;
      let lastObservedTargetHp = Number(target.hp);
      let initialTargetHp = Number(target.hp);
      let lastTargetDamageMs = logicalMs;
      const lastPickupCommandMs = new Map();
      let reacquireRoutePoint = null;
      // Set once the controller walked back to populationTransitTarget after
      // its last carried aggressor died; reset by the next acquired target.
      let transitTargetResumed = false;
      let lastPopulationTransitTargetId = null;
      let populationTransitTarget = precombatPopulationTransitTarget;
      let clearingRouteAggressor = precombatPopulationTransitTarget != null;
      const restoreRoleToTrackedCombat = async ({
        targetPage,
        role,
        roleCommand,
        deadRender,
        trackedTarget,
        preferredItemName,
      }) => {
        const recovered = await restoreZeroLifeAfterReturnCity({
          targetPage,
          role,
          render: deadRender,
          context: step.name,
          preferredItemName,
          eventKind: `combat-${role}-return-city-revival`,
        });
        let current = recovered.render;
        let currentTarget = trackedTarget;
        if (current.map_name !== recovered.deathMap) {
          if (role === 'partner') {
            await recordControllerEvent({
              kind: 'combat-partner-cross-map-regroup-route',
              enemyName: step.name,
              targetId: currentTarget.id,
              deathMap: recovered.deathMap,
              returnMap: current.map_name,
            });
            // navigateControllerToMap is deliberately party-authoritative:
            // it plans from the primary and proves that both real clients
            // finish together.  When only the teammate returned to their
            // earlier city checkpoint, first take the primary there through
            // the original portal graph, then bring the reunited party back
            // to the fight.  This avoids teleporting the teammate or silently
            // retiring them from a carried-aggressor fight.
            await command('disengage');
            await partnerCommand('disengage');
            await navigateControllerToMap(current.map_name);
            await recordControllerEvent({
              kind: 'combat-partner-cross-map-regroup-complete',
              enemyName: step.name,
              targetId: currentTarget.id,
              map: current.map_name,
            });
            await navigateControllerToMap(recovered.deathMap);
          } else {
            await recordControllerEvent({
              kind: 'combat-primary-cross-map-return-route',
              enemyName: step.name,
              targetId: currentTarget.id,
              deathMap: recovered.deathMap,
              returnMap: current.map_name,
            });
            // The original return point may be several regions away from the
            // fight. Reuse the same audited portal catalogue and two-player
            // navigation as ordinary story travel, then resume the exact typed
            // actor below. This intentionally allows a teammate already on the
            // death map (or already at an intermediate destination) to be
            // deferred and reunited by navigateControllerToMap.
            await navigateControllerToMap(recovered.deathMap);
          }
          current = await readRender(targetPage);
          if (current.map_name !== recovered.deathMap) {
            throw new Error(
              `${role} did not return from ${recovered.returnMap ?? 'return city'} `
              + `to combat map ${recovered.deathMap}`,
            );
          }
        }
        await roleCommand('disengage');
        current = await readRender(targetPage);
        if (!await ensureMountedForNavigation(
          targetPage,
          role,
          current,
          `${step.name} death return`,
        )) {
          throw new Error(`${role} could not mount while returning to ${step.name}`);
        }
        await roleCommand(`walk ${currentTarget.world_x} ${currentTarget.world_y}`);
        let arrived = false;
        let carriedAggroEscape = null;
        const escapedAggressorIds = new Set();
        for (let returnElapsed = 0;
          returnElapsed <= step.maxRouteAdvanceMs;
          returnElapsed += step.routeAdvanceMs) {
          current = await readRender(targetPage);
          if (step.navigationRecovery !== false) {
            current = await recoverDuringNavigation(
              targetPage,
              role,
              current,
              `${step.name} death return`,
              roleCommand,
              { allowCrossMapReturn: true },
            );
            if (current.map_name !== recovered.deathMap) {
              const regrouped = await regroupControllerPartyAfterNavigationReturn({
                expectedMap: recovered.deathMap,
                context: `${step.name} death return`,
              });
              current = role === 'primary'
                ? regrouped.primaryRender
                : regrouped.partnerRender;
              await roleCommand(`walk ${currentTarget.world_x} ${currentTarget.world_y}`);
            }
          }
          const observed = (current.entities ?? [])
            .find((entity) => entity.id === currentTarget.id);
          currentTarget = latestTypedCombatTarget(currentTarget, observed);
          if (observed && observed.hp <= 0) break;
          const stopped = current.player?.server_motion == null
            && current.player?.moving === false
            && current.player?.run_active === false
            && current.player?.path_waiting === false
            && Number(current.player?.waypoints_remaining ?? 0) === 0;
          if (carriedAggroEscape) {
            const trackedAggressor = (current.entities ?? [])
              .find((entity) => entity.id === carriedAggroEscape.aggressorId);
            if (!trackedAggressor
              || !inPopulationTargetDangerRectangle(current, trackedAggressor)) {
              await recordControllerEvent({
                kind: `combat-${role}-return-carried-aggro-cleared`,
                enemyName: step.name,
                targetId: currentTarget.id,
                aggressorId: carriedAggroEscape.aggressorId,
                escapePoint: carriedAggroEscape.escapePoint,
                confirmed: current.player?.confirmed ?? null,
              });
              escapedAggressorIds.add(carriedAggroEscape.aggressorId);
              carriedAggroEscape = null;
              await roleCommand(`walk ${currentTarget.world_x} ${currentTarget.world_y}`);
            } else {
              if (stopped) {
                await roleCommand(
                  `walk ${carriedAggroEscape.escapePoint.x} `
                  + `${carriedAggroEscape.escapePoint.y}`,
                );
              }
              if (returnElapsed % 30_000 === 0) {
                await recordControllerEvent({
                  kind: `combat-${role}-return-carried-aggro-sample`,
                  enemyName: step.name,
                  targetId: currentTarget.id,
                  aggressorId: trackedAggressor.id,
                  aggressorName: trackedAggressor.name,
                  aggressorPosition: [trackedAggressor.world_x, trackedAggressor.world_y],
                  escapePoint: carriedAggroEscape.escapePoint,
                  confirmed: current.player?.confirmed ?? null,
                });
              }
              if (returnElapsed === step.maxRouteAdvanceMs) break;
              const delta = Math.min(
                step.routeAdvanceMs,
                step.maxRouteAdvanceMs - returnElapsed,
              );
              await clock.advance(delta);
              logicalMs += delta;
              continue;
            }
          }
          if (observed && inSourceAttackRectangle(current, observed)) {
            const nearbyAggressors = populationRouteAggressors(
              current,
              { targetId: currentTarget.id },
            );
            // A same-name population add is another authoritative source for
            // the exact task drop.  If the party was clearing an unrelated
            // carried aggressor, promote the attacking objective actor
            // instead of fleeing from a monster we explicitly need to kill.
            // Once the tracked target is already an objective actor, ignore
            // other same-name adds here and finish that one typed identity.
            const objectiveAggressor = selectPopulationObjectiveAggressor(
              current,
              { targetId: currentTarget.id },
              step.name,
              currentTarget.name,
            );
            if (objectiveAggressor) {
              const previousTarget = currentTarget;
              currentTarget = objectiveAggressor;
              clearingRouteAggressor = false;
              await recordControllerEvent({
                kind: `combat-${role}-return-objective-aggressor-accepted`,
                enemyName: step.name,
                previousTargetId: previousTarget.id,
                previousTargetName: previousTarget.name,
                targetId: currentTarget.id,
                targetPosition: [currentTarget.world_x, currentTarget.world_y],
                confirmed: current.player?.confirmed ?? null,
              });
              arrived = true;
              break;
            }
            const unrelatedAggressors = nearbyAggressors
              .filter((entity) => entity.name !== step.name);
            const acceptObjectiveThreats = populationObjectiveThreatsAreAcceptable({
              trackedName: currentTarget.name,
              objectiveName: step.name,
              unrelatedThreatCount: unrelatedAggressors.length,
              maxNearbyThreats: step.maxNearbyThreats ?? 1,
            });
            if (acceptObjectiveThreats && unrelatedAggressors.length > 0) {
              await recordControllerEvent({
                kind: `combat-${role}-return-single-unrelated-aggressor-accepted`,
                enemyName: step.name,
                targetId: currentTarget.id,
                targetPosition: [currentTarget.world_x, currentTarget.world_y],
                unrelatedAggressor: {
                  id: unrelatedAggressors[0].id,
                  name: unrelatedAggressors[0].name,
                  position: [
                    unrelatedAggressors[0].world_x,
                    unrelatedAggressors[0].world_y,
                  ],
                },
                unrelatedAggressorCount: unrelatedAggressors.length,
                maxNearbyThreats: step.maxNearbyThreats ?? 1,
                confirmed: current.player?.confirmed ?? null,
              });
            }
            const carriedAggressor = acceptObjectiveThreats
              ? null
              : unrelatedAggressors[0] ?? null;
            const escapeCandidates = [
              ...route.slice(routeCursor),
              ...route.slice(0, routeCursor),
            ];
            const escapePoint = carriedAggressor
              ? escapeCandidates.find((point) => point.targetId !== currentTarget.id
                && (Math.abs(point.x - currentTarget.world_x) > 512
                  || Math.abs(point.y - currentTarget.world_y) > 256))
              : null;
            const persistentAggressor = carriedAggressor
              && escapedAggressorIds.has(carriedAggressor.id);
            const nextRoutePoint = persistentAggressor
              ? route.slice(routeCursor).find((point) => typeof point.targetId === 'string'
                && point.targetId !== currentTarget.id)
              : null;
            if (persistentAggressor && nextRoutePoint) {
              const nextRouteIndex = route.indexOf(nextRoutePoint, routeCursor);
              const previousTarget = currentTarget;
              const revisitKey = previousTarget.id;
              const revisitQueued = !deferredAggroRouteKeys.has(revisitKey);
              if (revisitQueued) {
                deferredAggroRouteKeys.add(revisitKey);
                route.push({
                  x: previousTarget.world_x,
                  y: previousTarget.world_y,
                  targetId: previousTarget.id,
                });
              }
              routeCursor = nextRouteIndex + 1;
              currentTarget = {
                id: nextRoutePoint.targetId,
                name: step.name,
                world_x: nextRoutePoint.x,
                world_y: nextRoutePoint.y,
                hp: null,
              };
              await recordControllerEvent({
                kind: `combat-${role}-return-persistent-aggro-target-deferred`,
                enemyName: step.name,
                previousTargetId: previousTarget.id,
                previousTargetPosition: [
                  previousTarget.world_x,
                  previousTarget.world_y,
                ],
                aggressorId: carriedAggressor.id,
                aggressorName: carriedAggressor.name,
                nextTargetId: currentTarget.id,
                nextTargetPosition: [currentTarget.world_x, currentTarget.world_y],
                revisitQueued,
              });
              await roleCommand(`walk ${currentTarget.world_x} ${currentTarget.world_y}`);
              if (returnElapsed === step.maxRouteAdvanceMs) break;
              const delta = Math.min(
                step.routeAdvanceMs,
                step.maxRouteAdvanceMs - returnElapsed,
              );
              await clock.advance(delta);
              logicalMs += delta;
              continue;
            }
            if (carriedAggressor && escapePoint) {
              carriedAggroEscape = {
                aggressorId: carriedAggressor.id,
                escapePoint,
              };
              await recordControllerEvent({
                kind: `combat-${role}-return-carried-aggro-escape`,
                enemyName: step.name,
                targetId: currentTarget.id,
                targetPosition: [currentTarget.world_x, currentTarget.world_y],
                aggressorId: carriedAggressor.id,
                aggressorName: carriedAggressor.name,
                aggressorPosition: [
                  carriedAggressor.world_x,
                  carriedAggressor.world_y,
                ],
                escapePoint,
                confirmed: current.player?.confirmed ?? null,
              });
              await roleCommand(`walk ${escapePoint.x} ${escapePoint.y}`);
              if (returnElapsed === step.maxRouteAdvanceMs) break;
              const delta = Math.min(
                step.routeAdvanceMs,
                step.maxRouteAdvanceMs - returnElapsed,
              );
              await clock.advance(delta);
              logicalMs += delta;
              continue;
            }
            const confirmed = current.player?.confirmed;
            if (Array.isArray(confirmed) && confirmed.length === 2) {
              await roleCommand(`walk ${confirmed[0]} ${confirmed[1]}`);
            }
            arrived = true;
            break;
          }
          if (returnElapsed > 0 && stopped) {
            await roleCommand(`walk ${currentTarget.world_x} ${currentTarget.world_y}`);
          }
          if (returnElapsed === step.maxRouteAdvanceMs) break;
          const delta = Math.min(
            step.routeAdvanceMs,
            step.maxRouteAdvanceMs - returnElapsed,
          );
          await clock.advance(delta);
          logicalMs += delta;
        }
        if (!arrived) {
          const observed = (current.entities ?? [])
            .find((entity) => entity.id === currentTarget.id);
          if (!observed || observed.hp > 0) {
            throw new Error(`${role} did not return to tracked ${step.name} after revival`);
          }
          return { render: current, target: currentTarget, resumed: false };
        }
        current = await ensureDismountedForCombat(targetPage, role, step.name);
        current = await resumeCombatWithAck(
          targetPage,
          current,
          currentTarget,
          roleCommand,
        );
        await recordControllerEvent({
          kind: `combat-${role}-return-transit-complete`,
          enemyName: step.name,
          targetId: currentTarget.id,
          confirmed: current.player?.confirmed ?? null,
          deathMap: recovered.deathMap,
        });
        return { render: current, target: currentTarget, resumed: true };
      };
      const restorePrimaryToTrackedCombat = (deadRender, trackedTarget) =>
        restoreRoleToTrackedCombat({
          targetPage: page,
          role: 'primary',
          roleCommand: command,
          deadRender,
          trackedTarget,
          preferredItemName: step.recoveryItem ?? '坤灵丹',
        });
      for (let elapsed = 0; elapsed <= step.maxCombatMs; elapsed += step.combatAdvanceMs) {
        render = await readRender(page);
        partnerRender = combatPartnerPage && !partnerRetiredFromCombat
          ? await readRender(combatPartnerPage)
          : null;
        if (elapsed % (step.combatTraceEveryMs ?? 5_000) === 0) {
          const tracedTarget = (render.entities ?? []).find((entity) => entity.id === target.id);
          const medicineCount = (state) => (state?.inventory_state?.bag ?? [])
            .filter((item) => item.name === (step.recoveryItem ?? '坤灵丹'))
            .reduce((total, item) => total + item.quantity, 0);
          await recordControllerEvent({
            kind: 'combat-sample',
            elapsed,
            target: {
              id: target.id,
              hp: tracedTarget?.hp ?? null,
              position: tracedTarget
                ? [tracedTarget.world_x, tracedTarget.world_y]
                : null,
            },
            primary: {
              life: render.player?.life,
              medicines: medicineCount(render),
              confirmed: render.player?.confirmed,
              predicted: render.player?.predicted ?? null,
              action: render.player?.action ?? null,
              navigation: {
                moving: render.player?.moving ?? null,
                runActive: render.player?.run_active ?? null,
                pathWaiting: render.player?.path_waiting ?? null,
                waypointsRemaining: render.player?.waypoints_remaining ?? null,
                routeDestination: render.player?.route_destination ?? null,
                lastNavigationRequest: render.player?.last_navigation_request ?? null,
                serverMotion: render.player?.server_motion != null,
              },
              control: render.control ?? render.player?.control ?? null,
              combat: render.combat ?? null,
              lastAction: render.last_action ?? null,
              lastActionSeq: render.last_action_seq ?? null,
            },
            partner: partnerRender ? {
              life: partnerRender.player?.life,
              medicines: medicineCount(partnerRender),
              lastAction: partnerRender.last_action ?? null,
            } : null,
            floorItems: (render.entities ?? [])
              .filter((entity) => entity.kind === 'item' || entity.kind === 'floor_item')
              .map((entity) => ({
                id: entity.id,
                name: entity.name,
                x: entity.world_x,
                y: entity.world_y,
              })),
            objectives: (render.tasks ?? [])
              .find((task) => task.title === objectiveTaskId)?.objectives ?? [],
          });
          console.log(
            `  combat ${elapsed}ms: target=${tracedTarget?.hp ?? 'gone'} `
            + `primary=${render.player?.life ?? '?'} meds=${medicineCount(render)} `
            + `partner=${partnerRender?.player?.life ?? '-'} meds=${medicineCount(partnerRender)}`,
          );
        }
        const complete = step.objectives.every((objective) =>
          combatObjectiveReached(render, objective));
        const implicitComplete = step.implicitCombatGate
          && implicitCombatGateReached(render, step.implicitCombatGate);
        if (complete || implicitComplete) {
          if (step.requireCombatSkillCast === true && acceptedPrimarySkillCasts === 0) {
            throw new Error(
              `combat objectives completed without an accepted workflow skill cast: `
              + `${step.combatSkillId}/${step.name}`,
            );
          }
          if (implicitComplete) {
            await recordControllerEvent({
              kind: 'implicit-scripted-combat-complete',
              taskId: objectiveTaskId,
              target: step.implicitCombatGate.target,
              sourceVariable: step.implicitCombatGate.source_variable,
            });
          }
          await recordControllerEvent({
            kind: 'combat-objectives-complete',
            taskId: objectiveTaskId,
            enemyName: step.name,
            objectives: step.objectives,
            taskObjectives: (render.tasks ?? [])
              .find((task) => task.title === objectiveTaskId)?.objectives ?? [],
            inventory: (render.inventory_state?.bag ?? [])
              .filter((item) => step.objectives.some((objective) =>
                objective.kind === 'item' && objective.target === item.name))
              .map((item) => ({
                name: item.name,
                quantity: item.quantity,
                index: item.index,
              })),
          });
          // A strong owned summon can legally finish the scripted actor while
          // the player is still following the production click-to-chase route.
          // End that stale route through C2sStand and establish a stationary
          // typed boundary before the next provider visit attempts to mount.
          const primaryBeforeStand = render.player?.confirmed ?? null;
          await command('disengage');
          render = await waitPageUntil(
            page,
            `primary stationary after ${step.name} objective completion`,
            30_000,
            combatActorIsStationary,
          );
          if (combatPartnerPage && partnerRender) {
            const partnerBeforeStand = partnerRender.player?.confirmed ?? null;
            await partnerCommand('disengage');
            partnerRender = await waitPageUntil(
              combatPartnerPage,
              `partner stationary after ${step.name} objective completion`,
              30_000,
              combatActorIsStationary,
            );
            await recordControllerEvent({
              role: 'partner',
              kind: 'combat-objective-completion-stationary',
              enemyName: step.name,
              before: partnerBeforeStand,
              confirmed: partnerRender.player?.confirmed ?? null,
            });
          }
          await recordControllerEvent({
            role: 'primary',
            kind: 'combat-objective-completion-stationary',
            enemyName: step.name,
            before: primaryBeforeStand,
            confirmed: render.player?.confirmed ?? null,
          });
          await capture(`acquired-${step.objectives.map((objective) => objective.target).join('-')}`);
          return;
        }
        if ((render.player?.life ?? 1) <= 0) {
          const previousTargetId = target.id;
          const ownerDeathCount = (primaryDeathsByTarget.get(target.id) ?? 0) + 1;
          primaryDeathsByTarget.set(target.id, ownerDeathCount);
          if (partyCombatShouldAbandonTargetAfterOwnerDeaths({
            targetId: target.id,
            partnerReturnDeferredTargetId,
            ownerDeathCount,
            maxOwnerDeathsPerTarget: step.maxOwnerDeathsPerTarget ?? 2,
          })) {
            const recovered = await restoreZeroLifeAfterReturnCity({
              targetPage: page,
              role: 'primary',
              render,
              context: `${step.name} target abandonment`,
              preferredItemName: step.recoveryItem ?? '坤灵丹',
              eventKind: 'combat-primary-return-city-revival',
            });
            render = recovered.render;
            await command('disengage');
            if (combatPartnerPage) {
              await partnerCommand('disengage');
              partnerRender = await readRender(combatPartnerPage);
            }
            abandonedCombatTargetIds.add(target.id);
            const removedBeforeCursor = route
              .slice(0, routeCursor)
              .filter((point) => point.targetId === target.id).length;
            const remainingRoute = route
              .filter((point) => point.targetId !== target.id);
            route.splice(0, route.length, ...remainingRoute);
            routeCursor = Math.max(0, routeCursor - removedBeforeCursor);
            await recordControllerEvent({
              kind: 'combat-target-abandoned-after-owner-deaths',
              enemyName: step.name,
              targetId: target.id,
              ownerDeathCount,
              maxOwnerDeathsPerTarget: step.maxOwnerDeathsPerTarget ?? 2,
              primaryConfirmed: render.player?.confirmed ?? null,
              partnerConfirmed: partnerRender?.player?.confirmed ?? null,
              remainingRouteTargets: route.length - routeCursor,
            });
            partnerReturnDeferredTargetId = null;
            partnerDisengaged = partnerRetiredFromCombat;
            target = { ...target, hp: 0 };
            lastRecoveryCommandMs = logicalMs;
            recoveryBlockedUntilMs = Number.NEGATIVE_INFINITY;
            continue;
          }
          const partnerPausedForOwnerReturn = combatPartnerPage
            && partyCombatShouldPauseForOwnerDeath({
              partnerLife: partnerRender?.player?.life,
              partnerDisengaged,
              partnerRetiredFromCombat,
            });
          if (partnerPausedForOwnerReturn) {
            await partnerCommand('disengage');
            partnerDisengaged = true;
            const partnerObservedTarget = (partnerRender?.entities ?? [])
              .find((entity) => entity.id === target.id);
            const retreat = partyCombatOwnerDeathRetreatDestination({
              target,
              contributionOrigin: partnerContributionOrigin,
              routePoints: route,
              partnerConfirmed: partnerRender?.player?.confirmed,
            });
            if (retreat) {
              await partnerCommand(`walk ${retreat.x} ${retreat.y}`);
            }
            await recordControllerEvent({
              kind: 'combat-partner-paused-for-primary-death-return',
              targetId: target.id,
              targetHp: partnerObservedTarget?.hp ?? null,
              partnerLife: partnerRender?.player?.life ?? null,
              retreat,
            });
          }
          const restored = await restorePrimaryToTrackedCombat(render, target);
          render = restored.render;
          target = restored.target;
          lastRecoveryCommandMs = logicalMs;
          recoveryBlockedUntilMs = Number.NEGATIVE_INFINITY;
          if (restored.resumed) lastAttackCommandMs = logicalMs;
          if (combatPartnerPage && restored.resumed && partnerRetiredFromCombat) {
            const reunitedPartner = await readRender(combatPartnerPage);
            if (reunitedPartner.map_name === render.map_name
              && (reunitedPartner.player?.life ?? 0) > 0) {
              partnerRetiredFromCombat = false;
              partnerDisengaged = true;
              partnerRender = reunitedPartner;
              await recordControllerEvent({
                kind: 'combat-partner-return-defer-rejoined-after-owner-return',
                enemyName: step.name,
                targetId: target.id,
                map: reunitedPartner.map_name,
                partnerLife: reunitedPartner.player.life,
              });
            }
          }
          if (combatPartnerPage && restored.resumed && !partnerRetiredFromCombat) {
            const restoredTarget = (render.entities ?? [])
              .find((entity) => entity.id === target.id);
            target = latestTypedCombatTarget(target, restoredTarget);
            partnerRender = await readRender(combatPartnerPage);
            if (partnerReturnDeferredTargetId != null
              && partnerReturnDeferredTargetId !== target.id) {
              const previousDeferredTargetId = partnerReturnDeferredTargetId;
              partnerReturnDeferredTargetId = target.id;
              await recordControllerEvent({
                kind: 'combat-partner-return-defer-carried-to-promoted-target',
                enemyName: step.name,
                previousTargetId: previousDeferredTargetId,
                targetId: target.id,
                targetHp: restoredTarget?.hp ?? target.hp ?? null,
                partnerConfirmed: partnerRender.player?.confirmed ?? null,
              });
            }
            if (partyCombatShouldResumeAfterOwnerReturn({
              partnerLife: partnerRender.player?.life,
              partnerRetiredFromCombat,
              partnerReturnDeferred: partnerReturnDeferredTargetId != null,
              pausedForOwnerReturn: partnerPausedForOwnerReturn,
              targetChanged: target.id !== previousTargetId,
              targetHp: restoredTarget?.hp,
              partnerStopHp: step.partnerStopHp ?? 45,
            })) {
              partnerRender = await ensureDismountedForCombat(
                combatPartnerPage,
                'partner',
                step.name,
              );
              partnerRender = await resumeCombatWithAck(
                combatPartnerPage,
                partnerRender,
                target,
                partnerCommand,
              );
              partnerDisengaged = false;
              lastPartnerAttackCommandMs = logicalMs;
              if (target.id !== previousTargetId) {
                partnerContributionStartHp = null;
                partnerContributionStartedMs = Number.NEGATIVE_INFINITY;
                partnerContributionOrigin = null;
              }
              await recordControllerEvent({
                kind: 'combat-partner-resumed-after-primary-death-return',
                targetId: target.id,
                previousTargetId,
                targetChanged: target.id !== previousTargetId,
                targetHp: restoredTarget.hp,
                partnerLife: partnerRender.player?.life ?? null,
              });
            }
          }
          continue;
        }
        if (partnerRender
          && (partnerRender.player?.life ?? 1) <= 0
          && !partnerRetiredFromCombat) {
          const ownerObservedTarget = (render.entities ?? [])
            .find((entity) => entity.id === target.id);
          const shouldDeferReturn = partyCombatShouldDeferPartnerDeathReturn({
            primaryLife: render.player?.life,
            targetHp: ownerObservedTarget?.hp ?? target.hp,
            partnerRetiredFromCombat,
          });
          const recovered = await restoreZeroLifeAfterReturnCity({
            targetPage: combatPartnerPage,
            role: 'partner',
            render: partnerRender,
            context: `${step.name} support defer`,
            preferredItemName: step.partnerRecoveryItem
              ?? step.recoveryItem
              ?? '坤灵丹',
            eventKind: 'combat-partner-return-city-revival',
          });
          partnerRender = recovered.render;
          lastPartnerRecoveryCommandMs = logicalMs;
          partnerRecoveryBlockedUntilMs = Number.NEGATIVE_INFINITY;
          partnerDisengaged = true;
          if (shouldDeferReturn) {
            partnerReturnDeferredTargetId = target.id;
            await partnerCommand('disengage');
            await recordControllerEvent({
              kind: 'combat-partner-return-deferred-until-target-resolved',
              enemyName: step.name,
              targetId: target.id,
              targetHp: ownerObservedTarget?.hp ?? target.hp ?? null,
              primaryLife: render.player?.life ?? null,
              deathMap: recovered.deathMap ?? null,
              returnMap: partnerRender.map_name,
              partnerLife: partnerRender.player?.life ?? null,
              partnerConfirmed: partnerRender.player?.confirmed ?? null,
            });
          }
        }
        let currentTarget = (render.entities ?? []).find((entity) => entity.id === target.id);
        // An abandoned (unreachable) target is treated as gone so the normal
        // reacquisition below selects another live objective enemy.
        if (currentTarget && abandonedCombatTargetIds.has(currentTarget.id)) currentTarget = null;
        // Population enemies keep their typed identity while moving.  Range
        // checks and click-to-chase must use the newest authoritative
        // coordinates, not the position captured when the route first found
        // the actor.  Otherwise a stale in-range decision sends AttackNow,
        // receives out-of-range forever, and never lets the production click
        // adapter chase the moving target again.
        target = latestTypedCombatTarget(target, currentTarget);
        if (currentTarget?.hp < lastObservedTargetHp) {
          lastObservedTargetHp = currentTarget.hp;
          lastTargetDamageMs = logicalMs;
          primaryObjectiveClaimEstablished = true;
        }
        if (step.partnerWithdrawAfterObservedDamage === true
          && !clearingRouteAggressor
          && !partnerDisengaged
          && Number.isFinite(partnerContributionStartHp)
          && Number.isFinite(currentTarget?.hp)
          && currentTarget.hp < partnerContributionStartHp
          && logicalMs - partnerContributionStartedMs
            >= (step.partnerMinimumContributionWindowMs ?? 500)) {
          await partnerCommand('disengage');
          partnerDisengaged = true;
          const retreat = partyCombatRetreatDestination(target, partnerContributionOrigin);
          if (retreat) {
            await partnerCommand(`walk ${retreat.x} ${retreat.y}`);
          }
          await recordControllerEvent({
            kind: 'combat-partner-contribution-complete',
            targetId: target.id,
            targetHpBefore: partnerContributionStartHp,
            targetHpAfter: currentTarget.hp,
            partnerLife: partnerRender?.player?.life ?? null,
            retreat,
          });
        }
        const primaryRecoveryThreshold = Number.isFinite(render.player?.life_max)
          ? Math.min(
            step.recoveryTriggerLife ?? Number.POSITIVE_INFINITY,
            Math.max(
              render.player.life_max - (step.recoveryAmount ?? 60),
              Math.floor(render.player.life_max * (step.recoveryTriggerFraction ?? 0.8)),
            ),
          )
          : Number.NEGATIVE_INFINITY;
        let recovered = false;
        const primaryRecoveryItem = step.recoveryItem ?? '坤灵丹';
        if (currentTarget?.hp > 0
          && Number.isFinite(render.player?.life)
          && Number.isFinite(render.player?.life_max)
          && render.player.life <= primaryRecoveryThreshold
          && canAttemptCombatRecovery(render, primaryRecoveryItem)
          && logicalMs >= recoveryBlockedUntilMs
          && logicalMs - lastAttackCommandMs >= (step.minimumAttackWindowMs ?? 1_800)
          && logicalMs - lastRecoveryCommandMs >= (step.recoveryIntervalMs ?? 2_000)) {
          // Item use interrupts an attack. Heal to the requested ceiling in
          // one explicit recovery window, then restart combat once. Sending
          // use/click pairs every tick can continually reset the source attack
          // wind-up before it reaches its damage frame.
          const missingLife = Math.max(0, render.player.life_max - render.player.life);
          const recoveryLifeBefore = render.player.life;
          const calculatedRecoveryUses = Math.max(1, Math.ceil(
            missingLife / (step.recoveryLifePerItem ?? 150),
          ) + 1);
          const maxRecoveryUses = Math.min(
            calculatedRecoveryUses,
            step.recoveryMaxUsesPerWindow ?? calculatedRecoveryUses,
          );
          let recoveryUses = 0;
          let recoveryConsumed = 0;
          while (render.player.life < render.player.life_max
            && recoveryUses < maxRecoveryUses) {
            const itemName = primaryRecoveryItem;
            const beforeQuantity = recoveryItemQuantity(render, itemName);
            if (beforeQuantity <= 0) break;
            const itemUse = await submitItemUseWithAck(
              page,
              render,
              recoveryCommand(render, itemName),
              itemName,
            );
            render = itemUse.render;
            recoveryUses += 1;
            if (!itemUse.accepted) break;
            await clock.advance(step.recoveryAdvanceMs ?? 100);
            logicalMs += step.recoveryAdvanceMs ?? 100;
            render = await readRender(page);
            render = await settleItemUse(page, render, itemName, beforeQuantity);
            const afterQuantity = recoveryItemQuantity(render, itemName);
            if (afterQuantity >= beforeQuantity) break;
            recoveryConsumed += beforeQuantity - afterQuantity;
            // Source medicine has a one-second preparation/cooldown. A short
            // observation window cannot safely submit another item, but a
            // scenario that waits through the full source tick may continue
            // healing until its calculated recovery ceiling is reached.
            if ((step.recoveryAdvanceMs ?? 100) < 1_000) break;
          }
          await recordControllerEvent({
            kind: 'combat-recovery-window',
            role: 'primary',
            attempts: recoveryUses,
            consumed: recoveryConsumed,
            lifeBefore: recoveryLifeBefore,
            lifeAfter: render.player.life,
            lastAction: render.last_action ?? null,
          });
          lastRecoveryCommandMs = logicalMs;
          recovered = recoveryConsumed > 0;
          if (!recovered) {
            recoveryBlockedUntilMs = logicalMs + (step.recoveryRejectedBackoffMs ?? 1_000);
            // A rejected source item use can leave the old combat lock while
            // the local actor is standing. Explicitly clear it with the
            // production C2sStand path, then reacquire the same typed entity;
            // a bare repeated attack packet is rejected by that stale lock.
            await command('disengage');
            render = await resumeCombatWithAck(page, render, target, command);
            lastAttackCommandMs = logicalMs;
          }
          // Healing interrupts the attack cycle. The enemy may have moved
          // outside the source 128x64 action box meanwhile, so resume through
          // the real click interaction adapter. It attacks immediately when
          // still in range and otherwise owns the chase before attacking.
          if (recovered) {
            // Source item use does not itself clear the previous combat lock.
            // A direct in-range Attack against that stale lock can report the
            // last Hit forever without starting another animation/damage
            // frame. Clear it through the production C2sStand path first.
            await command('disengage');
            render = await resumeCombatWithAck(page, render, target, command);
            lastAttackCommandMs = logicalMs;
          }
        }
        let partnerRecovered = false;
        const partnerRecoveryThreshold = Number.isFinite(partnerRender?.player?.life_max)
          ? Math.min(
            step.partnerRecoveryTriggerLife
              ?? step.recoveryTriggerLife
              ?? Number.POSITIVE_INFINITY,
            Math.max(
              partnerRender.player.life_max
                - (step.partnerRecoveryAmount ?? step.recoveryAmount ?? 60),
              Math.floor(partnerRender.player.life_max * (step.recoveryTriggerFraction ?? 0.8)),
            ),
          )
          : Number.NEGATIVE_INFINITY;
        const partnerRecoveryItem = step.partnerRecoveryItem
          ?? step.recoveryItem
          ?? '坤灵丹';
        if (currentTarget?.hp > 0
          && partnerRender
          && !partnerRetiredFromCombat
          && partnerReturnDeferredTargetId !== target.id
          && Number.isFinite(partnerRender.player?.life)
          && Number.isFinite(partnerRender.player?.life_max)
          && partnerRender.player.life < partnerRender.player.life_max
          && partnerRender.player.life <= partnerRecoveryThreshold
          && canAttemptCombatRecovery(partnerRender, partnerRecoveryItem)
          && logicalMs >= partnerRecoveryBlockedUntilMs
          && logicalMs - lastPartnerAttackCommandMs
            >= (step.partnerMinimumAttackWindowMs ?? step.minimumAttackWindowMs ?? 1_800)
          && logicalMs - lastPartnerRecoveryCommandMs
            >= (step.partnerRecoveryIntervalMs ?? step.recoveryIntervalMs ?? 2_000)) {
          const itemName = partnerRecoveryItem;
          const missingLife = Math.max(
            0,
            partnerRender.player.life_max - partnerRender.player.life,
          );
          const recoveryLifeBefore = partnerRender.player.life;
          const calculatedRecoveryUses = Math.max(1, Math.ceil(
            missingLife / (step.partnerRecoveryLifePerItem
              ?? step.recoveryLifePerItem
              ?? 150),
          ) + 1);
          const maxRecoveryUses = Math.min(
            calculatedRecoveryUses,
            step.partnerRecoveryMaxUsesPerWindow
              ?? step.recoveryMaxUsesPerWindow
              ?? calculatedRecoveryUses,
          );
          let recoveryUses = 0;
          let recoveryConsumed = 0;
          if (!partnerDisengaged) {
            // Stand before the medicine preparation window.  Resuming the
            // persistent source attack here leaves the teammate in the NPC's
            // retaliation ledger while item use advances the one-second
            // server cadence, which can turn a successful use into net damage.
            await partnerCommand('disengage');
            partnerDisengaged = true;
            await recordControllerEvent({
              kind: 'combat-partner-survival-withdrawal',
              targetId: target.id,
              partnerLife: recoveryLifeBefore,
            });
          }
          // Stand stops the teammate's persistent attack, but the original
          // NPC retaliation ledger survives that transition. Keep opening
          // source medicine windows on subsequent one-second cadences while
          // damage continues; disengagement must not turn recovery into a
          // one-shot action.
          while (partnerRender.player.life < partnerRender.player.life_max
            && recoveryUses < maxRecoveryUses) {
            const beforeQuantity = recoveryItemQuantity(partnerRender, itemName);
            if (beforeQuantity <= 0) break;
            const itemUse = await submitItemUseWithAck(
              combatPartnerPage,
              partnerRender,
              recoveryCommand(partnerRender, itemName),
              itemName,
            );
            partnerRender = itemUse.render;
            recoveryUses += 1;
            if (!itemUse.accepted) break;
            await clock.advance(step.partnerRecoveryAdvanceMs
              ?? step.recoveryAdvanceMs
              ?? 100);
            logicalMs += step.partnerRecoveryAdvanceMs ?? step.recoveryAdvanceMs ?? 100;
            partnerRender = await readRender(combatPartnerPage);
            partnerRender = await settleItemUse(
              combatPartnerPage,
              partnerRender,
              itemName,
              beforeQuantity,
            );
            const afterQuantity = recoveryItemQuantity(partnerRender, itemName);
            if (afterQuantity >= beforeQuantity) break;
            recoveryConsumed += beforeQuantity - afterQuantity;
            if ((step.partnerRecoveryAdvanceMs
              ?? step.recoveryAdvanceMs
              ?? 100) < 1_000) break;
          }
          await recordControllerEvent({
            kind: 'combat-recovery-window',
            role: 'partner',
            attempts: recoveryUses,
            consumed: recoveryConsumed,
            lifeBefore: recoveryLifeBefore,
            lifeAfter: partnerRender.player.life,
          });
          lastPartnerRecoveryCommandMs = logicalMs;
          partnerRecovered = recoveryConsumed > 0;
          if (!partnerRecovered) {
            partnerRecoveryBlockedUntilMs = logicalMs
              + (step.partnerRecoveryRejectedBackoffMs
                ?? step.recoveryRejectedBackoffMs
                ?? 1_000);
          } else if (currentTarget?.hp > (step.partnerStopHp ?? 45)
            && !partnerRetiredFromCombat) {
            // Medicine interrupts the persistent source attack. Rejoin the
            // same typed actor for both objective and carried-aggressor
            // combat; partnerStopHp still reserves the final task-drop hit
            // for the primary character.
            partnerRender = await resumeCombatWithAck(
              combatPartnerPage,
              partnerRender,
              target,
              partnerCommand,
            );
            partnerDisengaged = false;
            lastPartnerAttackCommandMs = logicalMs;
            await recordControllerEvent({
              kind: clearingRouteAggressor
                ? 'combat-partner-route-aggressor-resumed'
                : 'combat-partner-objective-resumed',
              targetId: target.id,
              targetName: target.name,
              partnerLife: partnerRender.player?.life ?? null,
            });
          }
        }
        if (!recovered
          && currentTarget?.hp > 0
          && typeof step.combatSkillId === 'string'
          && render.combat_skill_ids?.includes(step.combatSkillId)
          && inSourceMagicTargetRange(render, target)
          && (render.hud?.mana ?? Number.POSITIVE_INFINITY) >= primarySkillManaFloor
          && rangedSkillMayRepeat({
            previousTargetId: lastPrimarySkillTargetId,
            previousTargetHp: lastPrimarySkillTargetHp,
            target: currentTarget,
          })
          && logicalMs - lastPrimarySkillCommandMs
            >= (step.combatSkillCycleMs ?? 3_000)) {
          await command('disengage');
          const skillCast = await submitCombatSkillWithAck({
            targetPage: page,
            roleCommand: command,
            skillId: step.combatSkillId,
            targetId: target.id,
          });
          render = skillCast.render;
          const { beforeSequence } = skillCast;
          primarySkillManaFloor = skillManaFloorAfterCast(render, primarySkillManaFloor);
          lastPrimarySkillCommandMs = logicalMs;
          lastPrimarySkillTargetId = target.id;
          lastPrimarySkillTargetHp = Number(currentTarget.hp);
          lastAttackCommandMs = logicalMs;
          if ((render.last_action_seq ?? 0) > beforeSequence
            && actionKindCode(render.last_action) === 2
            && actionResultCode(render.last_action) === 1
            && render.last_action?.target_id === target.id) {
            primaryObjectiveClaimEstablished = true;
            acceptedPrimarySkillCasts += 1;
          }
          await recordControllerEvent({
            kind: 'combat-primary-ranged-skill-issued',
            skillId: step.combatSkillId,
            targetId: target.id,
            targetHp: currentTarget.hp,
            beforeSequence,
            afterSequence: render.last_action_seq ?? null,
            attempts: skillCast.attempts,
            lastAction: render.last_action ?? null,
          });
        }
        if (partnerRender
          && !partnerRetiredFromCombat
          && !partnerDisengaged
          && partnerReturnDeferredTargetId !== target.id
          && currentTarget?.hp > (step.partnerStopHp ?? 45)
          && primaryObjectiveClaimEstablished
          && typeof step.partnerCombatSkillId === 'string'
          && partnerRender.combat_skill_ids?.includes(step.partnerCombatSkillId)
          && inSourceMagicTargetRange(partnerRender, target)
          && logicalMs - lastPartnerSkillCommandMs
            >= (step.partnerCombatSkillCycleMs ?? 3_000)) {
          await partnerCommand('disengage');
          const skillCast = await submitCombatSkillWithAck({
            targetPage: combatPartnerPage,
            roleCommand: partnerCommand,
            skillId: step.partnerCombatSkillId,
            targetId: target.id,
          });
          partnerRender = skillCast.render;
          const { beforeSequence } = skillCast;
          lastPartnerSkillCommandMs = logicalMs;
          lastPartnerAttackCommandMs = logicalMs;
          await recordControllerEvent({
            kind: 'combat-partner-ranged-skill-issued',
            skillId: step.partnerCombatSkillId,
            targetId: target.id,
            targetHp: currentTarget.hp,
            beforeSequence,
            afterSequence: partnerRender.last_action_seq ?? null,
            attempts: skillCast.attempts,
            lastAction: partnerRender.last_action ?? null,
          });
        }
        if (partnerShouldDisengageAtStopHp({
          partnerAvailable: combatPartnerPage != null && partnerRender != null,
          partnerDisengaged,
          partnerReturnDeferred: partnerReturnDeferredTargetId === target.id,
          targetHp: currentTarget?.hp,
          partnerStopHp: step.partnerStopHp ?? 45,
        })) {
          await partnerCommand('disengage');
          partnerDisengaged = true;
        }
        let pickupIssued = false;
        if (!currentTarget || currentTarget.hp <= 0) {
          if (partnerReturnDeferredTargetId === target.id) {
            await recordControllerEvent({
              kind: 'combat-partner-return-defer-cleared',
              enemyName: step.name,
              targetId: target.id,
              reason: currentTarget?.hp <= 0 ? 'target-defeated' : 'target-left-visibility',
            });
            partnerReturnDeferredTargetId = null;
          }
          for (const objective of step.objectives) {
            if (combatObjectiveReached(render, objective)) {
              continue;
            }
            const floorItem = (render.entities ?? []).find((entity) =>
              (entity.kind === 'item' || entity.kind === 'floor_item')
              && entity.name === objective.target
              && entity.id);
            const lastPickup = lastPickupCommandMs.get(objective.target)
              ?? Number.NEGATIVE_INFINITY;
            if (floorItem && logicalMs - lastPickup >= (step.pickupRetryMs ?? 1_400)) {
              await command(`clickid ${floorItem.id}`);
              lastPickupCommandMs.set(objective.target, logicalMs);
              await recordControllerEvent({
                kind: 'task-drop-pickup-issued',
                taskId: objectiveTaskId,
                enemyName: step.name,
                itemName: objective.target,
                itemId: floorItem.id,
                position: [floorItem.world_x, floorItem.world_y],
                primary: render.player?.confirmed ?? null,
              });
              pickupIssued = true;
              break;
            }
          }
          // Source populations do not promise identity stability across a
          // death/respawn cycle. Some entries (for example 强盗) revive under
          // the same typed id, while others (赤血蝶/螳螂) are replaced by a new
          // live entity. Reacquire by typed name after giving any floor-item
          // pickup the first chance to run.
          if (!pickupIssued) {
            if (currentTarget?.hp <= 0
              && populationTransitTarget?.targetId === target.id) {
              await recordControllerEvent({
                kind: 'task-drop-population-route-target-defeated',
                name: step.name,
                targetId: target.id,
                routeDestination: [
                  populationTransitTarget.x,
                  populationTransitTarget.y,
                ],
              });
              populationTransitTarget = null;
            }
            if (step.productionPopulation
              && currentTarget?.hp <= 0
              && !populationTransitTarget
              && lastPopulationTransitTargetId !== target.id) {
              lastPopulationTransitTargetId = target.id;
              const confirmed = render.player?.confirmed;
              let transitDestination = null;
              while (routeCursor < route.length && !transitDestination) {
                const candidate = route[routeCursor];
                routeCursor += 1;
                if (!Array.isArray(confirmed)
                  || Math.abs(candidate.x - confirmed[0]) > 400
                  || Math.abs(candidate.y - confirmed[1]) > 200) {
                  transitDestination = candidate;
                }
              }
              if (transitDestination) {
                populationTransitTarget = transitDestination;
                await command('disengage');
                if (combatPartnerPage && !partnerRetiredFromCombat) {
                  await partnerCommand('disengage');
                }
                render = await readRender(page);
                await ensureMountedForNavigation(
                  page,
                  'primary',
                  render,
                  `${step.name} retarget transit`,
                );
                if (combatPartnerPage && !partnerRetiredFromCombat) {
                  partnerRender = await readRender(combatPartnerPage);
                  await ensureMountedForNavigation(
                    combatPartnerPage,
                    'partner',
                    partnerRender,
                    `${step.name} retarget transit`,
                  );
                }
                await command(`walk ${transitDestination.x} ${transitDestination.y}`);
                if (combatPartnerPage && !partnerRetiredFromCombat) {
                  await partnerCommand(`walk ${transitDestination.x} ${transitDestination.y}`);
                }
                let transitArrived = false;
                for (let transitElapsed = 0;
                  transitElapsed <= step.maxRouteAdvanceMs;
                  transitElapsed += step.routeAdvanceMs) {
                  render = await readRender(page);
                  partnerRender = combatPartnerPage && !partnerRetiredFromCombat
                    ? await readRender(combatPartnerPage)
                    : null;
                  if (step.navigationRecovery !== false) {
                    render = await recoverDuringNavigation(
                      page,
                      'primary',
                      render,
                      `${step.name} retarget transit`,
                      command,
                      { allowCrossMapReturn: true },
                    );
                    if (partnerRender && !partnerRetiredFromCombat) {
                      partnerRender = await recoverDuringNavigation(
                        combatPartnerPage,
                        'partner',
                        partnerRender,
                        `${step.name} retarget transit`,
                        partnerCommand,
                        { allowCrossMapReturn: true },
                      );
                    }
                  }
                  if (render.map_name !== initialRender.map_name
                    || (partnerRender
                      && partnerRender.map_name !== initialRender.map_name)) {
                    const regrouped = await regroupControllerPartyAfterNavigationReturn({
                      expectedMap: initialRender.map_name,
                      context: `${step.name} retarget transit`,
                      primaryRender: render,
                      partnerRender,
                    });
                    render = regrouped.primaryRender;
                    partnerRender = combatPartnerPage && !partnerRetiredFromCombat
                      ? regrouped.partnerRender
                      : null;
                    await command(`walk ${transitDestination.x} ${transitDestination.y}`);
                    if (partnerRender) {
                      await partnerCommand(
                        `walk ${transitDestination.x} ${transitDestination.y}`,
                      );
                    }
                  }
                  const primaryArrived = hasArrivedAtRoutePoint(
                    render,
                    transitDestination,
                    transitElapsed,
                  );
                  const partnerArrived = partnerRender
                    ? hasArrivedAtRoutePoint(partnerRender, transitDestination, transitElapsed)
                    : true;
                  if (primaryArrived && partnerArrived) {
                    transitArrived = true;
                    break;
                  }
                  if (transitElapsed === step.maxRouteAdvanceMs) break;
                  const transitDelta = Math.min(
                    step.routeAdvanceMs,
                    step.maxRouteAdvanceMs - transitElapsed,
                  );
                  await clock.advance(transitDelta);
                  logicalMs += transitDelta;
                }
                if (!transitArrived) {
                  throw new Error(
                    `party did not complete ${step.name} retarget transit to `
                    + `${transitDestination.x},${transitDestination.y}`,
                  );
                }
                render = await ensureDismountedForCombat(page, 'primary', step.name);
                if (combatPartnerPage && !partnerRetiredFromCombat) {
                  partnerRender = await ensureDismountedForCombat(
                    combatPartnerPage,
                    'partner',
                    step.name,
                  );
                }
                await recordControllerEvent({
                  kind: 'task-drop-retarget-transit-complete',
                  name: step.name,
                  previousTargetId: target.id,
                  destination: [transitDestination.x, transitDestination.y],
                  primary: render.player?.confirmed ?? null,
                  partner: partnerRender?.player?.confirmed ?? null,
                });
              }
            }
            // An abandoned (walled-in) actor is never re-picked here: the
            // nearest route aggressor is usually that same packed actor, and
            // returning it again left the controller idle on it until the
            // combat timeout (雁荡山 土狼/013, 11/18 kills).
            const routeAggressor = populationTransitTarget
              ? selectPopulationRouteAggressor(render, populationTransitTarget, {
                excludedIds: abandonedCombatTargetIds,
              })
              : null;
            const replacement = routeAggressor ?? (populationTransitTarget
              ? selectPopulationRouteEnemy(
                render,
                step.name,
                populationTransitTarget,
                {
                  maxNearbyThreats: step.maxNearbyThreats ?? 1,
                  excludedIds: abandonedCombatTargetIds,
                },
              )
              : selectObjectiveEnemy(render));
            if (replacement && replacement.id !== target.id) {
              clearingRouteAggressor = Boolean(
                populationTransitTarget
                && replacement.id !== populationTransitTarget.targetId,
              );
              target = replacement;
              currentTarget = replacement;
              // partnerStopHp deliberately leaves the final hit to the task
              // owner, but that is a per-enemy state. Carrying it into the
              // next population actor strands the partner on the dead typed
              // id and makes every subsequent kill single-player.
              partnerDisengaged = partnerRetiredFromCombat;
              partnerReturnDeferredTargetId = null;
              partnerContributionStartHp = null;
              partnerContributionStartedMs = Number.NEGATIVE_INFINITY;
              partnerContributionOrigin = null;
              lastPartnerAttackCommandMs = Number.NEGATIVE_INFINITY;
              lastObservedTargetHp = Number(replacement.hp);
              initialTargetHp = Number(replacement.hp);
              lastTargetDamageMs = logicalMs;
              reacquireRoutePoint = null;
              transitTargetResumed = false;
              if (!clearingRouteAggressor) populationTransitTarget = null;
              await recordControllerEvent({
                kind: clearingRouteAggressor
                  ? 'task-drop-route-aggressor-reacquired'
                  : 'task-drop-target-reacquired',
                name: step.name,
                targetId: replacement.id,
                targetName: replacement.name,
                routeTargetId: populationTransitTarget?.targetId ?? replacement.id,
              });
              await command(`clickid ${replacement.id}`);
              lastAttackCommandMs = logicalMs;
            } else if (!replacement) {
              if (reacquireRoutePoint) {
                const stopped = render.player?.server_motion == null
                  && render.player?.moving === false
                  && render.player?.run_active === false
                  && render.player?.path_waiting === false
                  && render.player?.waypoints_remaining === 0;
                if (hasArrivedAtRoutePoint(render, reacquireRoutePoint, step.combatAdvanceMs)
                  || stopped) {
                  reacquireRoutePoint = null;
                }
              }
              // No live target and nothing to fight: a dead or vanished
              // target is dropped here, never held. While clearing carried
              // aggressors, first go back to the route target itself (out of
              // view from where the last aggressor died: the 0.8.9 prologue
              // 强盗 stall), then continue the remaining route.
              const idleDestination = reacquireRoutePoint
                ? null
                : idleCombatDestination({
                  populationTransitTarget,
                  transitResumed: transitTargetResumed,
                  routeCursor,
                  routeLength: route.length,
                });
              if (idleDestination) {
                if (idleDestination.kind === 'route-target') {
                  reacquireRoutePoint = idleDestination.point;
                  transitTargetResumed = true;
                } else {
                  reacquireRoutePoint = route[routeCursor];
                  routeCursor += 1;
                }
                await recordControllerEvent({
                  kind: idleDestination.kind === 'route-target'
                    ? 'task-drop-route-target-resumed'
                    : 'continue-task-drop-population-route',
                  name: step.name,
                  targetId: reacquireRoutePoint.targetId ?? null,
                  droppedTargetId: target.id,
                  destination: [reacquireRoutePoint.x, reacquireRoutePoint.y],
                });
                await command(`walk ${reacquireRoutePoint.x} ${reacquireRoutePoint.y}`);
                if (combatPartnerPage && !partnerRetiredFromCombat) {
                  partnerReacquireOrigin = Array.isArray(partnerRender?.player?.confirmed)
                    ? [...partnerRender.player.confirmed]
                    : partnerReacquireOrigin;
                  await partnerCommand(`walk ${reacquireRoutePoint.x} ${reacquireRoutePoint.y}`);
                }
              } else if (!reacquireRoutePoint && abandonedCombatTargetIds.size > 0) {
                // Only abandoned actors are left and the route is spent. An
                // abandonment is local to where the player stood (FindPath
                // from another cell can go round the pack, as the 雁荡山 run
                // did at 210 s), so retry them from here instead of idling
                // until the combat timeout (生态平衡 at 16/18 土狼).
                await recordControllerEvent({
                  kind: 'combat-abandoned-targets-forgiven',
                  name: step.name,
                  targetIds: [...abandonedCombatTargetIds],
                  primaryConfirmed: render.player?.confirmed ?? null,
                });
                abandonedCombatTargetIds.clear();
              }
            }
          }
        }
        const targetRecentlyDamaged = logicalMs - lastTargetDamageMs
          < (step.attackLivenessMs ?? 5_000);
        const partnerAttackActive = typedAttackTargetsEntity(partnerRender, target)
          && partnerRender?.combat?.name === step.name
          && (String(partnerRender.player?.action ?? '').startsWith('攻')
            || targetRecentlyDamaged);
        if (step.partnerMayAttack !== false
          && partnerRender
          && !partnerRetiredFromCombat
          && partnerReturnDeferredTargetId !== target.id
          && !partnerDisengaged
          && (!step.partnerWaitForPrimaryDamage
            || (Number.isFinite(currentTarget?.hp)
              && currentTarget.hp < initialTargetHp))
          && !partnerAttackActive
          && currentTarget?.hp > (step.partnerStopHp ?? 45)
          && logicalMs - lastPartnerAttackCommandMs >= Math.max(
            step.basicAttackCycleMs ?? 1_400,
            step.partnerMinimumRetryAttackWindowMs
              ?? step.minimumRetryAttackWindowMs
              ?? step.partnerMinimumAttackWindowMs
              ?? step.minimumAttackWindowMs
              ?? 1_800,
          )
        ) {
          if (inSourceAttackRectangle(partnerRender, target)) {
            await partnerCommand('disengage');
          }
          await partnerCommand(combatResumeCommand(partnerRender, target));
          lastPartnerAttackCommandMs = logicalMs;
          if (partnerContributionStartHp == null) {
            const confirmed = Array.isArray(partnerRender.player?.confirmed)
              ? [...partnerRender.player.confirmed]
              : null;
            partnerContributionOrigin = partyCombatRetreatDestination(
              target,
              partnerReacquireOrigin,
            )
              ? partnerReacquireOrigin
              : confirmed;
            partnerContributionStartHp = currentTarget.hp;
            partnerContributionStartedMs = logicalMs;
          }
        }
        // Presence of the typed combat record is the lock-on authority. Its
        // legacy source hp channel can be zero for population actors even
        // while the separately typed entity state is alive and attackable.
        const serverAttackActive = render.combat?.name === step.name
          && (String(render.player?.action ?? '').startsWith('攻')
            || targetRecentlyDamaged);
        if (elapsed % (step.combatTraceEveryMs ?? 5_000) === 0) {
          await recordControllerEvent({
            kind: 'combat-liveness',
            elapsed,
            targetHp: currentTarget?.hp ?? null,
            targetRecentlyDamaged,
            serverAttackActive,
            playerAction: render.player?.action ?? null,
            sinceLastDamageMs: logicalMs - lastTargetDamageMs,
            sinceLastAttackCommandMs: logicalMs - lastAttackCommandMs,
          });
        }
        if (!recovered
          && !serverAttackActive
          && currentTarget?.hp > 0
          && logicalMs - lastAttackCommandMs >= Math.max(
            step.basicAttackCycleMs ?? 1_400,
            step.minimumRetryAttackWindowMs ?? step.minimumAttackWindowMs ?? 1_800,
          )) {
          // Source FindPath treats every standing actor as NPC_OBST, so a
          // packed debug showcase can wall a target in against static
          // obstacles (雁荡山 土狼/013 behind the LOW wall with the pack on its
          // other sides): every click then has no route and no swing, exactly
          // as in the original client. Abandon such a target after repeated
          // retries that changed nothing and take another live objective.
          const retryObservation = JSON.stringify([
            render.last_action_seq ?? 0,
            render.player?.confirmed ?? null,
            combatActorIsStationary(render),
          ]);
          unansweredAttackRetries = combatActorIsStationary(render)
            && retryObservation === lastRetryObservation
            ? unansweredAttackRetries + 1
            : 0;
          lastRetryObservation = retryObservation;
          if (unansweredAttackRetries >= (step.maxUnansweredAttackRetries ?? 6)) {
            abandonedCombatTargetIds.add(target.id);
            unansweredAttackRetries = 0;
            lastRetryObservation = null;
            await recordControllerEvent({
              kind: 'combat-target-abandoned-unreachable',
              enemyName: step.name,
              targetId: target.id,
              targetPosition: [currentTarget.world_x, currentTarget.world_y],
              primaryConfirmed: render.player?.confirmed ?? null,
              lastActionSeq: render.last_action_seq ?? null,
            });
            lastAttackCommandMs = logicalMs;
            if (elapsed === step.maxCombatMs) break;
            const abandonDelta = Math.min(step.combatAdvanceMs, step.maxCombatMs - elapsed);
            await clock.advance(abandonDelta);
            logicalMs += abandonDelta;
            continue;
          }
          const resumeCommand = combatResumeCommand(render, target);
          await command(resumeCommand);
          lastAttackCommandMs = logicalMs;
          await recordControllerEvent({
            kind: 'combat-attack-retry',
            elapsed,
            targetHp: currentTarget.hp,
            command: resumeCommand,
            lastAction: (await readRender(page)).last_action ?? null,
            lastActionSeq: (await readRender(page)).last_action_seq ?? null,
          });
        }
        if (elapsed === step.maxCombatMs) break;
        const delta = Math.min(step.combatAdvanceMs, step.maxCombatMs - elapsed);
        await clock.advance(delta);
        logicalMs += delta;
      }
      throw new Error(`combat objectives against ${step.name} did not complete within ${step.maxCombatMs}ms`);
    }
    if (step.command === 'advance-until-npc-visible') {
      let previousStoppedPosition = null;
      let repeatedStoppedPosition = 0;
      let mountFallbackAttempted = false;
      const routeStart = await readRender(page);
      const expectedMap = routeStart.map_name;
      // The ECS can still expose the previous map's last navigation request
      // for one browser turn after a source NPC portal. Correlate this wait
      // with the immediately preceding walk-to command so a stale boatman
      // coordinate cannot overwrite the new provider destination.
      const requestedDestination = correlatedNavigationDestination(
        lastWalkDestination,
        routeStart.player?.last_navigation_request,
      );
      for (let elapsed = 0; elapsed <= step.maxAdvanceMs; elapsed += step.advanceEveryMs) {
        let render = await readRender(page);
        if (step.navigationRecovery === true) {
          render = await recoverDuringNavigation(
            page,
            'primary',
            render,
            step.name,
            command,
            { allowCrossMapReturn: true },
          );
          if (render.map_name !== expectedMap) {
            const regrouped = await regroupControllerPartyAfterNavigationReturn({
              expectedMap,
              context: step.name,
              primaryRender: render,
            });
            render = regrouped.primaryRender;
            if (Array.isArray(requestedDestination)
              && requestedDestination.length === 2) {
              await command(`walk ${requestedDestination[0]} ${requestedDestination[1]}`);
            }
          }
        }
        if (elapsed % 30_000 === 0) {
          await recordControllerEvent({
            kind: 'npc-navigation-authoritative-progress',
            name: step.name,
            map: render.map_name,
            elapsed,
            confirmed: render.player?.confirmed ?? null,
            destination: render.player?.last_navigation_request ?? null,
            moving: render.player?.moving ?? null,
            runActive: render.player?.run_active ?? null,
            pathWaiting: render.player?.path_waiting ?? null,
            waypointsRemaining: render.player?.waypoints_remaining ?? null,
          });
        }
        if ((render.entities ?? []).some((entity) =>
          entity.kind === 'npc' && entity.name === step.name && entity.id)) {
          lastWalkDestination = null;
          return;
        }
        const destination = correlatedNavigationDestination(
          requestedDestination,
          render.player?.last_navigation_request,
        );
        const routeEndedBeforeNpc = elapsed > 0
          && Array.isArray(destination)
          && destination.length === 2
          && render.player?.server_motion == null
          && render.player?.moving === false
          && render.player?.run_active === false
          && render.player?.path_waiting === false
          && render.player?.waypoints_remaining === 0;
        if (routeEndedBeforeNpc) {
          const confirmed = render.player?.confirmed ?? null;
          const stoppedPosition = Array.isArray(confirmed) ? confirmed.join(',') : 'unknown';
          const positionChanged = stoppedPosition !== previousStoppedPosition;
          if (!positionChanged) {
            repeatedStoppedPosition += 1;
          } else {
            previousStoppedPosition = stoppedPosition;
            repeatedStoppedPosition = 0;
          }
          if (step.allowMountFallback
            && !mountFallbackAttempted
            && repeatedStoppedPosition >= 2) {
            mountFallbackAttempted = true;
            await recordControllerEvent({
              kind: 'npc-navigation-foot-route-stalled',
              name: step.name,
              confirmed,
              destination,
              repeatedSamples: repeatedStoppedPosition + 1,
            });
            if (!await ensureMountedForNavigation(page, 'primary', render, step.name)) {
              throw new Error(
                `NPC route requires a source mount but no source mount is available: ${step.name}`,
              );
            }
            previousStoppedPosition = null;
            repeatedStoppedPosition = 0;
          }
          if (positionChanged || elapsed % 10_000 === 0) {
            await recordControllerEvent({
              kind: 'continue-npc-navigation-segment',
              name: step.name,
              confirmed,
              destination,
            });
          }
          await command(`walk ${destination[0]} ${destination[1]}`);
        }
        if (elapsed === step.maxAdvanceMs) break;
        const delta = Math.min(step.advanceEveryMs, step.maxAdvanceMs - elapsed);
        await clock.advance(delta);
        logicalMs += delta;
      }
      const finalRender = await readRender(page);
      throw new Error(
        `NPC did not become visible within ${step.maxAdvanceMs}ms: ${step.name}; `
        + `map=${finalRender.map_name}, `
        + `confirmed=${JSON.stringify(finalRender.player?.confirmed ?? null)}, `
        + `destination=${JSON.stringify(finalRender.player?.last_navigation_request ?? null)}`,
      );
    }
    if (step.command === 'advance-until-dialogue-open') {
      for (let elapsed = 0; elapsed <= step.maxAdvanceMs; elapsed += step.advanceEveryMs) {
        const render = await readRender(page);
        if (render.dialogue?.node_id) return;
        if (elapsed === step.maxAdvanceMs) break;
        const delta = Math.min(step.advanceEveryMs, step.maxAdvanceMs - elapsed);
        await clock.advance(delta);
        logicalMs += delta;
      }
      throw new Error(`dialogue did not open within ${step.maxAdvanceMs}ms of controlled time`);
    }
    if (step.command === 'advance-until-task-state') {
      for (let elapsed = 0; elapsed <= step.maxAdvanceMs; elapsed += step.advanceEveryMs) {
        const render = await readRender(page);
        const task = (render.tasks ?? []).find((candidate) => candidate.title === step.taskId);
        const statusMatches = step.status == null || task?.status === step.status;
        const stepMatches = step.stepIndex == null || task?.step_index === step.stepIndex;
        if (task && statusMatches && stepMatches) return;
        if (elapsed === step.maxAdvanceMs) break;
        const delta = Math.min(step.advanceEveryMs, step.maxAdvanceMs - elapsed);
        await clock.advance(delta);
        logicalMs += delta;
      }
      throw new Error(`task did not reach requested state: ${step.taskId}/${step.status ?? '*'}@${step.stepIndex ?? '*'}`);
    }
    if (step.command === 'approach-npc') {
      const render = await readRender(page);
      const preferredNames = step.name ? [step.name] : scenario.preferredNpcNames;
      const allowedNames = step.name ? [step.name] : scenario.allowedNpcNames;
      selectedNpc = pickNpc(render, preferredNames, allowedNames);
      if (!selectedNpc) {
        throw new Error(`no visible typed NPC is available for the scenario: ${step.name ?? 'setup'}`);
      }
      expectedTaskId = scenario.expectedTaskByNpc?.[selectedNpc.name] ?? expectedTaskId;
      // `talk` is an intent, not an immediate packet: the client owns the
      // source-range auto-approach and sends the typed command only in range.
      await command(`talk ${selectedNpc.id}`);
      return;
    }
    if (step.command === 'talk-npc-in-range') {
      const render = await readRender(page);
      const preferredNames = step.name ? [step.name] : scenario.preferredNpcNames;
      const allowedNames = step.name ? [step.name] : scenario.allowedNpcNames;
      selectedNpc = pickNpc(render, preferredNames, allowedNames);
      if (!selectedNpc) {
        throw new Error(`no visible typed NPC is available for in-range talk: ${step.name ?? 'setup'}`);
      }
      const confirmed = render.player?.confirmed;
      if (!Array.isArray(confirmed) || confirmed.length !== 2) {
        throw new Error('in-range talk requires an authoritative confirmed player position');
      }
      const dx = Math.abs(selectedNpc.world_x - confirmed[0]);
      const dy = Math.abs(selectedNpc.world_y - confirmed[1]);
      if (!(dx < 200 && dy < 100)) {
        throw new Error(`NPC is outside the original talk rectangle: ${selectedNpc.name} dx=${dx} dy=${dy}`);
      }
      expectedTaskId = scenario.expectedTaskByNpc?.[selectedNpc.name] ?? expectedTaskId;
      await command(`talknow ${selectedNpc.id}`);
      return;
    }
    if (step.command === 'talk-npc') {
      if (!selectedNpc) throw new Error('talk-npc requires approach-npc first');
      await command(`talk ${selectedNpc.id}`);
      return;
    }
    if (step.command === 'say') {
      const render = await readRender(page);
      await submitDialogueResponse(
        `say ${step.choiceIndex ?? 0}`,
        render.dialogue?.node_id ?? null,
      );
      return;
    }
    if (step.command === 'choose-option') {
      await chooseDialogueOption(step.text, step.maxResponses, step.match === 'exact');
      return;
    }
    if (step.command === 'complete-dialogue') {
      for (let index = 0; index < step.maxResponses; index += 1) {
        const before = await readRender(page);
        if (!before.dialogue?.requires_response) break;
        await submitDialogueResponse(
          `say ${step.choiceIndex ?? 0}`,
          before.dialogue.node_id,
        );
        await clock.advance(50);
        logicalMs += 50;
        await capture(`dialogue-response-${index + 1}`);
      }
      return;
    }
    if (step.command === 'open-task-window') {
      await command('window quest');
      return;
    }
    if (step.command === 'mount-for-navigation') {
      const render = await readRender(page);
      if (!await ensureMountedForNavigation(
        page,
        'primary',
        render,
        step.context ?? 'scenario navigation',
      )) {
        throw new Error(`no source mount is available for ${step.context ?? 'scenario navigation'}`);
      }
      return;
    }
    if (step.command === 'use-inventory-item') {
      const render = await readRender(page);
      const slot = (render.inventory_state?.bag ?? []).find((item) =>
        item.name === step.name && (item.quantity ?? 0) > 0);
      if (!slot || !Number.isInteger(slot.index)) {
        throw new Error(`no usable inventory item remains: ${step.name}`);
      }
      const result = await submitItemUseWithAck(
        page,
        render,
        `use ${slot.index}`,
        step.name,
        step.terminalTaskId == null
          ? null
          : (candidate) => (candidate.tasks ?? []).some((task) =>
            task.title === step.terminalTaskId
              && task.status === (step.terminalStatus ?? '已完成')),
      );
      if (!result.accepted) {
        throw new Error(`inventory item use was rejected: ${step.name}/${JSON.stringify(result.outcome)}`);
      }
      return;
    }
    if (step.command === 'navigate-to-map') {
      if (!controllerMapInteractions) {
        const { mapInteractions } = await readMainStoryControllerData();
        controllerMapInteractions = mapInteractions;
      }
      await navigateControllerToMap(step.destinationMap);
      return;
    }
    if (step.command === 'reconnect') {
      commands.push({ logicalMs, channel: 'browser-lifecycle', value: 'reconnect' });
      await reloadScenarioPage(page);
      // Re-establish the complete paused-clock contract after reload. The
      // server pause is idempotent, while controlling every registered page
      // prevents the freshly loaded primary (or a still-connected partner)
      // from exposing an unpaused final evidence frame.
      await clock.pause();
      clockSegment += 1;
      return;
    }
    throw new Error(`unknown scenario command: ${step.command}`);
  };

  const taskStateFingerprint = (render, taskId) => {
    const task = (render.tasks ?? []).find((candidate) => candidate.title === taskId);
    return JSON.stringify({
      task: task ?? null,
      sourceVariable: render.task_variables?.[taskId] ?? null,
    });
  };

  const taskDefinition = (catalogue, taskId) => {
    const main = catalogue.tasks.find((task) => task.id === taskId);
    if (main) return main;
    for (const task of catalogue.tasks) {
      const prerequisite = (task.prerequisite_tasks ?? []).find((entry) => entry.id === taskId);
      if (prerequisite) return prerequisite;
    }
    return null;
  };

  const providerCandidatesForTask = (catalogue, taskId) => {
    const definition = taskDefinition(catalogue, taskId);
    if (!definition) return [];
    const seen = new Set();
    return [...(definition.provider_candidates ?? []), ...(definition.dialogue_candidates ?? [])]
      .filter((provider) => {
        const key = `${provider.map}\0${provider.npc_name}\0${provider.x}\0${provider.y}`;
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });
  };

  const respondToControllerDialogue = async ({
    catalogue,
    acquisitionGraph,
    persona,
    provider,
    offer = null,
    maxResponses = 24,
  }) => {
    let sourceProgressionSelected = false;
    for (let responseIndex = 0; responseIndex < maxResponses; responseIndex += 1) {
      const render = await readRender(page);
      if (!render.dialogue?.requires_response) return { sourceProgressionSelected };
      const options = render.dialogue.options ?? [];
      const matchingProviderOffers = (provider.task_offers ?? []).filter((candidate) =>
        Number.isInteger(candidate.accept_choice_index)
          && options[candidate.accept_choice_index] === candidate.accept_choice_text);
      const resolvedOffer = offer != null
        && (options.length <= 1
          || options[offer.accept_choice_index] === offer.accept_choice_text)
        ? offer
        : matchingProviderOffers.length === 1
          ? matchingProviderOffers[0]
          : null;
      const progressionChoices = (provider.task_progression_choices ?? []).filter((choice) =>
        Number.isInteger(choice.choice_index)
          && options[choice.choice_index] === choice.choice_text);
      const action = nextMainStoryAction({
        catalogue,
        persona,
        actorGender: persona === 'immortal' ? 'female' : 'male',
        render,
        acquisitionGraph,
        dialogueIntent: resolvedOffer || progressionChoices.length > 0
          ? { offer: resolvedOffer, progressionChoices }
          : null,
      });
      await recordControllerEvent({
        kind: 'main-story-dialogue-action',
        provider: provider.npc_name,
        action,
        nodeId: render.dialogue.node_id,
      });
      if (action.kind === 'blocked') {
        throw new Error(`main-story dialogue controller blocked: ${JSON.stringify(action)}`);
      }
      if (action.kind !== 'dialogue-choice') {
        throw new Error(`main-story dialogue controller returned ${action.kind}`);
      }
      sourceProgressionSelected ||= action.reason === 'source-task-progression';
      await submitDialogueResponse(
        `say ${action.choice_index}`,
        render.dialogue.node_id,
      );
      // The response is already committed and acknowledged by the server.
      // Only the paused client needs render ticks before the evidence frame;
      // submitting another server-clock mutation here can contend with the
      // just-finished source-script transaction for no gameplay benefit.
      await advanceVisibleClientTimeline(60, 'main-story-dialogue-transition');
      await capture(`controller-dialogue-${provider.npc_name}-${responseIndex + 1}`);
    }
    throw new Error(`main-story dialogue exceeded ${maxResponses} responses at ${provider.npc_name}`);
  };

  const submitPartnerDialogueResponse = async (value, beforeNodeId) => {
    await partnerCommand(value);
    let render = await readRender(partnerPage);
    let deadline = Date.now() + 1_000;
    while (Date.now() < deadline
      && !dialogueResponseAcknowledged(render, beforeNodeId)) {
      await clock.advanceClients(0);
      await partnerPage.waitForTimeout(20);
      render = await readRender(partnerPage);
    }
    if (!dialogueResponseAcknowledged(render, beforeNodeId)) {
      await clock.advance(1);
      logicalMs += 1;
      deadline = Date.now() + DIALOGUE_CHANGE_TIMEOUT_MS;
      while (Date.now() < deadline
        && !dialogueResponseAcknowledged(render, beforeNodeId)) {
        await clock.advanceClients(0);
        await partnerPage.waitForTimeout(20);
        render = await readRender(partnerPage);
      }
    }
    if (!dialogueResponseAcknowledged(render, beforeNodeId)) {
      throw new Error(`partner dialogue did not advance from ${beforeNodeId}`);
    }
  };

  const travelPartnerViaNpcPortal = async (region, provider, zeroBasedChoice) => {
    if (!partnerPage) return;
    await recordControllerEvent({
      role: 'partner',
      kind: 'main-story-npc-route-partner-start',
      sourceMap: region.map,
      destinationMap: region.destination.map,
      portalId: region.id,
      provider: provider.name,
    });
    let initial = await readRender(partnerPage);
    if (initial.map_name !== region.map) {
      throw new Error(
        `partner is on ${initial.map_name}, expected NPC portal source ${region.map}`,
      );
    }
    if (!await ensureMountedForNavigation(
      partnerPage,
      'partner',
      initial,
      `NPC portal ${provider.name}`,
    )) {
      throw new Error(`partner could not mount for NPC portal route: ${provider.name}`);
    }
    initial = await readRender(partnerPage);
    await recordControllerEvent({
      role: 'partner',
      kind: 'main-story-npc-route-partner-mounted',
      provider: provider.name,
      portalId: region.id,
      mounted: initial.character_state?.mounted ?? null,
      confirmed: initial.player?.confirmed ?? null,
    });
    await partnerCommand(`walk ${provider.x} ${provider.y}`);
    let providerEntity = null;
    let previousStoppedPosition = null;
    let repeatedStoppedPosition = 0;
    for (let elapsed = 0; elapsed <= 1_200_000; elapsed += 1_000) {
      let render = await readRender(partnerPage);
      if (elapsed % 30_000 === 0) {
        await recordControllerEvent({
          role: 'partner',
          kind: 'npc-navigation-authoritative-progress',
          name: provider.name,
          map: render.map_name,
          elapsed,
          confirmed: render.player?.confirmed ?? null,
          destination: render.player?.last_navigation_request ?? null,
          moving: render.player?.moving ?? null,
          runActive: render.player?.run_active ?? null,
          pathWaiting: render.player?.path_waiting ?? null,
          waypointsRemaining: render.player?.waypoints_remaining ?? null,
        });
      }
      providerEntity = pickNpc(render, [provider.name], [provider.name]);
      if (providerEntity) break;
      render = await recoverDuringNavigation(
        partnerPage,
        'partner',
        render,
        `NPC portal ${provider.name}`,
        partnerCommand,
      );
      const destination = render.player?.last_navigation_request;
      const routeEndedBeforeNpc = elapsed > 0
        && Array.isArray(destination)
        && destination.length === 2
        && render.player?.server_motion == null
        && render.player?.moving === false
        && render.player?.run_active === false
        && render.player?.path_waiting === false
        && render.player?.waypoints_remaining === 0;
      if (routeEndedBeforeNpc) {
        const confirmed = render.player?.confirmed ?? null;
        const stoppedPosition = Array.isArray(confirmed) ? confirmed.join(',') : 'unknown';
        const positionChanged = stoppedPosition !== previousStoppedPosition;
        if (!positionChanged) {
          repeatedStoppedPosition += 1;
        } else {
          previousStoppedPosition = stoppedPosition;
          repeatedStoppedPosition = 0;
        }
        if (positionChanged || elapsed % 10_000 === 0) {
          await recordControllerEvent({
            role: 'partner',
            kind: 'continue-npc-navigation-segment',
            name: provider.name,
            confirmed,
            destination,
            repeatedSamples: repeatedStoppedPosition + 1,
          });
        }
        await partnerCommand(`walk ${destination[0]} ${destination[1]}`);
      }
      if (elapsed === 1_200_000) {
        throw new Error(`partner could not see NPC portal provider: ${provider.name}`);
      }
      await clock.advance(1_000);
      logicalMs += 1_000;
    }
    await partnerCommand(`talk ${providerEntity.id}`);
    for (let elapsed = 0; elapsed <= 180_000; elapsed += 250) {
      const dialogue = (await readRender(partnerPage)).dialogue;
      if (dialogue?.node_id) break;
      if (elapsed === 180_000) {
        throw new Error(`partner NPC portal dialogue did not open: ${provider.name}`);
      }
      await clock.advance(250);
      logicalMs += 250;
    }
    let selected = false;
    for (let responseIndex = 0; responseIndex < 12; responseIndex += 1) {
      const dialogue = (await readRender(partnerPage)).dialogue;
      if (!dialogue?.node_id) {
        throw new Error(`partner NPC portal dialogue closed before its table: ${provider.name}`);
      }
      const options = dialogue.options ?? [];
      if (options.length > 0) {
        const expected = renderedPortalChoiceLabel(region.choice);
        if (options[zeroBasedChoice] !== expected) {
          const drilldownIndex = sourcePortalDrilldownIndex(provider.name, options);
          if (drilldownIndex >= 0) {
            await recordControllerEvent({
              role: 'partner',
              kind: 'main-story-npc-route-menu-drilldown',
              provider: provider.name,
              portalId: region.id,
              optionIndex: drilldownIndex,
              optionLabel: options[drilldownIndex],
              options,
              nodeId: dialogue.node_id,
            });
            await submitPartnerDialogueResponse(`say ${drilldownIndex}`, dialogue.node_id);
            await clock.advance(50);
            logicalMs += 50;
            continue;
          }
          throw new Error(
            `partner NPC portal choice drifted at ${provider.name}: ${JSON.stringify(options)}`,
          );
        }
        await recordControllerEvent({
          role: 'partner',
          kind: 'main-story-npc-route-choice-verified',
          provider: provider.name,
          portalId: region.id,
          choiceIndex: region.choice.index,
          choiceLabel: region.choice.label,
          renderedChoice: expected,
          options,
          nodeId: dialogue.node_id,
        });
        await submitPartnerDialogueResponse(`say ${zeroBasedChoice}`, dialogue.node_id);
        selected = true;
        break;
      }
      await recordControllerEvent({
        role: 'partner',
        kind: 'main-story-npc-route-line-continued',
        provider: provider.name,
        portalId: region.id,
        nodeId: dialogue.node_id,
        text: dialogue.text,
      });
      await submitPartnerDialogueResponse('say 0', dialogue.node_id);
    }
    if (!selected) {
      throw new Error(`partner NPC portal table did not appear at ${provider.name}`);
    }
    for (let elapsed = 0; elapsed <= 180_000; elapsed += 250) {
      const render = await readRender(partnerPage);
      if (render.map_name === region.destination.map
        && render.map?.ready === true
        && (render.map?.cells_drawn ?? 0) > 0) {
        await recordControllerEvent({
          role: 'partner',
          kind: 'main-story-npc-route-partner-complete',
          sourceMap: region.map,
          destinationMap: region.destination.map,
          portalId: region.id,
        });
        return;
      }
      if (elapsed === 180_000) {
        throw new Error(
          `partner NPC portal did not move from ${region.map} to ${region.destination.map}`,
        );
      }
      await clock.advance(250);
      logicalMs += 250;
    }
  };

  let controllerMapInteractions = null;
  // A death return can need a cross-map route before any navigate-to-map or
  // controller step loaded the catalogue (0.8.9 prologue chapter 11: the
  // return from 杭州城 to 仙霞岭 failed closed on a missing catalogue).
  const ensureControllerMapInteractions = async () => {
    if (!controllerMapInteractions) {
      const { mapInteractions } = await readMainStoryControllerData();
      controllerMapInteractions = mapInteractions;
    }
    return controllerMapInteractions;
  };
  const navigatePartnerToMap = async (destinationMap) => {
    if (!partnerPage) throw new Error(`partner route requires a second browser: ${destinationMap}`);
    if (!await ensureControllerMapInteractions()) {
      throw new Error(`map interaction catalogue is unavailable for ${destinationMap}`);
    }
    const initialPartner = await readRender(partnerPage);
    if (initialPartner.map_name === destinationMap) return;
    const route = planMainStoryRoute(
      controllerMapInteractions,
      initialPartner.map_name,
      destinationMap,
      initialPartner,
    );
    if (!route) {
      throw new Error(
        `no currently authorized partner route from ${initialPartner.map_name} to ${destinationMap}`,
      );
    }
    for (const region of route) {
      if (region.kind === 'npc') {
        throw new Error(
          `partner-only task-item rendezvous does not support NPC portal ${region.id}`,
        );
      }
      const trigger = (region.quad ?? []).reduce(
        (sum, point) => [sum[0] + point[0], sum[1] + point[1]],
        [0, 0],
      );
      const pointCount = region.quad?.length ?? 0;
      if (pointCount === 0) throw new Error(`region portal has no source quad: ${region.id}`);
      const x = Math.round(trigger[0] / pointCount);
      const y = Math.round(trigger[1] / pointCount);
      await recordControllerEvent({
        kind: 'main-story-partner-only-map-route',
        sourceMap: region.map,
        destinationMap: region.destination.map,
        portalId: region.id,
        trigger: [x, y],
        sourceScript: region.script,
      });
      await runCommand({
        command: 'travel-via-region-portal',
        sourceMap: region.map,
        destinationMap: region.destination.map,
        x,
        y,
        portalId: region.id,
        requireMountBeforeRoute: true,
        navigationRecovery: true,
        excludedRoles: ['primary'],
        maxAdvanceMs: MAIN_STORY_REGION_PORTAL_MAX_MS,
        advanceEveryMs: MAIN_STORY_ROUTE_ADVANCE_MS,
      });
    }
    const finalPartner = await readRender(partnerPage);
    if (finalPartner.map_name !== destinationMap) {
      throw new Error(
        `partner-only route did not reach ${destinationMap}: ${finalPartner.map_name}`,
      );
    }
    await recordControllerEvent({
      kind: 'main-story-partner-only-route-complete',
      destinationMap,
      confirmed: finalPartner.player?.confirmed ?? null,
    });
  };

  const navigateControllerToMap = async (destinationMap) => {
    const initialRender = await readRender(page);
    const initialPartnerRender = partnerPage ? await readRender(partnerPage) : null;
    if (initialRender.map_name === destinationMap
      && (!initialPartnerRender || initialPartnerRender.map_name === destinationMap)) return;
    if (!await ensureControllerMapInteractions()) {
      throw new Error(`map interaction catalogue is unavailable for ${destinationMap}`);
    }

    // Item scripts teleport only their selected actor in the original server.
    // If the primary already reached the destination through typed UseItem,
    // plan the ordinary source route from the still-travelling partner.  The
    // region-portal executor already marks an actor at the destination as
    // inactive, so the primary waits there while the teammate follows.
    const routeOrigin = initialRender.map_name === destinationMap
      && initialPartnerRender?.map_name !== destinationMap
      ? initialPartnerRender
      : initialRender;

    const route = planMainStoryRoute(
      controllerMapInteractions,
      routeOrigin.map_name,
      destinationMap,
      routeOrigin,
      { routePolicy: scenario.routePolicy ?? 'least-gold' },
    );
    if (!route) {
      throw new Error(
        `no currently authorized original route from ${routeOrigin.map_name} to ${destinationMap}`,
      );
    }

    for (const region of route) {
      if (region.kind === 'npc') {
        const fixedNpcs = await readFixedMonsters();
        const provider = (fixedNpcs[region.map] ?? []).find((candidate) =>
          candidate.name === (region.requirements?.nearby_npc || region.provider)
            && candidate.entity_kind === 'FriendlyNpc');
        if (!provider) {
          throw new Error(`original NPC portal provider has no typed spawn: ${region.provider}`);
        }
        const partnerRender = partnerPage ? await readRender(partnerPage) : null;
        const partnerRequirementFailure = partnerRender
          ? routeRequirementFailure(region.requirements, partnerRender)
          : null;
        await recordControllerEvent({
          kind: 'main-story-npc-route',
          sourceMap: region.map,
          destinationMap: region.destination.map,
          portalId: region.id,
          provider: provider.name,
          providerPosition: [provider.x, provider.y],
          choiceIndex: region.choice?.index ?? null,
          choiceLabel: region.choice?.label ?? null,
          gold: region.requirements?.gold ?? 0,
          partnerRequirementFailure,
          sourceScript: region.script,
        });
        await runCommand({ command: 'walk-to', x: provider.x, y: provider.y });
        await runCommand({
          command: 'advance-until-npc-visible',
          name: provider.name,
          allowMountFallback: true,
          maxAdvanceMs: MAIN_STORY_NPC_NAV_MAX_MS,
          advanceEveryMs: MAIN_STORY_ROUTE_ADVANCE_MS,
        });
        await runCommand({ command: 'approach-npc', name: provider.name });
        await runCommand({
          command: 'advance-until-dialogue-open',
          maxAdvanceMs: 180_000,
          advanceEveryMs: 250,
        });
        const zeroBasedChoice = (region.choice?.index ?? 0) - 1;
        if (zeroBasedChoice < 0) {
          throw new Error(`original NPC portal has no selectable source row: ${region.id}`);
        }
        let selectedPortalChoice = false;
        for (let responseIndex = 0; responseIndex < 12; responseIndex += 1) {
          const dialogue = (await readRender(page)).dialogue;
          if (!dialogue?.node_id) {
            throw new Error(`original NPC portal dialogue closed before its table: ${provider.name}`);
          }
          const options = dialogue.options ?? [];
          if (options.length > 0) {
            const expectedRenderedChoice = renderedPortalChoiceLabel(region.choice);
            if (options[zeroBasedChoice] !== expectedRenderedChoice) {
              const drilldownIndex = sourcePortalDrilldownIndex(provider.name, options);
              if (drilldownIndex >= 0) {
                await recordControllerEvent({
                  kind: 'main-story-npc-route-menu-drilldown',
                  provider: provider.name,
                  portalId: region.id,
                  optionIndex: drilldownIndex,
                  optionLabel: options[drilldownIndex],
                  options,
                  nodeId: dialogue.node_id,
                });
                await submitDialogueResponse(`say ${drilldownIndex}`, dialogue.node_id);
                await clock.advance(50);
                logicalMs += 50;
                continue;
              }
              throw new Error(
                `original NPC portal choice drifted at ${provider.name}: ${JSON.stringify(options)}`,
              );
            }
            await recordControllerEvent({
              kind: 'main-story-npc-route-choice-verified',
              provider: provider.name,
              portalId: region.id,
              choiceIndex: region.choice.index,
              choiceLabel: region.choice.label,
              renderedChoice: expectedRenderedChoice,
              options,
              nodeId: dialogue.node_id,
            });
            await submitDialogueResponse(`say ${zeroBasedChoice}`, dialogue.node_id);
            selectedPortalChoice = true;
            break;
          }
          await recordControllerEvent({
            kind: 'main-story-npc-route-line-continued',
            provider: provider.name,
            portalId: region.id,
            nodeId: dialogue.node_id,
            text: dialogue.text,
          });
          await submitDialogueResponse('say 0', dialogue.node_id);
          await clock.advance(50);
          logicalMs += 50;
        }
        if (!selectedPortalChoice) {
          throw new Error(`original NPC portal table did not appear at ${provider.name}`);
        }
        for (let elapsed = 0; elapsed <= 180_000; elapsed += 250) {
          const render = await readRender(page);
          if (render.map_name === region.destination.map
            && render.map?.ready === true
            && (render.map?.cells_drawn ?? 0) > 0) break;
          if (elapsed === 180_000) {
            throw new Error(
              `NPC portal did not move primary from ${region.map} to ${region.destination.map}`,
            );
          }
          await clock.advance(250);
          logicalMs += 250;
        }
        if (partnerRequirementFailure) {
          throw new Error(
            `partner cannot use original NPC portal ${region.id}: ${partnerRequirementFailure}`,
          );
        }
        await travelPartnerViaNpcPortal(region, provider, zeroBasedChoice);
        continue;
      }
      const trigger = (region.quad ?? []).reduce(
        (sum, point) => [sum[0] + point[0], sum[1] + point[1]],
        [0, 0],
      );
      const pointCount = region.quad?.length ?? 0;
      if (pointCount === 0) throw new Error(`region portal has no source quad: ${region.id}`);
      const x = Math.round(trigger[0] / pointCount);
      const y = Math.round(trigger[1] / pointCount);
      await recordControllerEvent({
        kind: 'main-story-map-route',
        sourceMap: region.map,
        destinationMap: region.destination.map,
        portalId: region.id,
        trigger: [x, y],
        sourceScript: region.script,
      });
      await runCommand({
        command: 'travel-via-region-portal',
        sourceMap: region.map,
        destinationMap: region.destination.map,
        x,
        y,
        portalId: region.id,
        // Every controller-driven chapter begins after the source mount
        // reward.  Long cross-region routes must mount before movement, not
        // only after a foot path stalls: an unmounted low-level teammate can
        // otherwise be killed by populations crossed en route to the portal.
        requireMountBeforeRoute: true,
        navigationRecovery: true,
        routeFinalDestinationMap: destinationMap,
        maxAdvanceMs: MAIN_STORY_REGION_PORTAL_MAX_MS,
        advanceEveryMs: MAIN_STORY_ROUTE_ADVANCE_MS,
      });
    }
    const finalPrimary = await readRender(page);
    const finalPartner = partnerPage ? await readRender(partnerPage) : null;
    if (finalPrimary.map_name !== destinationMap
      || (finalPartner && finalPartner.map_name !== destinationMap)) {
      throw new Error(
        `controller route did not reunite party at ${destinationMap}: `
        + `primary=${finalPrimary.map_name}, partner=${finalPartner?.map_name ?? 'none'}`,
      );
    }
  };

  const regroupControllerPartyAfterNavigationReturn = async ({
    expectedMap,
    context,
    primaryRender = null,
    partnerRender = null,
  }) => {
    let primary = primaryRender ?? await readRender(page);
    let partner = partnerPage
      ? (partnerRender ?? await readRender(partnerPage))
      : null;
    if (primary.map_name === expectedMap
      && (!partner || partner.map_name === expectedMap)) {
      return { primaryRender: primary, partnerRender: partner, regrouped: false };
    }

    await recordControllerEvent({
      kind: 'navigation-cross-map-party-regroup-route',
      context,
      expectedMap,
      primaryMap: primary.map_name,
      partnerMap: partner?.map_name ?? null,
    });
    await command('disengage');
    if (partnerPage) await partnerCommand('disengage');

    // navigateControllerToMap plans from the primary. If only the partner was
    // returned to an earlier city, first take the primary there through the
    // original portal graph. The portal controller treats the partner as
    // already at that destination; the reunited pair can then travel back to
    // the interrupted map together. The same first leg also normalizes the
    // unlikely case where both clients returned to different cities.
    if (partner && partner.map_name !== expectedMap
      && primary.map_name !== partner.map_name) {
      await navigateControllerToMap(partner.map_name);
      primary = await readRender(page);
      partner = await readRender(partnerPage);
    }
    if (primary.map_name !== expectedMap
      || (partner && partner.map_name !== expectedMap)) {
      await navigateControllerToMap(expectedMap);
      primary = await readRender(page);
      partner = partnerPage ? await readRender(partnerPage) : null;
    }
    if (primary.map_name !== expectedMap
      || (partner && partner.map_name !== expectedMap)) {
      throw new Error(
        `navigation regroup did not restore ${context} at ${expectedMap}: `
        + `primary=${primary.map_name}, partner=${partner?.map_name ?? 'none'}`,
      );
    }
    await recordControllerEvent({
      kind: 'navigation-cross-map-party-regroup-complete',
      context,
      expectedMap,
      primaryConfirmed: primary.player?.confirmed ?? null,
      partnerConfirmed: partner?.player?.confirmed ?? null,
    });
    return { primaryRender: primary, partnerRender: partner, regrouped: true };
  };

  const visitMainStoryProvider = async ({
    catalogue,
    acquisitionGraph,
    persona,
    provider,
    offer = null,
    progressTaskId = null,
  }) => {
    await navigateControllerToMap(provider.map);
    let render = await readRender(page);
    render = await recoverDuringNavigation(
      page,
      'primary',
      render,
      provider.npc_name,
      command,
      { allowCrossMapReturn: true },
    );
    if (render.map_name !== provider.map) {
      const regrouped = await regroupControllerPartyAfterNavigationReturn({
        expectedMap: provider.map,
        context: provider.npc_name,
        primaryRender: render,
      });
      render = regrouped.primaryRender;
    }
    await recordControllerEvent({
      kind: 'main-story-provider-visit',
      provider: {
        npc_name: provider.npc_name,
        map: provider.map,
        x: provider.x,
        y: provider.y,
        spawn_id: provider.spawn_id,
      },
      offerTaskId: offer?.task_id ?? null,
      progressTaskId,
      taskVariable: progressTaskId == null
        ? null
        : render.task_variables?.[progressTaskId] ?? null,
      taskState: progressTaskId == null
        ? null
        : (render.tasks ?? []).find((task) => task.title === progressTaskId) ?? null,
    });
    const visible = (render.entities ?? []).some((entity) =>
      entity.kind === 'npc' && entity.name === provider.npc_name && entity.id);
    if (!visible) {
      // Long story hand-ins are ordinary source navigation and should use an
      // equipped mount up front. Waiting until a foot route reaches its first
      // LOW_OBST stall makes chapter runs spend minutes walking before using
      // the same HUD mount action a player would select immediately.
      await ensureMountedForNavigation(page, 'primary', render, provider.npc_name);
      render = await readRender(page);
      await runCommand({ command: 'walk-to', x: provider.x, y: provider.y });
      await runCommand({
        command: 'advance-until-npc-visible',
        name: provider.npc_name,
        allowMountFallback: true,
        navigationRecovery: true,
        maxAdvanceMs: MAIN_STORY_NPC_NAV_MAX_MS,
        advanceEveryMs: MAIN_STORY_ROUTE_ADVANCE_MS,
      });
    }
    // A long mounted approach can finish just as a pursuing population actor
    // lands another source-cadence hit.  Re-evaluate authoritative life after
    // the NPC becomes visible, not only before starting the route.  Otherwise
    // a multi-page source dialogue can begin with a nearly-dead actor and the
    // next legal response loses its session to Death.  This is an ordinary
    // typed medicine/return-city recovery; if it changes maps, rejoin through
    // the same audited portal graph before attempting the NPC again.
    render = await readRender(page);
    render = await recoverDuringNavigation(
      page,
      'primary',
      render,
      `${provider.npc_name} pre-dialogue`,
      command,
      { allowCrossMapReturn: true },
    );
    if (render.map_name !== provider.map) {
      const regrouped = await regroupControllerPartyAfterNavigationReturn({
        expectedMap: provider.map,
        context: `${provider.npc_name} pre-dialogue`,
        primaryRender: render,
      });
      render = regrouped.primaryRender;
      await runCommand({ command: 'walk-to', x: provider.x, y: provider.y });
      await runCommand({
        command: 'advance-until-npc-visible',
        name: provider.npc_name,
        allowMountFallback: true,
        navigationRecovery: true,
        maxAdvanceMs: MAIN_STORY_NPC_NAV_MAX_MS,
        advanceEveryMs: MAIN_STORY_ROUTE_ADVANCE_MS,
      });
    }
    const beforeTaskState = progressTaskId == null
      ? null
      : taskStateFingerprint(await readRender(page), progressTaskId);
    const talkBaseline = await readRender(page);
    const talkTarget = pickNpc(
      talkBaseline,
      [provider.npc_name],
      [provider.npc_name],
    );
    if (!talkTarget) {
      throw new Error(`typed NPC disappeared before talk: ${provider.npc_name}`);
    }
    const beforeTalkSequence = Number(talkBaseline.last_action_seq ?? 0);
    let acceptedWithoutDialogueAt = null;
    let providerFadeId = null;
    let directTalkDispatchedAt = null;
    await runCommand({ command: 'approach-npc', name: provider.npc_name });
    let sourceRangeObserved = false;
    let sourceRangeObservedAt = null;
    const providerApproachTimeoutMs = 180_000;
    const providerSourceRangeGraceMs = 65_000;
    for (let elapsed = 0; ; elapsed += 250) {
      const candidate = await readRender(page);
      if (candidate.dialogue?.node_id) break;
      if (candidate.screen_fade?.active) {
        if (providerFadeId !== candidate.screen_fade.fade_id) {
          providerFadeId = candidate.screen_fade.fade_id;
          await recordControllerEvent({
            kind: 'provider-screen-fade-capability-observed',
            provider: provider.npc_name,
            interactionId: candidate.screen_fade.interaction_id,
            fadeId: candidate.screen_fade.fade_id,
            level: candidate.screen_fade.level,
            targetLevel: candidate.screen_fade.target_level,
            stepMs: candidate.screen_fade.step_ms,
          });
        }
        const remainingLevels = Math.abs(
          Number(candidate.screen_fade.level) - Number(candidate.screen_fade.target_level),
        );
        const remainingMs = remainingLevels * Number(candidate.screen_fade.step_ms);
        if (remainingMs > 0) {
          await clock.advanceClients(remainingMs);
          logicalMs += remainingMs;
          await recordControllerEvent({
            kind: 'provider-screen-fade-client-cadence-advanced',
            provider: provider.npc_name,
            fadeId: candidate.screen_fade.fade_id,
            remainingLevels,
            remainingMs,
          });
        }
        await clock.advanceClients(0);
        continue;
      }
      if (providerTalkAcknowledged(candidate, beforeTalkSequence, talkTarget.id)
        && actionResultCode(candidate.last_action) === 1) {
        acceptedWithoutDialogueAt ??= elapsed;
        // A TalkToNpc acknowledgement can arrive well before the source VM's
        // dialogue or screen-fade capability under remote browser/server load.
        // Keep the interaction alive through the existing 30-second
        // single-flight retry window; returning after two controlled seconds
        // made the controller misclassify delayed original UI as unavailable.
        if (elapsed - acceptedWithoutDialogueAt >= 65_000) {
          await recordControllerEvent({
            kind: 'provider-talk-completed-without-dialogue',
            provider: provider.npc_name,
            targetId: talkTarget.id,
            outcome: candidate.last_action,
          });
          return {
            sourceProgressionSelected: false,
            progressedWithoutDialogue: false,
            dialogueUnavailable: true,
          };
        }
      }
      if (progressTaskId != null
        && taskStateFingerprint(candidate, progressTaskId) !== beforeTaskState) {
        await recordControllerEvent({
          kind: 'provider-task-progressed-without-dialogue',
          provider: provider.npc_name,
          taskId: progressTaskId,
        });
        return {
          sourceProgressionSelected: true,
          progressedWithoutDialogue: true,
        };
      }
      const stopped = candidate.player?.server_motion == null
        && candidate.player?.moving === false
        && candidate.player?.run_active === false
        && candidate.player?.path_waiting === false
        && candidate.player?.waypoints_remaining === 0;
      if (elapsed > 0 && stopped && elapsed % 1_000 === 0) {
        const npc = pickNpc(candidate, [provider.npc_name], [provider.npc_name]);
        if (!npc) {
          throw new Error(`typed NPC disappeared while approaching ${provider.npc_name}`);
        }
        const confirmed = candidate.player?.confirmed;
        if (!Array.isArray(confirmed) || confirmed.length !== 2) {
          throw new Error(`provider approach has no authoritative position: ${provider.npc_name}`);
        }
        const dx = Math.abs(npc.world_x - confirmed[0]);
        const dy = Math.abs(npc.world_y - confirmed[1]);
        if (dx < 200 && dy < 100) {
          const firstSourceRangeSample = !sourceRangeObserved;
          if (firstSourceRangeSample) {
            sourceRangeObserved = true;
            sourceRangeObservedAt = elapsed;
            await recordControllerEvent({
              kind: 'production-provider-approach-entered-source-range',
              provider: provider.npc_name,
              confirmed,
              npc: [npc.world_x, npc.world_y],
              dx,
              dy,
              beforeTalkSequence,
              lastActionSeq: candidate.last_action_seq ?? null,
              lastAction: candidate.last_action ?? null,
            });
          }
          const retry = providerTalkRetryCommand({
            elapsedMs: elapsed,
            withinSourceRange: true,
            firstSourceRangeSample,
            sourceRangeAgeMs: elapsed - sourceRangeObservedAt,
          });
          if (retry) {
            await recordControllerEvent({
              kind: 'retry-production-provider-talk-in-source-range',
              provider: provider.npc_name,
              confirmed,
              npc: [npc.world_x, npc.world_y],
              dx,
              dy,
              beforeTalkSequence,
              lastActionSeq: candidate.last_action_seq ?? null,
              lastAction: candidate.last_action ?? null,
            });
            selectedNpc = npc;
            await command(`${retry} ${npc.id}`);
            if (retry === 'talknow') {
              directTalkDispatchedAt = Date.now();
              // Give the WebSocket task one wall turn to enqueue TalkToNpc,
              // then commit exactly one authoritative simulation tick. This
              // mirrors DialogueResponse acknowledgement: no tick means a
              // paused server never consumes gameplay input, while a stream
              // of ticks can starve the source-script world transaction.
              await page.waitForTimeout(1_000);
              await clock.advance(1);
              logicalMs += 1;
            }
          }
          // Do not continue here. The production client emits TalkToNpc only
          // after the authoritative Stop reaches this range. Skipping the
          // controlled clock at the bottom of the loop leaves that newly sent
          // command queued forever, so the source VM can never publish its
          // first dialogue node.
        } else {
          const retry = providerTalkRetryCommand({
            elapsedMs: elapsed,
            withinSourceRange: false,
            firstSourceRangeSample: false,
          });
          if (retry) {
            await recordControllerEvent({
              kind: 'retry-production-provider-approach',
              provider: provider.npc_name,
              confirmed,
              npc: [npc.world_x, npc.world_y],
              dx,
              dy,
            });
            selectedNpc = npc;
            await command(`${retry} ${npc.id}`);
          }
        }
      }
      if (directTalkDispatchedAt != null) {
        if (Date.now() - directTalkDispatchedAt >= providerSourceRangeGraceMs) {
          throw new Error(`dialogue did not open after in-range typed talk: ${provider.npc_name}`);
        }
        // TalkToNpc is already on the formal WebSocket. Repeated debug-clock
        // HTTP mutations can contend with the source-script transaction that
        // is accepting it, so only let paused clients consume network frames
        // until a dialogue, action outcome, or task mutation is visible.
        await clock.advanceClients(0);
        await page.waitForTimeout(20);
        continue;
      }
      // A production ActorMotion Stop can legitimately arrive on the final
      // approach tick. That Stop is what authorizes the client to emit the
      // pending TalkToNpc command, so timing out on the same tick discards a
      // command that has only just reached the server. Once source range is
      // observed, retain the same single-flight 65-second capability window
      // used for an accepted talk awaiting its first dialogue node.
      const approachDeadlineMs = sourceRangeObservedAt == null
        ? providerApproachTimeoutMs
        : Math.max(
          providerApproachTimeoutMs,
          sourceRangeObservedAt + providerSourceRangeGraceMs,
        );
      if (elapsed >= approachDeadlineMs) {
        throw new Error(`dialogue did not open after segmented talk navigation: ${provider.npc_name}`);
      }
      await clock.advance(250);
      logicalMs += 250;
    }
    const dialogueResult = await respondToControllerDialogue({
      catalogue,
      acquisitionGraph,
      persona,
      provider,
      offer,
    });
    await clock.advance(100);
    logicalMs += 100;
    return dialogueResult;
  };

  const combatStepForController = async (
    action,
    render,
    { preferredPopulationTargetId = null } = {},
  ) => {
    const task = (render.tasks ?? []).find((candidate) => candidate.title === action.task_id);
    const declaredObjective = (task?.objectives ?? []).find((candidate) =>
      candidate.target === action.target && candidate.complete !== true);
    const inventoryBackedDependency = declaredObjective == null
      && action.kind === 'acquire-item-objective'
      && action.source?.kind === 'task-drop'
      && action.objective?.kind === 'item';
    const implicitGate = action.source?.kind === 'scripted-combat'
      && Number.isInteger(action.source?.source_variable)
      ? action.source
      : null;
    const objective = declaredObjective ?? action.objective ?? (implicitGate ? {
      kind: 'kill',
      target: action.target,
      progress: 0,
      required: 1,
      complete: false,
    } : null);
    if (!objective) {
      throw new Error(`main-story combat objective disappeared: ${action.task_id}/${action.target}`);
    }
    const target = action.source?.targets?.[0] ?? { monster: action.target };
    const monster = target.monster ?? action.target;
    const productionPopulation = await readProductionPopulation();
    let targetMap;
    let route;
    let productionPopulationStep;
    const visibleScriptedTargets = (render.entities ?? []).filter((entity) =>
      entity.name === monster
        && typeof entity.id === 'string'
        && entity.id.startsWith('entity/npc-spawn/source-script/')
        && Number(entity.hp) > 0
        && Number.isFinite(entity.world_x)
        && Number.isFinite(entity.world_y));
    const scriptedSpawn = action.source?.spawn?.monster === monster
      ? { ...action.source.spawn, map: render.map_name }
      : (action.source?.spawn_items ?? [])
        .flatMap((item) => item.spawns ?? [])
        .find((spawn) => spawn.monster === monster);
    const scriptedEncounter = visibleScriptedTargets.length > 0 || scriptedSpawn != null;
    if (visibleScriptedTargets.length > 0) {
      targetMap = render.map_name;
      route = visibleScriptedTargets.map((entity) => ({
        x: entity.world_x,
        y: entity.world_y,
        targetId: entity.id,
      }));
      await recordControllerEvent({
        kind: 'runtime-scripted-enemy-route-selected',
        taskId: action.task_id,
        monster,
        map: targetMap,
        route,
        evidence: visibleScriptedTargets.map((entity) => ({
          id: entity.id,
          hp: entity.hp,
          hpMax: entity.hp_max,
          position: [entity.world_x, entity.world_y],
        })),
      });
    } else if (scriptedSpawn) {
      if (!scriptedSpawn.map
        || !Number.isInteger(scriptedSpawn.x)
        || !Number.isInteger(scriptedSpawn.y)) {
        throw new Error(`scripted enemy spawn has incomplete source geometry: ${monster}`);
      }
      targetMap = scriptedSpawn.map;
      route = [{ x: scriptedSpawn.x, y: scriptedSpawn.y }];
      await recordControllerEvent({
        kind: 'scripted-enemy-route-selected',
        taskId: action.task_id,
        monster,
        map: targetMap,
        route,
        evidence: scriptedSpawn.evidence,
      });
    } else try {
      targetMap = resolvePopulationMap(
        productionPopulation,
        monster,
        render.map_name,
        target.map ?? null,
      );
      productionPopulationStep = {
        map: targetMap,
        name: monster,
        ...(typeof preferredPopulationTargetId === 'string'
          ? { targetId: preferredPopulationTargetId }
          : {}),
      };
    } catch (error) {
      if (!String(error?.message ?? error).includes('no audited population map')) throw error;
      const fixedMonsters = await readFixedMonsters();
      targetMap = resolvePopulationMap(
        fixedMonsters,
        monster,
        render.map_name,
        target.map ?? null,
      );
      route = (fixedMonsters[targetMap] ?? [])
        .filter((entry) => entry.name === monster
          && entry.entity_kind === 'Enemy'
          && entry.fixed_position === true)
        .map((entry) => ({
          x: entry.x,
          y: entry.y,
          ...(typeof entry.spawn_id === 'string' && entry.spawn_id.length > 0
            ? { targetId: `entity/${entry.spawn_id}` }
            : {}),
        }));
      if (route.length === 0) {
        throw new Error(`task target has no audited fixed enemy route: ${targetMap}/${monster}`);
      }
      await recordControllerEvent({
        kind: 'fixed-enemy-route-selected',
        taskId: action.task_id,
        monster,
        map: targetMap,
        route,
        source: 'data/monsters/by_map.json',
      });
    }
    await navigateControllerToMap(targetMap);
    // Dialogue-gated source scripts such as 太湖妖怪 create one actor of each
    // objective type per interaction. Advance exactly one authoritative kill
    // counter, then let the state-driven controller decide whether another
    // original provider interaction is required. Asking this combat command
    // to jump directly from 0/4 to 4/4 would incorrectly assume a production
    // respawn that these AddNpc actors do not have.
    const combatProgress = Number.isFinite(action.completion_progress)
      ? action.completion_progress
      : objective.required;
    const partnerCombatPolicyRender = partnerPage ? await readRender(partnerPage) : null;
    await runCommand({
      command: objective.kind === 'kill' ? 'complete-combat-objectives' : 'acquire-task-drops',
      taskId: action.task_id,
      name: monster,
      ...(productionPopulationStep ? { productionPopulation: productionPopulationStep } : { route }),
      objectives: [{
        kind: objective.kind,
        target: objective.target,
        progress: combatProgress,
        ...(inventoryBackedDependency ? { completion: 'inventory' } : {}),
      }],
      implicitCombatGate: implicitGate,
      maxRouteAdvanceMs: 1_200_000,
      routeAdvanceMs: 1_000,
      maxCombatMs: 1_800_000,
      combatAdvanceMs: 500,
      combatTraceEveryMs: 10_000,
      basicAttackCycleMs: 1_400,
      minimumAttackWindowMs: 1_800,
      minimumRetryAttackWindowMs: 4_000,
      recoveryIntervalMs: 1_000,
      // The source one-second preparation/cooldown still applies. Dynamic
      // main-story combat uses the strongest provisioned source medicine so
      // one recovery cadence can cover an observed high-level monster hit.
      recoveryAdvanceMs: 1_000,
      recoveryItem: '益元丹',
      recoveryLifePerItem: 880,
      recoveryAmount: 880,
      recoveryMaxUsesPerWindow: 1,
      recoveryTriggerLife: 800,
      // Source-scripted actors belong to the initiating task transaction, so
      // the primary character keeps sole ownership of those encounters.
      // Ordinary population/fixed enemies are real party combat: wait for the
      // primary's first damage (preserving task/drop ownership), then let the
      // second authenticated character contribute and recover from its own
      // inventory.  This is required for sustained multi-kill objectives such
      // as 风波无定 instead of treating the real teammate as scenery.
      ...mainStoryPartyCombatPolicy(
        scriptedEncounter ? { evidence: 'source-script' } : null,
        {
          primaryProfession: render.character_state?.profession,
          partnerProfession: partnerCombatPolicyRender?.character_state?.profession,
        },
      ),
      pickupRetryMs: 1_400,
    });
  };

  const gatherSourceItemForController = async (action) => {
    if (action.role !== 'primary') {
      throw new Error(`source gathering requires the active scenario actor: ${action.role}`);
    }
    const sourceCandidates = action.source?.sources ?? [action.source];
    const current = await readRender(page);
    const source = sourceCandidates.find((candidate) =>
      (candidate?.populations ?? []).some((entry) => entry.map === current.map_name))
      ?? sourceCandidates[0];
    const populations = source?.populations ?? [];
    if (populations.length === 0) {
      throw new Error(`source gathering has no audited population: ${action.target}`);
    }
    const population = populations.find((entry) => entry.map === current.map_name)
      ?? populations[0];
    await navigateControllerToMap(population.map);
    let render = await readRender(page);
    const route = nearestNeighborRoute(
      populationRoutePoints(
        await readProductionPopulation(),
        population.map,
        source.resource,
      ),
      {
        x: render.camera?.player_x ?? 0,
        y: render.camera?.player_y ?? 0,
      },
    );
    if (route.length === 0) {
      throw new Error(
        `source gathering route is empty: ${population.map}/${source.resource}`,
      );
    }
    let routeCursor = 0;
    const quantity = (state) => recoveryItemQuantity(state, action.target);
    const readyMs = Math.max(1, source.ready_seconds ?? 5) * 1_000;
    const interaction = source.interaction ?? 'gather';
    for (let attempt = 1; attempt <= 160; attempt += 1) {
      render = await readRender(page);
      if (quantity(render) >= action.required) return;
      let resource = (render.entities ?? []).find((entity) =>
        entity.name === source.resource
          && entity.interaction === interaction
          && typeof entity.id === 'string');
      while (!resource && routeCursor < route.length) {
        const point = route[routeCursor];
        routeCursor += 1;
        await command(`walk ${point.x} ${point.y}`);
        for (let elapsed = 0; elapsed <= 1_200_000; elapsed += 1_000) {
          render = await readRender(page);
          resource = (render.entities ?? []).find((entity) =>
            entity.name === source.resource
              && entity.interaction === interaction
              && typeof entity.id === 'string');
          if (resource || hasArrivedAtRoutePoint(render, point, elapsed)) break;
          if (elapsed === 1_200_000) break;
          await clock.advance(1_000);
          logicalMs += 1_000;
        }
      }
      if (!resource) {
        throw new Error(
          `no live source gathering node remains: ${population.map}/${source.resource}`,
        );
      }
      await command(`walk ${resource.world_x} ${resource.world_y}`);
      for (let elapsed = 0; elapsed <= 180_000; elapsed += 250) {
        render = await readRender(page);
        const stopped = combatActorIsStationary(render);
        const confirmed = render.player?.confirmed ?? [];
        if (stopped && Array.isArray(confirmed)
          && Math.abs(confirmed[0] - resource.world_x) < 128
          && Math.abs(confirmed[1] - resource.world_y) < 64) break;
        if (elapsed === 180_000) {
          throw new Error(`did not enter source gathering range: ${source.resource}`);
        }
        await clock.advance(250);
        logicalMs += 250;
      }
      render = await ensureDismountedForCombat(
        page,
        'primary',
        source.resource,
      );
      const before = quantity(render);
      await command(`clickid ${resource.id}`);
      await clock.advance(readyMs + 250);
      logicalMs += readyMs + 250;
      render = await readRender(page);
      const floorItems = (render.entities ?? []).filter((entity) =>
        (entity.kind === 'item' || entity.kind === 'floor_item')
          && typeof entity.id === 'string');
      const preferred = floorItems.find((entity) => entity.name === action.target);
      for (const floorItem of preferred ? [preferred] : floorItems) {
        await command(`clickid ${floorItem.id}`);
        await clock.advance(1_000);
        logicalMs += 1_000;
        render = await readRender(page);
        if (quantity(render) > before) break;
      }
      await recordControllerEvent({
        kind: 'main-story-source-gather-attempt',
        taskId: action.task_id,
        item: action.target,
        required: action.required,
        attempt,
        resource: source.resource,
        interaction,
        resourceId: resource.id,
        map: population.map,
        before,
        after: quantity(render),
        floorItems: floorItems.map((item) => ({ id: item.id, name: item.name })),
      });
    }
    throw new Error(
      `source gathering did not acquire ${action.required} ${action.target}`,
    );
  };

  const useTeamRoleSpawnItem = async (action) => {
    if (action.role !== 'primary') {
      throw new Error(`source item branch requires the active scenario actor: ${action.role}`);
    }
    await navigateControllerToMap(action.spawn.map);
    let render = await readRender(page);
    const before = recoveryItemQuantity(render, action.item_name);
    if (before <= 0) throw new Error(`source branch item is absent: ${action.item_name}`);
    render = await ensureDismountedForCombat(page, 'primary', action.target);
    const itemUse = await submitItemUseWithAck(
      page,
      render,
      recoveryCommand(render, action.item_name),
      action.item_name,
    );
    if (!itemUse.accepted) {
      throw new Error(
        `source branch item was rejected: ${action.item_name}/${itemUse.outcome?.reason ?? ''}`,
      );
    }
    await clock.advance(250);
    logicalMs += 250;
    render = await settleItemUse(page, await readRender(page), action.item_name, before);
    const target = (render.entities ?? []).find((entity) =>
      entity.name === action.target && Number(entity.hp) > 0);
    await recordControllerEvent({
      kind: 'main-story-team-role-spawn-item-used',
      taskId: action.task_id,
      item: action.item_name,
      target: action.target,
      spawn: action.spawn,
      before,
      after: recoveryItemQuantity(render, action.item_name),
      targetId: target?.id ?? null,
    });
    if (!target) throw new Error(`source branch item did not spawn ${action.target}`);
  };

  const completeTeamRoleScriptedCombat = async (action) => {
    if (action.role !== 'primary') {
      throw new Error(`source combat branch requires the active scenario actor: ${action.role}`);
    }
    await navigateControllerToMap(action.source.spawn.map);
    let render = await readRender(page);
    let target = (render.entities ?? []).find((entity) =>
      entity.name === action.target && Number(entity.hp) > 0 && typeof entity.id === 'string');
    if (!target) throw new Error(`source branch target is absent: ${action.target}`);
    render = await ensureDismountedForCombat(page, 'primary', action.target);
    await command(`clickid ${target.id}`);
    for (let elapsed = 0; elapsed <= 300_000; elapsed += 500) {
      render = await readRender(page);
      target = (render.entities ?? []).find((entity) => entity.id === target.id);
      if (!target || Number(target.hp) <= 0) {
        await command('disengage');
        await recordControllerEvent({
          kind: 'main-story-team-role-scripted-combat-complete',
          taskId: action.task_id,
          target: action.target,
          elapsed,
          spawn: action.source.spawn,
        });
        return;
      }
      if ((render.player?.life ?? 1) <= 0) {
        throw new Error(`active actor died fighting source branch target: ${action.target}`);
      }
      if (elapsed > 0 && elapsed % 4_000 === 0) await command(`clickid ${target.id}`);
      if (elapsed === 300_000) break;
      await clock.advance(500);
      logicalMs += 500;
    }
    throw new Error(`source branch target did not die: ${action.target}`);
  };

  const runMainStoryController = async (step) => {
    const { catalogue, acquisitionGraph, mapInteractions } = await readMainStoryControllerData();
    controllerMapInteractions = mapInteractions;
    const persona = step.persona ?? 'immortal';
    const targetTaskId = step.untilTaskId;
    const controllerCombatOptions = {
      preferredPopulationTargetId: step.preferredPopulationTargetId ?? null,
    };
    if (!targetTaskId) throw new Error('run-main-story-controller requires untilTaskId');
    let targetWasObserved = false;
    // Source RandomNpcPos moves the exact nearby provider after a scripted
    // encounter. The production population catalogue deliberately retains its
    // original spawn coordinates, so never route back to a provider this
    // controller has already observed the source script relocate.
    const relocatedScriptedProviderPoints = new Set();
    for (let actionIndex = 0; actionIndex < (step.maxActions ?? 256); actionIndex += 1) {
      const render = await readRender(page);
      const targetTask = (render.tasks ?? []).find((task) => task.title === targetTaskId);
      if (targetTask) targetWasObserved = true;
      const targetStatusReached = targetTask?.status === (step.untilStatus ?? '已完成');
      const targetStepReached = step.untilStepIndex == null
        || Number(targetTask?.step_index) >= step.untilStepIndex;
      const targetSourceVariable = render.task_variables?.[targetTaskId] ?? null;
      const targetSourceVariableReached = step.untilSourceVariable == null
        || Number(targetSourceVariable) >= step.untilSourceVariable;
      if (targetStatusReached && targetStepReached && targetSourceVariableReached) {
        await recordControllerEvent({
          kind: 'main-story-controller-target-reached',
          taskId: targetTaskId,
          status: targetTask.status,
          stepIndex: targetTask.step_index,
          sourceVariable: targetSourceVariable,
          actionCount: actionIndex,
        });
        await capture(step.untilStepIndex == null
          ? `controller-completed-${targetTaskId}`
          : `controller-reached-${targetTaskId}-step-${step.untilStepIndex}`);
        return;
      }
      // Source task completion removes the task from the active browser set
      // before the next full task snapshot can expose its durable Completed
      // record. Only accept that transition after this controller invocation
      // personally observed the target task, then require the scenario's
      // reconnect snapshot and the Rust post-restart storage assertion to prove
      // the final status. A task absent at controller start remains blocked.
      if (!targetTask && targetWasObserved) {
        let completedRender = null;
        try {
          completedRender = await waitPageUntil(
            page,
            `${targetTaskId} completed snapshot after leaving active set`,
            step.completionSnapshotTimeoutMs ?? 30_000,
            (candidate) => (candidate.tasks ?? []).some((task) =>
              task.title === targetTaskId
                && task.status === (step.untilStatus ?? '已完成')),
          );
        } catch {
          // The production server restart assertion remains the final durable
          // authority when an incremental browser frame omits the completed
          // record. Preserve the exact transition in the report either way.
        }
        const completedTask = (completedRender?.tasks ?? [])
          .find((task) => task.title === targetTaskId);
        if (completedTask) {
          await recordControllerEvent({
            kind: 'main-story-controller-target-reached-after-active-removal',
            taskId: targetTaskId,
            status: completedTask.status,
            stepIndex: completedTask.step_index,
            actionCount: actionIndex,
          });
          await capture(`controller-completed-${targetTaskId}`);
          return;
        }
        await recordControllerEvent({
          kind: 'main-story-controller-target-left-active-set',
          taskId: targetTaskId,
          expectedStatus: step.untilStatus ?? '已完成',
          actionCount: actionIndex,
        });
        await capture(`controller-left-active-${targetTaskId}`);
        return;
      }
      const partnerRender = partnerPage ? await readRender(partnerPage) : null;
      const action = nextMainStoryAction({
        catalogue,
        persona,
        actorGender: step.actorGender ?? (persona === 'immortal' ? 'female' : 'male'),
        render,
        partnerRender,
        partnerGender: step.partnerGender ?? (persona === 'immortal' ? 'male' : 'female'),
        acquisitionGraph,
      });
      await recordControllerEvent({ kind: 'main-story-action', actionIndex, action });
      if (action.kind === 'blocked') {
        throw new Error(`main-story controller blocked: ${JSON.stringify(action)}`);
      }
      if (action.kind === 'run-complete') {
        throw new Error(`main-story controller completed its persona before ${targetTaskId}`);
      }
      if (action.kind === 'team-role-visit-provider') {
        if (action.role !== 'primary') {
          throw new Error(
            `team role ${action.actor_gender} must be the active scenario actor before visiting `
            + `${action.provider.npc_name}`,
          );
        }
        const sourceProvider = providerCandidatesForTask(catalogue, action.task_id)
          .find((provider) => provider.npc_name === action.provider.npc_name
            && provider.map === action.provider.map) ?? action.provider;
        const offer = (sourceProvider.task_offers ?? [])
          .find((entry) => entry.task_id === action.task_id
            && (entry.actor_gender == null || entry.actor_gender === action.actor_gender));
        const before = taskStateFingerprint(render, action.task_id);
        const visit = await visitMainStoryProvider({
          catalogue,
          acquisitionGraph,
          persona,
          provider: sourceProvider,
          offer,
          progressTaskId: action.task_id,
        });
        const after = taskStateFingerprint(await readRender(page), action.task_id);
        if (after === before && !visit.sourceProgressionSelected) {
          throw new Error(
            `source team role provider did not advance ${action.task_id}/`
            + `${action.actor_gender}/${action.provider.npc_name}`,
          );
        }
        continue;
      }
      if (action.kind === 'team-role-acquire-item') {
        if (action.source?.kind === 'source-gather') {
          await gatherSourceItemForController(action);
          continue;
        }
        if (action.source?.kind === 'task-drop') {
          await combatStepForController({
            kind: 'acquire-item-objective',
            task_id: action.task_id,
            target: action.target,
            source: action.source,
            objective: {
              kind: 'item',
              target: action.target,
              progress: action.progress,
              required: action.required,
              complete: false,
            },
          }, render, controllerCombatOptions);
          continue;
        }
        throw new Error(`unsupported source team item strategy: ${JSON.stringify(action)}`);
      }
      if (action.kind === 'team-role-acquire-script-items') {
        if (action.role !== 'primary') {
          throw new Error(
            `source scripted acquisition requires the active scenario actor: ${action.role}`,
          );
        }
        const beforeRender = await readRender(page);
        const beforeItems = Object.fromEntries(action.requirements.map((requirement) => [
          requirement.item_name,
          recoveryItemQuantity(beforeRender, requirement.item_name),
        ]));
        const beforeGold = beforeRender.character_state?.gold ?? null;
        await visitMainStoryProvider({
          catalogue,
          acquisitionGraph,
          persona,
          provider: action.provider,
          offer: action.offer,
        });
        const afterRender = await readRender(page);
        const afterItems = Object.fromEntries(action.requirements.map((requirement) => [
          requirement.item_name,
          recoveryItemQuantity(afterRender, requirement.item_name),
        ]));
        if (!action.requirements.every((requirement) =>
          afterItems[requirement.item_name] >= requirement.required
            && afterItems[requirement.item_name] > beforeItems[requirement.item_name])) {
          throw new Error(
            `source scripted acquisition did not grant all items: ${JSON.stringify({
              beforeItems,
              afterItems,
            })}`,
          );
        }
        if (Number.isFinite(beforeGold) && Number.isFinite(action.cost?.gold)
          && beforeGold - afterRender.character_state.gold !== action.cost.gold) {
          throw new Error(
            `source scripted acquisition gold cost drifted: `
            + `${beforeGold}/${afterRender.character_state.gold}/${action.cost.gold}`,
          );
        }
        await recordControllerEvent({
          kind: 'main-story-team-role-script-items-acquired',
          taskId: action.task_id,
          actorGender: action.actor_gender,
          provider: action.provider.npc_name,
          beforeItems,
          afterItems,
          beforeGold,
          afterGold: afterRender.character_state?.gold ?? null,
          cost: action.cost,
          grantEvidence: action.grant_evidence,
        });
        continue;
      }
      if (action.kind === 'team-role-use-spawn-item') {
        await useTeamRoleSpawnItem(action);
        continue;
      }
      if (action.kind === 'team-role-combat') {
        await completeTeamRoleScriptedCombat(action);
        continue;
      }
      if (action.kind === 'discover-task-source') {
        const mergeUnique = (left = [], right = [], key) => {
          const merged = new Map(left.map((entry) => [key(entry), entry]));
          for (const entry of right) merged.set(key(entry), entry);
          return [...merged.values()];
        };
        const candidatesByProvider = new Map();
        for (const entry of action.provider_sources ?? []) {
          for (const provider of entry.providers ?? []) {
            const key = `${provider.map}\0${provider.spawn_id ?? provider.npc_name}`;
            const existing = candidatesByProvider.get(key);
            if (!existing) {
              candidatesByProvider.set(key, {
                provider: { ...provider },
                taskIds: [entry.task_id],
                automaticStarts: provider.automatic_task_start
                  ? [{ taskId: entry.task_id, evidence: provider.automatic_task_start }]
                  : [],
              });
              continue;
            }
            existing.taskIds.push(entry.task_id);
            existing.provider.task_offers = mergeUnique(
              existing.provider.task_offers,
              provider.task_offers,
              (offer) => `${offer.task_id}\0${offer.choice_node_id}`,
            );
            existing.provider.task_progression_choices = mergeUnique(
              existing.provider.task_progression_choices,
              provider.task_progression_choices,
              (choice) => `${choice.task_id}\0${choice.choice_node_id}`,
            );
            existing.provider.task_links = mergeUnique(
              existing.provider.task_links,
              provider.task_links,
              (link) => `${link.node_id}\0${link.command}`,
            );
            if (provider.automatic_task_start) {
              existing.automaticStarts.push({
                taskId: entry.task_id,
                evidence: provider.automatic_task_start,
              });
            }
          }
        }
        const before = await readRender(page);
        const beforeFingerprints = new Map(action.allowed_task_ids.map((taskId) => [
          taskId,
          taskStateFingerprint(before, taskId),
        ]));
        const candidates = [...candidatesByProvider.values()].sort((left, right) =>
          (Number(right.taskIds.includes(targetTaskId))
            - Number(left.taskIds.includes(targetTaskId)))
          || (Number(right.provider.map === before.map_name)
            - Number(left.provider.map === before.map_name)));
        let discovered = null;
        for (const candidate of candidates) {
          await recordControllerEvent({
            kind: 'main-story-source-probe',
            provider: candidate.provider.npc_name,
            map: candidate.provider.map,
            candidateTaskIds: candidate.taskIds,
            automaticStarts: candidate.automaticStarts,
          });
          await visitMainStoryProvider({
            catalogue,
            acquisitionGraph,
            persona,
            provider: candidate.provider,
          });
          const after = await readRender(page);
          discovered = action.allowed_task_ids.find((taskId) =>
            taskStateFingerprint(after, taskId) !== beforeFingerprints.get(taskId)
              && (after.tasks ?? []).some((task) => task.title === taskId));
          if (discovered) {
            await recordControllerEvent({
              kind: 'main-story-source-discovered',
              provider: candidate.provider.npc_name,
              taskId: discovered,
            });
            break;
          }
        }
        if (!discovered) {
          throw new Error(
            `no currently eligible source task among ${action.allowed_task_ids.join(',')}`,
          );
        }
        continue;
      }
      if (action.kind === 'discover-task-offer' || action.kind === 'discover-task-start') {
        const providerGroups = action.kind === 'discover-task-start'
          ? action.provider_starts ?? []
          : action.provider_offers ?? [];
        const candidate = providerGroups
          .flatMap((entry) => entry.providers.map((provider) => ({
            taskId: entry.task_id,
            provider,
            offer: (provider.task_offers ?? []).find((offer) => offer.task_id === entry.task_id),
            automaticStart: provider.automatic_task_start ?? null,
          })))
          .find((entry) => entry.offer || entry.automaticStart);
        if (!candidate) {
          throw new Error(`no source-backed task start for ${action.allowed_task_ids.join(',')}`);
        }
        if (candidate.automaticStart) {
          await recordControllerEvent({
            kind: 'main-story-automatic-task-start-selected',
            taskId: candidate.taskId,
            provider: candidate.provider.npc_name,
            evidence: candidate.automaticStart,
          });
        }
        await visitMainStoryProvider({
          catalogue,
          acquisitionGraph,
          persona,
          provider: candidate.provider,
          offer: candidate.offer,
          progressTaskId: candidate.taskId,
        });
        const after = await readRender(page);
        if (!(after.tasks ?? []).some((task) => task.title === candidate.taskId)) {
          throw new Error(`source task start did not activate ${candidate.taskId}`);
        }
        continue;
      }
      if (action.kind === 'complete-prerequisite-provider') {
        const completed = new Set(
          (render.tasks ?? []).filter((task) => task.status === '已完成').map((task) => task.title),
        );
        const providerTaskId = action.provider_task_ids.find((taskId) => !completed.has(taskId));
        const provider = providerCandidatesForTask(catalogue, providerTaskId)
          .find((candidate) => (candidate.task_offers ?? [])
            .some((offer) => offer.task_id === providerTaskId));
        const offer = provider?.task_offers?.find((entry) => entry.task_id === providerTaskId);
        if (!providerTaskId || !provider || !offer) {
          throw new Error(`no incomplete prerequisite provider for ${action.task_id}/${action.target}`);
        }
        await visitMainStoryProvider({
          catalogue, acquisitionGraph, persona, provider, offer,
          progressTaskId: providerTaskId,
        });
        continue;
      }
      if (action.kind === 'use-task-item') {
        const effect = action.expected_effect;
        if (!effect?.map || !Number.isFinite(effect.x) || !Number.isFinite(effect.y)) {
          throw new Error(`task item has no audited teleport effect: ${action.task_id}/${action.item_name}`);
        }
        // The source item teleports only the selected actor.  Send the second
        // real character through the ordinary region-portal graph first while
        // the item owner waits in the safe source city.  Using the item first
        // strands the owner inside a dense hostile population for the entire
        // teammate route and deterministically exhausts medicine or dies.
        if (partnerPage) {
          const waitingPartner = await readRender(partnerPage);
          if (waitingPartner.map_name !== effect.map) {
            await recordControllerEvent({
              kind: 'main-story-task-item-deferred-for-partner-route',
              taskId: action.task_id,
              item: action.item_name,
              primaryMap: render.map_name,
              partnerMap: waitingPartner.map_name,
              destinationMap: effect.map,
            });
            await navigatePartnerToMap(effect.map);
          }
        }
        let itemRender = await readRender(page);
        const beforeMap = itemRender.map_name;
        const beforeQuantity = recoveryItemQuantity(itemRender, action.item_name);
        if (beforeQuantity <= 0) {
          throw new Error(`task item is absent: ${action.task_id}/${action.item_name}`);
        }
        const terminalItemEffect = (candidate) => {
          const candidateConfirmed = candidate.player?.confirmed ?? [];
          const candidateX = Number(candidateConfirmed[0]);
          const candidateY = Number(candidateConfirmed[1]);
          return candidate.map_name === effect.map
            && Number.isFinite(candidateX)
            && Number.isFinite(candidateY)
            && Math.abs(candidateX - effect.x) <= 64
            && Math.abs(candidateY - effect.y) <= 64
            && recoveryItemQuantity(candidate, action.item_name) < beforeQuantity;
        };
        const itemUse = await submitItemUseWithAck(
          page,
          itemRender,
          recoveryCommand(itemRender, action.item_name),
          action.item_name,
          terminalItemEffect,
        );
        if (!itemUse.accepted) {
          throw new Error(
            `task item was rejected: ${action.task_id}/${action.item_name}/`
            + `${itemUse.outcome?.reason ?? ''}`,
          );
        }
        await clock.advance(100);
        logicalMs += 100;
        itemRender = itemUse.render;
        const deadline = Date.now() + 5_000;
        while (Date.now() < deadline
          && (itemRender.map_name !== effect.map
            || recoveryItemQuantity(itemRender, action.item_name) >= beforeQuantity)) {
          await clock.advanceClients(0);
          await page.waitForTimeout(20);
          itemRender = await readRender(page);
        }
        const confirmed = itemRender.player?.confirmed ?? [];
        const confirmedX = Number(confirmed[0]);
        const confirmedY = Number(confirmed[1]);
        if (itemRender.map_name !== effect.map
          || !Number.isFinite(confirmedX)
          || !Number.isFinite(confirmedY)
          || Math.abs(confirmedX - effect.x) > 64
          || Math.abs(confirmedY - effect.y) > 64) {
          throw new Error(
            `task item teleport drifted: ${action.item_name}/`
            + `${itemRender.map_name}/${JSON.stringify(confirmed)}`,
          );
        }
        const afterQuantity = recoveryItemQuantity(itemRender, action.item_name);
        if (afterQuantity >= beforeQuantity) {
          throw new Error(`task item was not consumed: ${action.item_name}`);
        }
        await recordControllerEvent({
          kind: 'main-story-task-item-used',
          taskId: action.task_id,
          item: action.item_name,
          itemScript: effect.item_script,
          sourceMap: beforeMap,
          destinationMap: itemRender.map_name,
          confirmed,
          beforeQuantity,
          afterQuantity,
          accepted: itemUse.accepted,
          outcome: itemUse.outcome,
        });
        // The source item moves only its selected actor. Keep the primary at
        // the authoritative destination while the teammate follows the
        // ordinary map-interaction route used by real players.
        await navigateControllerToMap(effect.map);
        continue;
      }
      if (action.kind === 'craft-item-objective') {
        if ((action.source?.ingredients?.length ?? 0) === 0
          || !Number.isInteger(action.source?.action)) {
          throw new Error(`craft objective has no audited recipe: ${action.task_id}/${action.target}`);
        }
        for (const ingredient of action.source.ingredients) {
          let ingredientRender = await readRender(page);
          const currentQuantity = recoveryItemQuantity(
            ingredientRender,
            ingredient.item_name,
          );
          if (currentQuantity < ingredient.required) {
            await combatStepForController({
              kind: 'acquire-item-objective',
              task_id: action.task_id,
              target: ingredient.item_name,
              source: ingredient.acquisition,
              objective: {
                kind: 'item',
                target: ingredient.item_name,
                progress: currentQuantity,
                required: ingredient.required,
                complete: false,
              },
            }, ingredientRender, controllerCombatOptions);
            ingredientRender = await readRender(page);
          }
          const acquiredQuantity = recoveryItemQuantity(
            ingredientRender,
            ingredient.item_name,
          );
          if (acquiredQuantity < ingredient.required) {
            throw new Error(
              `craft ingredient acquisition incomplete: ${action.task_id}/`
              + `${ingredient.item_name}/${acquiredQuantity}/${ingredient.required}`,
            );
          }
          await recordControllerEvent({
            kind: 'main-story-craft-ingredient-acquired',
            taskId: action.task_id,
            output: action.target,
            item: ingredient.item_name,
            quantity: acquiredQuantity,
            required: ingredient.required,
            acquisition: ingredient.acquisition,
          });
        }
        const beforeCraft = await readRender(page);
        const beforeBagOutput = recoveryItemQuantity(beforeCraft, action.target);
        const beforeOutput = craftWorkflowItemQuantity(beforeCraft, action.target);
        const beforeIngredients = Object.fromEntries(action.source.ingredients.map((ingredient) => [
          ingredient.item_name,
          craftWorkflowItemQuantity(beforeCraft, ingredient.item_name),
        ]));
        // Source crafting never consumes materials directly from the bag. A
        // player opens the right-dock inventory beside the left-dock life-skill
        // panel and moves each stack through Cursor into the original 4x8
        // material container. Exercise those typed MoveItem commands before
        // asking the reducer to open the recipe confirmation.
        await ui(page, 'primary', 'open:Inventory');
        await waitPageUiStateUntil(
          page,
          'inventory opened for crafting',
          30_000,
          (uiState) => uiState.open?.includes('Inventory'),
        );
        await ui(page, 'primary', 'open:LifeSkill');
        await waitPageUiStateUntil(
          page,
          'life-skill panel opened for crafting',
          30_000,
          (uiState) => uiState.open?.includes('Inventory')
            && uiState.open?.includes('LifeSkill'),
        );
        let stagedCraft = await readRender(page);
        for (const ingredient of action.source.ingredients) {
          while (containerItemQuantity(stagedCraft, 'craft', ingredient.item_name)
            < ingredient.required) {
            const bagSlot = findContainerItemSlot(
              stagedCraft,
              'bag',
              ingredient.item_name,
            );
            const craftSlot = firstEmptyContainerSlot(
              stagedCraft,
              'craft',
              CRAFT_SLOT_COUNT,
            );
            if (!bagSlot || !Number.isInteger(bagSlot.index) || craftSlot == null) {
              throw new Error(
                `cannot stage craft ingredient: ${ingredient.item_name}/`
                + `${bagSlot?.index ?? 'missing'}/${craftSlot ?? 'full'}`,
              );
            }
            const beforeStagedQuantity = containerItemQuantity(
              stagedCraft,
              'craft',
              ingredient.item_name,
            );
            await ui(page, 'primary', `slotclick:Bag:${bagSlot.index}`);
            const carried = await waitPageUiStateUntil(
              page,
              `carrying craft ingredient ${ingredient.item_name}`,
              30_000,
              (uiState) => uiState.carried?.source === `Bag:${bagSlot.index}`
                && uiState.carried?.name === ingredient.item_name,
            );
            await ui(page, 'primary', `slotclick:LifeSkill:${craftSlot}`);
            stagedCraft = await waitPageUntil(
              page,
              `${ingredient.item_name} staged in life-skill slot ${craftSlot}`,
              30_000,
              (candidate) => containerItemQuantity(
                candidate,
                'craft',
                ingredient.item_name,
              ) > beforeStagedQuantity,
            );
            await recordControllerEvent({
              kind: 'main-story-craft-ingredient-staged',
              taskId: action.task_id,
              item: ingredient.item_name,
              bagSlot: bagSlot.index,
              craftSlot,
              quantity: containerItemQuantity(stagedCraft, 'craft', ingredient.item_name),
              carried: carried.carried,
            });
          }
        }
        await ui(
          page,
          'primary',
          craftStartUiCommand(action.source.action, action.source.source_section),
        );
        const craftModal = await waitPageUiStateUntil(
          page,
          `craft confirmation for ${action.target}`,
          30_000,
          (uiState) => uiState.modal?.startsWith('Confirm:'),
        );
        await recordControllerEvent({
          kind: 'main-story-craft-confirmation-observed',
          taskId: action.task_id,
          item: action.target,
          modal: craftModal.modal,
        });
        // The original single-output Combine operation owns a source confirm
        // box. Submit its ModalConfirm event only after the typed modal state
        // exists; a back-to-back confirm can reach the reducer before the
        // immediate-mode modal has completed a frame and emit no C2sCraft at
        // all. `modal.confirm` is the rendered control id; `modalok` is the
        // parse_event command that drives that same typed event in this E2E.
        await ui(page, 'primary', 'modalok');
        await waitPageUiStateUntil(
          page,
          `craft confirmation closed for ${action.target}`,
          30_000,
          (uiState) => uiState.modal == null,
        );
        let crafted = await readRender(page);
        for (let elapsed = 0; elapsed <= 30_000; elapsed += 100) {
          if (craftWorkflowItemQuantity(crafted, action.target) > beforeOutput) break;
          const rejected = completedCraftFailure(
            crafted,
            action.source.action,
            action.source.source_section,
          );
          if (rejected) {
            throw new Error(
              `craft rejected: ${action.task_id}/${action.target}/${rejected.reason}`,
            );
          }
          if (elapsed === 30_000) {
            throw new Error(`craft output was not acknowledged: ${action.task_id}/${action.target}`);
          }
          await clock.advance(100);
          logicalMs += 100;
          crafted = await readRender(page);
        }
        const craftedOutput = craftWorkflowItemQuantity(crafted, action.target);
        for (const ingredient of action.source.ingredients) {
          const afterIngredient = craftWorkflowItemQuantity(crafted, ingredient.item_name);
          if (afterIngredient > beforeIngredients[ingredient.item_name] - ingredient.required) {
            throw new Error(
              `craft ingredient was not consumed: ${ingredient.item_name}/`
              + `${beforeIngredients[ingredient.item_name]}/${afterIngredient}`,
            );
          }
        }
        // Generic Combine writes its output into the life-skill container.
        // Move the produced task item back through Cursor into the first empty
        // bag slot so the ordinary item-objective and NPC hand-in paths see
        // exactly what a real player's inventory exposes.
        if (recoveryItemQuantity(crafted, action.target) <= beforeBagOutput) {
          const outputSlot = findContainerItemSlot(crafted, 'craft', action.target);
          const bagSlot = firstEmptyContainerSlot(crafted, 'bag', BAG_SLOT_COUNT);
          if (!outputSlot || !Number.isInteger(outputSlot.index) || bagSlot == null) {
            throw new Error(
              `cannot return crafted output to bag: ${action.target}/`
              + `${outputSlot?.index ?? 'missing'}/${bagSlot ?? 'full'}`,
            );
          }
          await ui(page, 'primary', `slotclick:LifeSkill:${outputSlot.index}`);
          const carried = await waitPageUiStateUntil(
            page,
            `carrying crafted output ${action.target}`,
            30_000,
            (uiState) => uiState.carried?.source === `LifeSkill:${outputSlot.index}`
              && uiState.carried?.name === action.target,
          );
          await ui(page, 'primary', `slotclick:Bag:${bagSlot}`);
          crafted = await waitPageUntil(
            page,
            `${action.target} returned to bag`,
            30_000,
            (candidate) => recoveryItemQuantity(candidate, action.target) > beforeBagOutput,
          );
          await recordControllerEvent({
            kind: 'main-story-crafted-output-returned-to-bag',
            taskId: action.task_id,
            item: action.target,
            craftSlot: outputSlot.index,
            bagSlot,
            carried: carried.carried,
          });
        }
        const afterOutput = recoveryItemQuantity(crafted, action.target);
        await recordControllerEvent({
          kind: 'main-story-item-crafted',
          taskId: action.task_id,
          item: action.target,
          operation: action.source.operation,
          action: action.source.action,
          sourceSection: action.source.source_section,
          sourceLine: action.source.source_line,
          beforeOutput,
          craftedOutput,
          afterOutput,
          beforeIngredients,
        });
        continue;
      }
      if (action.kind === 'combat-objective'
        || (action.kind === 'acquire-item-objective' && action.source?.kind === 'task-drop')) {
        await combatStepForController(action, render, controllerCombatOptions);
        continue;
      }
      if (action.kind === 'acquire-item-objective'
        && action.source?.kind === 'source-gather') {
        const objective = (render.tasks ?? [])
          .find((task) => task.title === action.task_id)
          ?.objectives?.find((candidate) => candidate.target === action.target);
        if (!objective || !Number.isFinite(objective.required)) {
          throw new Error(
            `source gathering objective disappeared: ${action.task_id}/${action.target}`,
          );
        }
        await gatherSourceItemForController({ ...action, required: objective.required });
        continue;
      }
      if (action.kind === 'spawn-scripted-task-drop') {
        if ((action.providers?.length ?? 0) !== 1) {
          throw new Error(
            `scripted task drop has no unique source provider: ${action.task_id}/${action.target}`,
          );
        }
        const provider = action.providers[0];
        await visitMainStoryProvider({
          catalogue,
          acquisitionGraph,
          persona,
          provider,
        });
        await clock.advance(100);
        logicalMs += 100;
        const spawnedRender = await readRender(page);
        const spawnedTargets = (spawnedRender.entities ?? []).filter((entity) =>
          entity.name === action.monster
            && Number(entity.hp) > 0
            && typeof entity.id === 'string'
            && entity.id.startsWith('entity/npc-spawn/source-script/'));
        await recordControllerEvent({
          kind: 'scripted-task-drop-spawn-observed',
          taskId: action.task_id,
          item: action.target,
          monster: action.monster,
          provider: provider.npc_name,
          trigger: provider.trigger,
          spawnEvidence: action.spawn_evidence,
          entities: spawnedTargets.map((entity) => ({
            id: entity.id,
            hp: entity.hp,
            hpMax: entity.hp_max,
            position: [entity.world_x, entity.world_y],
          })),
        });
        if (spawnedTargets.length === 0) {
          throw new Error(
            `source provider did not spawn task-drop monster: `
              + `${provider.npc_name}/${action.monster}`,
          );
        }
        continue;
      }
      if (action.kind === 'spawn-scripted-combat-objective') {
        const spawnItems = action.source?.spawn_items ?? [];
        if (spawnItems.length !== 1 || (spawnItems[0].spawns?.length ?? 0) === 0) {
          throw new Error(`scripted combat has no unique item spawn: ${action.task_id}/${action.target}`);
        }
        const spawnItem = spawnItems[0];
        const spawn = spawnItem.spawns.find((candidate) => candidate.monster === action.target);
        if (!spawn?.map) {
          throw new Error(`scripted combat has no audited map: ${action.task_id}/${action.target}`);
        }
        await navigateControllerToMap(spawn.map);
        let itemRender = await readRender(page);
        const beforeQuantity = recoveryItemQuantity(itemRender, spawnItem.item_name);
        if (beforeQuantity <= 0) {
          throw new Error(`scripted combat item is absent: ${spawnItem.item_name}`);
        }
        if (scriptedCombatItemPreparation(itemRender) === 'dismount') {
          // Source item use rejects a mounted actor. Use the same production
          // HUD dismount and authoritative confirmation as the combat path;
          // do not weaken the server's ordinary UseItem mounted guard.
          itemRender = await ensureDismountedForCombat(
            page,
            'primary',
            `${spawnItem.item_name}/${action.target}`,
          );
        }
        const wireFrameStart = websocketFrames.length;
        const itemUse = await submitItemUseWithAck(
          page,
          itemRender,
          recoveryCommand(itemRender, spawnItem.item_name),
          spawnItem.item_name,
        );
        if (!itemUse.accepted) {
          throw new Error(
            `scripted combat item was rejected: ${spawnItem.item_name}/${itemUse.outcome?.reason ?? ''}`,
          );
        }
        itemRender = itemUse.render;
        await recordControllerEvent({
          kind: 'scripted-combat-item-used',
          taskId: action.task_id,
          target: action.target,
          item: spawnItem.item_name,
          accepted: itemUse.accepted,
          outcome: itemUse.outcome,
          itemScript: spawnItem.item_script,
          spawn,
        });
        // The accepted ItemUse result and the client-script dialogue are two
        // ordered FlatBuffers frames.  Do not mistake the first frame for a
        // completed source item script: drain transport until either the
        // dialogue capability arrives or the whole script has committed.
        const dialogueDeadline = Date.now() + 5_000;
        while (Date.now() < dialogueDeadline
          && !itemRender.dialogue?.requires_response
          && recoveryItemQuantity(itemRender, spawnItem.item_name) >= beforeQuantity) {
          await clock.advanceClients(0);
          await page.waitForTimeout(20);
          itemRender = await readRender(page);
        }
        await recordControllerEvent({
          kind: 'scripted-combat-wire-observation',
          item: spawnItem.item_name,
          frames: websocketFrames.slice(wireFrameStart),
          itemQuantity: recoveryItemQuantity(itemRender, spawnItem.item_name),
          dialogue: itemRender.dialogue ?? null,
          ghostVisible: (itemRender.entities ?? []).some((entity) => entity.name === action.target),
        });
        if (itemRender.dialogue?.requires_response) {
          await respondToControllerDialogue({
            catalogue,
            acquisitionGraph,
            persona,
            provider: {
              npc_name: `item/${spawnItem.item_name}`,
              task_offers: [],
              task_progression_choices: [],
            },
          });
        }
        await clock.advance(100);
        logicalMs += 100;
        const afterUse = await settleItemUse(
          page,
          await readRender(page),
          spawnItem.item_name,
          beforeQuantity,
        );
        const afterQuantity = recoveryItemQuantity(afterUse, spawnItem.item_name);
        if (afterQuantity >= beforeQuantity) {
          throw new Error(`scripted combat item was not consumed: ${spawnItem.item_name}`);
        }
        await combatStepForController(action, afterUse, controllerCombatOptions);
        continue;
      }
      if (action.kind === 'spawn-dialogue-scripted-combat-objective') {
        const spawnDialogues = action.source?.spawn_dialogues ?? [];
        if (spawnDialogues.length !== 1) {
          throw new Error(
            `scripted combat has no unique dialogue spawn: ${action.task_id}/${action.target}`,
          );
        }
        const spawnDialogue = spawnDialogues[0];
        const productionPopulation = await readProductionPopulation();
        await navigateControllerToMap(spawnDialogue.map);
        const mapRender = await readRender(page);
        const providerRoute = nearestNeighborRoute(
          populationRoutePoints(
            productionPopulation,
            spawnDialogue.map,
            spawnDialogue.npc_name,
          ),
          {
            x: mapRender.camera?.player_x ?? 0,
            y: mapRender.camera?.player_y ?? 0,
          },
        );
        const providerPoint = selectUnrelocatedScriptedProviderPoint(
          providerRoute,
          relocatedScriptedProviderPoints,
          spawnDialogue.map,
          spawnDialogue.npc_name,
        );
        if (providerPoint == null) {
          throw new Error(
            `dialogue spawn provider has no unrelocated audited population route: `
            + `${spawnDialogue.map}/${spawnDialogue.npc_name}`,
          );
        }
        const providerPointKey = scriptedProviderRouteKey(
          spawnDialogue.map,
          spawnDialogue.npc_name,
          providerPoint,
        );
        await recordControllerEvent({
          kind: 'scripted-combat-dialogue-spawn-selected',
          taskId: action.task_id,
          target: action.target,
          provider: spawnDialogue.npc_name,
          map: spawnDialogue.map,
          providerPoint,
          providerPointKey,
          dialogueScript: spawnDialogue.dialogue_script,
          serverScript: spawnDialogue.server_script,
          taskGuards: spawnDialogue.task_guards,
          handoff: spawnDialogue.handoff,
          spawns: spawnDialogue.spawns,
          providerRelocations: spawnDialogue.provider_relocations,
          providerPopulations: spawnDialogue.provider_populations,
        });
        await visitMainStoryProvider({
          catalogue,
          acquisitionGraph,
          persona,
          provider: {
            npc_name: spawnDialogue.npc_name,
            map: spawnDialogue.map,
            x: providerPoint.x,
            y: providerPoint.y,
            spawn_id: providerPoint.targetId?.replace(/^entity\//, '') ?? null,
            task_offers: [],
            task_progression_choices: [],
          },
        });
        await clock.advance(100);
        logicalMs += 100;
        const spawnedRender = await readRender(page);
        const spawnedTargets = (spawnedRender.entities ?? []).filter((entity) =>
          entity.name === action.target
            && Number(entity.hp) > 0
            && typeof entity.id === 'string'
            && entity.id.startsWith('entity/npc-spawn/source-script/'));
        await recordControllerEvent({
          kind: 'scripted-combat-dialogue-spawn-observed',
          taskId: action.task_id,
          target: action.target,
          provider: spawnDialogue.npc_name,
          entities: spawnedTargets.map((entity) => ({
            id: entity.id,
            hp: entity.hp,
            hpMax: entity.hp_max,
            position: [entity.world_x, entity.world_y],
          })),
        });
        if (spawnedTargets.length === 0) {
          throw new Error(
            `dialogue spawn did not create ${action.target}: `
            + `${spawnDialogue.dialogue_script} -> ${spawnDialogue.server_script}`,
          );
        }
        relocatedScriptedProviderPoints.add(providerPointKey);
        continue;
      }
      if (action.kind === 'acquire-item-objective' && action.source?.kind === 'script-grant') {
        const definition = taskDefinition(catalogue, action.task_id);
        const observed = (render.tasks ?? []).find((task) => task.title === action.task_id);
        const sourceStep = (definition?.steps ?? []).find((entry) =>
          entry.index === observed?.step_index);
        const providers = sourceStep?.npc_candidates?.length > 0
          ? sourceStep.npc_candidates
          : providerCandidatesForTask(catalogue, action.task_id);
        let progressed = false;
        for (const provider of providers) {
          const before = taskStateFingerprint(await readRender(page), action.task_id);
          const visit = await visitMainStoryProvider({
            catalogue, acquisitionGraph, persona, provider,
            progressTaskId: action.task_id,
          });
          const after = taskStateFingerprint(await readRender(page), action.task_id);
          if (after !== before || visit.sourceProgressionSelected) {
            progressed = true;
            break;
          }
        }
        if (!progressed) {
          throw new Error(`source grant did not progress ${action.task_id}/${action.target}`);
        }
        continue;
      }
      if (action.kind === 'capture-item-objective') {
        const target = action.source.targets?.[0];
        await runCommand({
          command: 'capture-pet',
          name: action.target,
          required: (render.tasks ?? []).find((task) => task.title === action.task_id)
            ?.objectives?.find((objective) => objective.target === action.target)?.required ?? 1,
          skillId: action.source.skill_id,
          productionPopulation: { map: target.map, name: target.monster },
          maxTargetAttempts: 20,
          maxRouteAdvanceMs: 1_200_000,
          routeAdvanceMs: 1_000,
          maxWeakenMs: 300_000,
          weakenAdvanceMs: 500,
          maxCastAttempts: 30,
          castAdvanceMs: 1_000,
          recoveryItem: '红升散',
        });
        continue;
      }
      if (action.kind === 'navigate-to-turn-in'
        || action.kind === 'talk-objective') {
        const providers = action.providers?.length > 0
          ? action.providers
          : providerCandidatesForTask(catalogue, action.task_id)
            .filter((provider) => action.npc_candidates?.length > 0
              ? action.npc_candidates.includes(provider.npc_name)
              : true);
        let progressed = false;
        for (const provider of providers) {
          const before = taskStateFingerprint(await readRender(page), action.task_id);
          const visit = await visitMainStoryProvider({
            catalogue, acquisitionGraph, persona, provider,
            progressTaskId: action.task_id,
          });
          const after = taskStateFingerprint(await readRender(page), action.task_id);
          if (after !== before || visit.sourceProgressionSelected) {
            progressed = true;
            break;
          }
        }
        if (!progressed) {
          throw new Error(`none of the source NPCs advanced ${action.task_id}`);
        }
        continue;
      }
      if (action.kind === 'advance-controlled-clock') {
        const seconds = Number.parseInt(action.target, 10);
        if (!Number.isFinite(seconds) || seconds <= 0) {
          throw new Error(`invalid controlled-clock target: ${action.target}`);
        }
        await clock.advance(seconds * 1_000);
        logicalMs += seconds * 1_000;
        continue;
      }
      throw new Error(`main-story action is not executable yet: ${JSON.stringify(action)}`);
    }
    if (step.stopAfterActionLimit === true) {
      await recordControllerEvent({
        kind: 'main-story-controller-action-limit-reached',
        actionCount: step.maxActions ?? 256,
        targetTaskId,
      });
      await capture(`controller-action-limit-${step.maxActions ?? 256}`);
      return;
    }
    throw new Error(`main-story controller exceeded ${step.maxActions ?? 256} actions`);
  };

  let initial = null;
  let failure = null;
  try {
    await clock.pause();
    await setupPartnerTeam();
    initial = await capture('initial');
    await captureTimeline20msFrame('initial', 0, initial);
    failOnMissingRuntimeAsset();
    for (const [stepIndex, step] of scenario.steps.entries()) {
      const stepName = step.command ?? step.waitFor ?? step.capture ?? `advance-${step.advanceMs}ms`;
      console.log(`  ${scenario.id} step ${stepIndex + 1}/${scenario.steps.length}: ${stepName}`);
      if (step.command === 'run-main-story-controller') await runMainStoryController(step);
      else if (step.command) await runCommand(step);
      if (step.waitFor) await waitFor(step.waitFor, step.timeoutMs, step.optional, step.name);
      if (step.capture) await capture(step.capture);
      if (step.advanceMs) {
        await capture(`before-${step.advanceMs}ms`);
        const advanceEveryMs = step.advanceEveryMs ?? step.captureEveryMs;
        let sinceCaptureMs = 0;
        for (let elapsed = 0; elapsed < step.advanceMs; elapsed += advanceEveryMs) {
          const delta = Math.min(advanceEveryMs, step.advanceMs - elapsed);
          await clock.advance(delta);
          logicalMs += delta;
          sinceCaptureMs += delta;
          if (sinceCaptureMs >= step.captureEveryMs || elapsed + delta === step.advanceMs) {
            await capture(`t+${logicalMs}ms`);
            sinceCaptureMs = 0;
          }
        }
      }
      // A missing map/UI sprite cannot recover later in the scenario. Surface
      // it at the first typed checkpoint instead of spending many minutes on
      // navigation and combat only to fail the report at the end.
      failOnMissingRuntimeAsset();
      console.log(`  ${scenario.id} step ${stepIndex + 1}/${scenario.steps.length}: done`);
    }
  } catch (error) {
    failure = error instanceof Error ? error.message : String(error);
    await capture('failure').catch(() => {});
    await writeFile(resolve(outputDir, 'failure.json'), JSON.stringify({
      schema_version: 1,
      scenario: scenario.id,
      failure,
      logical_ms: logicalMs,
      captured_frames: frames.length,
    }, null, 2));
  } finally {
    await clock.resume().catch(() => {});
    if (partnerSession) await partnerSession.context.close().catch(() => {});
    await session.context.close().catch(() => {});
    if (partnerSession) await partnerSession.browser.close().catch(() => {});
    // connectOverCDP owns only this transport. Browser.close disconnects the
    // harness while keeping the headless E2E Chromium container running.
    await browser.close();
  }
  const final = frames.at(-1);
  const timeline20ms = timeline20msEnabled ? {
    enabled: true,
    sourceDurationMs: timeline20msSourceMs,
    frameCount: timeline20msFrameCount,
    exactFrameCount: timeline20msExactFrameCount,
    compressedFrameCount: timeline20msCompressedFrameCount,
    outputFrameMs: timelineSnapshotMs,
    exactStepMs: timelineSnapshotMs,
    navigationCompressionThresholdMs: timeline20msNavigationCaptureMs,
    framesDirectory: `${timelineDirectory}/frames`,
    samples: `${timelineDirectory}/samples.ndjson`,
    advances: `${timelineDirectory}/advances.ndjson`,
    gif: `${timelineDirectory}/main-story-${timelineSnapshotMs}ms.gif`,
    video: `${timelineDirectory}/main-story-${timelineSnapshotMs}ms.mp4`,
  } : null;
  const segmentOrigins = new Map();
  for (const frame of frames) {
    if (!segmentOrigins.has(frame.clockSegment)) {
      segmentOrigins.set(frame.clockSegment, {
        seconds: frame.timeline?.seconds,
        logicalMs: frame.logicalMs,
      });
    }
  }
  const taskAt = (label) => frames.find((frame) => frame.label === label)?.tasks
    .find((task) => task.title === expectedTaskId);
  const taskBeforeReconnect = taskAt('task-before-reconnect');
  const taskAfterReconnect = taskAt('task-after-reconnect');
  const actorBarFrame = (percent) => frames.find((frame) => frame.label === `actor-bars-${percent}`);
  const actorBarMatrix = [100, 50, 20].every((percent) => {
    const frame = actorBarFrame(percent);
    if (!frame?.player) return false;
    const boss = frame?.entities.find((entity) => entity.actor_class === 'boss');
    const monster = frame?.entities.find((entity) => entity.actor_class === 'monster');
    const expectedLife = (maximum) => Math.floor(maximum * percent / 100);
    return frame?.player?.life === expectedLife(frame.player.life_max)
      && boss?.hp === expectedLife(boss.hp_max)
      && monster?.hp === expectedLife(monster.hp_max);
  });
  const expectedEntitySprites = (scenario.expectedEntitySprites ?? []).every((expected) =>
    frames.some((frame) => frame.entities.some((entity) =>
      entity.name === expected.name
        && entity.kind === expected.kind
        && entity.rendered_as === 'sprite'
        && entity.has_sprite === true)));
  const frameAt = (label) => frames.find((frame) => frame.label === label);
  const expectedEntityCountsAtCaptures = (scenario.expectedEntityCountsAtCaptures ?? [])
    .every((expected) => {
      const frame = frameAt(expected.label);
      return frame != null && frame.entities.filter((entity) =>
        entity.name === expected.name
          && (expected.kind == null || entity.kind === expected.kind)).length === expected.count;
    });
  const itemQuantity = (frame, name) => [...(frame?.inventoryState?.bag ?? []), ...(frame?.inventoryState?.equip ?? [])]
    .filter((item) => item.name === name)
    .reduce((total, item) => total + (item.quantity ?? 0), 0);
  const rewardBefore = frameAt(scenario.turnInRewardBeforeCapture ?? 'ready-to-turn-in');
  const rewardAfter = frameAt(scenario.turnInRewardAfterCapture ?? 'task-completed');
  const rewardAfterReconnect = frameAt(
    scenario.duplicateRewardBaselineCapture ?? 'completed-after-reconnect',
  );
  const rewardAfterDuplicate = frameAt('duplicate-turn-in-attempt');
  const expectedReward = scenario.expectedTurnInReward;
  const rewardAtStageCap = expectedReward?.atStageCap != null
    && rewardBefore?.characterState?.level === expectedReward.atStageCap.level;
  const expectedObservableExp = rewardAtStageCap
    ? expectedReward.atStageCap.observableExp
    : (expectedReward?.observableExp ?? expectedReward?.exp);
  const rewardGrantedExactlyOnce = Boolean(expectedReward && rewardBefore && rewardAfter)
    && rewardAfter.characterState.gold - rewardBefore.characterState.gold === expectedReward.gold
    && rewardAfter.characterState.exp - rewardBefore.characterState.exp === expectedObservableExp
    && rewardAfter.characterState.numen - rewardBefore.characterState.numen === (expectedReward.numen ?? 0)
    && rewardAfter.characterState.fame - rewardBefore.characterState.fame === expectedReward.fame
    && expectedReward.items.every(({ name, quantity }) =>
      itemQuantity(rewardAfter, name) - itemQuantity(rewardBefore, name) === quantity);
  const costBefore = frameAt(scenario.turnInCostBeforeCapture ?? 'zhu-ni-drops-ready-to-return');
  const costAfter = frameAt(scenario.turnInCostAfterCapture ?? 'zhu-ni-items-and-gold-delivered');
  const expectedCost = scenario.expectedTurnInCost;
  const turnInCostExact = Boolean(expectedCost && costBefore && costAfter)
    && costBefore.characterState.gold - costAfter.characterState.gold === expectedCost.gold
    && expectedCost.items.every(({ name, quantity }) =>
      itemQuantity(costBefore, name) - itemQuantity(costAfter, name) === quantity);
  const itemConsumptionExact = (scenario.expectedItemConsumptions ?? []).every((expected) => {
    const before = frameAt(expected.beforeCapture);
    const after = frameAt(expected.afterCapture);
    return Boolean(before && after)
      && before.characterState.gold - after.characterState.gold === (expected.gold ?? 0)
      && expected.items.every(({ name, quantity }) =>
        itemQuantity(before, name) - itemQuantity(after, name) === quantity);
  });
  const rewardStateDeltaExact = (before, after, expected) => Boolean(before && after)
    && Object.entries(expected ?? {}).every(([field, value]) =>
      Number(after[field] ?? 0) - Number(before[field] ?? 0) === value);
  const expectedRewardDeltasExact = (scenario.expectedRewardDeltas ?? []).every((expected) => {
    const before = frameAt(expected.beforeCapture);
    const after = frameAt(expected.afterCapture);
    return (expected.primary == null || rewardStateDeltaExact(
      before?.characterState,
      after?.characterState,
      expected.primary,
    )) && (expected.partner == null || rewardStateDeltaExact(
      before?.partner?.characterState,
      after?.partner?.characterState,
      expected.partner,
    ));
  });
  const expectedItemLifecycle = scenario.expectedItemLifecycle;
  const itemLifecycleQuantities = expectedItemLifecycle == null
    ? []
    : frames.map((frame) => itemQuantity(frame, expectedItemLifecycle.name));
  const itemLifecycleExact = expectedItemLifecycle != null
    && itemLifecycleQuantities.length > 0
    && itemLifecycleQuantities[0] === expectedItemLifecycle.initial
    && Math.max(...itemLifecycleQuantities) === expectedItemLifecycle.peak
    && itemLifecycleQuantities.at(-1) === expectedItemLifecycle.final;
  const sameRewardState = (left, right) => Boolean(left && right)
    && JSON.stringify(left.characterState) === JSON.stringify(right.characterState)
    && JSON.stringify(left.inventoryState) === JSON.stringify(right.inventoryState);
  const expectedDialogueAtCaptures = (scenario.expectedDialogueAtCaptures ?? []).every((expected) => {
    const frame = frameAt(expected.label);
    return frame?.dialogue?.text?.includes(expected.text) === true;
  });
  const expectedChatAtCaptures = (scenario.expectedChatAtCaptures ?? []).every((expected) => {
    const frame = frameAt(expected.label);
    return (frame?.chat ?? []).some((line) => line.text?.includes(expected.text));
  });
  const dialogueFrame = frames.find((frame) => frame.dialogue != null && frame.player?.confirmed);
  const talkTarget = selectedNpc == null ? null : {
    x: selectedNpc.authoritative_world_x ?? selectedNpc.world_x,
    y: selectedNpc.authoritative_world_y ?? selectedNpc.world_y,
  };
  const talkConfirmed = dialogueFrame?.player?.confirmed == null ? null : {
    x: dialogueFrame.player.confirmed[0],
    y: dialogueFrame.player.confirmed[1],
  };
  const talkStart = initial?.player?.confirmed == null ? null : {
    x: initial.player.confirmed[0],
    y: initial.player.confirmed[1],
  };
  const talkRangeEvidence = talkTarget == null || talkConfirmed == null ? null : {
    frame: dialogueFrame.label,
    target: talkTarget,
    confirmed: talkConfirmed,
    dx: Math.abs(talkTarget.x - talkConfirmed.x),
    dy: Math.abs(talkTarget.y - talkConfirmed.y),
    start: talkStart,
    startDx: talkStart == null ? null : Math.abs(talkTarget.x - talkStart.x),
    startDy: talkStart == null ? null : Math.abs(talkTarget.y - talkStart.y),
  };
  if (talkRangeEvidence != null) {
    talkRangeEvidence.withinNpcTalkRange = talkRangeEvidence.dx < 200
      && talkRangeEvidence.dy < 100;
    talkRangeEvidence.outsideOldTalkRange = talkRangeEvidence.dx >= 64
      || talkRangeEvidence.dy >= 32;
  }
  const serverMotionFrames = frames.filter((frame) => frame.player?.server_motion != null);
  const serverMotionPositions = new Set(serverMotionFrames.map((frame) =>
    `${frame.player.predicted?.[0]?.toFixed(2)},${frame.player.predicted?.[1]?.toFixed(2)}`));
  const pausedSampleA = frameAt('paused-sample-a');
  const pausedSampleB = frameAt('paused-sample-b');
  const arrivedFrame = frameAt('motion-arrived');
  const expectedMilestoneInventory = scenario.expectedMilestoneInventory;
  const milestoneInventoryFrame = expectedMilestoneInventory == null
    ? null
    : frameAt(expectedMilestoneInventory.label);
  const lastManualWalk = commands.filter((entry) => entry.value?.startsWith('walk ')).at(-1);
  const motionBeforeManual = lastManualWalk == null ? null
    : [...serverMotionFrames].reverse().find((frame) => frame.logicalMs <= lastManualWalk.logicalMs);
  const manualOverrideMoved = Boolean(final && motionBeforeManual)
    && distance(
      { x: final.player.predicted[0], y: final.player.predicted[1] },
      { x: motionBeforeManual.player.predicted[0], y: motionBeforeManual.player.predicted[1] },
    ) > 1;
  const checks = {
    'moved-600': Boolean(final) && distance(
      { x: frames[0].camera.player_x, y: frames[0].camera.player_y },
      { x: final.camera.player_x, y: final.camera.player_y },
    ) >= 600,
    'movement-rendered': frames.some((frame) => frame.player?.moving === true),
    'server-motion-observed': serverMotionFrames.some((frame) =>
      frame.player.server_motion.source === 'assistant'
        && frame.player.server_motion.movement_id > 0),
    'server-motion-interpolated': serverMotionPositions.size >= 3,
    'server-motion-pause-stable': Boolean(pausedSampleA && pausedSampleB)
      && pausedSampleA.logicalMs === pausedSampleB.logicalMs
      && JSON.stringify(pausedSampleA.player.predicted) === JSON.stringify(pausedSampleB.player.predicted),
    'server-motion-arrived-exactly': Boolean(arrivedFrame)
      && arrivedFrame.player.server_motion == null
      && arrivedFrame.player.moving === false
      && arrivedFrame.player.prediction_gap <= 0.5,
    'server-motion-manual-override': Boolean(lastManualWalk)
      && final?.player?.server_motion == null
      && manualOverrideMoved,
    'assistant-window-visible': frames.some((frame) =>
      frame.openWindows.includes('Assistant')),
    'assistant-running': frames.some((frame) =>
      frame.uiState?.assistant?.running === true),
    'assistant-ticked': frames.some((frame) =>
      (frame.uiState?.assistant?.ticks ?? 0) > 0),
    'assistant-target-selected': frames.some((frame) =>
      typeof frame.uiState?.assistant?.target_id === 'string'
        && frame.uiState.assistant.target_id.length > 0),
    'assistant-test-character-ready': frames.some((frame) =>
      frame.characterState?.level === 90),
    'assistant-recorded-kill': frames.some((frame) =>
      (frame.uiState?.assistant?.kills ?? 0) > 0),
    'assistant-character-survived': (final?.player?.life ?? 0) > 0
      && final?.player?.action !== '死亡',
    'assistant-server-status-visible': frames.some((frame) =>
      frame.openWindows.includes('Assistant')
        && frame.assistantStatusUi?.synchronized === true),
    'assistant-server-configured-startable': frames.some((frame) =>
      frame.label === 'server-configured-stopped'
        && frame.assistantStatusUi?.synchronized === true
        && frame.assistantStatusUi?.can_start === true),
    'assistant-server-phase-visible': frames.some((frame) =>
      frame.assistantStatusUi?.running === true
        && frame.assistantStatusUi?.phase_label !== '已停止'),
    'assistant-server-target-resolved': frames.some((frame) =>
      frame.assistantStatusUi?.target_name === '七彩锦鸡'),
    'assistant-manual-override-visible': frames.some((frame) =>
      frame.assistantStatusUi?.phase === 'idle'
        && frame.assistantStatusUi?.stop_reason_label === '已由手动操作接管'),
    'assistant-config-loaded': frames.some((frame) =>
      frame.label === 'config-loaded'
        && frame.assistantConfigUi?.initialized === true
        && frame.assistantConfigUi?.dirty === false),
    'assistant-config-draft-is-local': frames.some((frame) => {
      if (frame.label !== 'config-draft') return false;
      const draftGather = frame.assistantConfigUi?.draft_activities?.find((item) => item.kind === 'gather');
      const savedGather = frame.assistantConfigUi?.saved_activities?.find((item) => item.kind === 'gather');
      return frame.assistantConfigUi?.dirty === true
        && draftGather?.enabled === true
        && savedGather?.enabled !== true;
    }),
    'assistant-config-server-acknowledged': frames.some((frame) => {
      if (frame.label !== 'config-saved') return false;
      const combat = frame.assistantConfigUi?.saved_activities?.find((item) => item.kind === 'combat');
      const gather = frame.assistantConfigUi?.saved_activities?.find((item) => item.kind === 'gather');
      return frame.assistantConfigUi?.dirty === false
        && frame.assistantConfigUi?.base_revision === frame.assistantConfigUi?.server_revision
        && gather?.enabled === true
        && combat?.include_exact_names?.includes('杭州城盗匪');
    }),
    'assistant-config-stale-conflict-visible': frames.some((frame) =>
      frame.label === 'config-conflict'
        && frame.assistantConfigUi?.conflict === true
        && frame.assistantConfigUi?.feedback?.includes('重新载入')),
    'assistant-config-reload-recovers': frames.some((frame) =>
      frame.label === 'config-reloaded'
        && frame.assistantConfigUi?.dirty === false
        && frame.assistantConfigUi?.conflict === false
        && frame.assistantConfigUi?.base_revision === frame.assistantConfigUi?.server_revision),
    'assistant-local-runtime-disabled': frames.every((frame) =>
      frame.uiState?.assistant?.running !== true),
    'vfx-rendered': frames.some((frame) => frame.vfxActive > 0),
    'dialogue-rendered': frames.some((frame) => frame.dialogue != null),
    'expected-dialogues-at-captures': expectedDialogueAtCaptures,
    'expected-chat-at-captures': expectedChatAtCaptures,
    'npc-talk-range-200x100': talkRangeEvidence?.withinNpcTalkRange === true,
    'talk-stopped-outside-old-range': talkRangeEvidence?.outsideOldTalkRange === true,
    'boss-visible': Boolean(selectedBoss),
    'monster-visible': Boolean(selectedMonster),
    'actor-bar-matrix': actorBarMatrix,
    'actor-preview-visible': final?.entities.some((entity) =>
      entity.id === 'entity/npc-spawn/debug-preview/actor'
        && entity.name === scenario.previewName) === true,
    'actor-preview-sprite': final?.entities.some((entity) =>
      entity.id === 'entity/npc-spawn/debug-preview/actor'
        && entity.name === scenario.previewName && entity.rendered_as === 'sprite') === true,
    'expected-entity-sprites': expectedEntitySprites,
    'expected-entity-counts-at-captures': expectedEntityCountsAtCaptures,
    'expected-controller-events': Array.isArray(scenario.expectedControllerEventKinds)
      && scenario.expectedControllerEventKinds.every((kind) =>
        controllerEvents.some((event) => event.kind === kind)),
    'task-visible-or-changed': Boolean(final) && (final.tasks.length > 0
      || JSON.stringify(final.tasks) !== JSON.stringify(initial?.tasks ?? [])),
    'expected-task-visible': Boolean(final && expectedTaskId)
      && final.tasks.some((task) => task.title === expectedTaskId),
    'task-absent-initially': Boolean(expectedTaskId)
      && !(initial?.tasks ?? []).some((task) => task.title === expectedTaskId),
    'expected-objective-visible': Boolean(expectedTaskId && scenario.expectedObjective)
      && frames.some((frame) => frame.tasks.some((task) => task.title === expectedTaskId
        && task.objectives.some((objective) =>
          objective.kind === scenario.expectedObjective.kind
          && objective.target === scenario.expectedObjective.target
          && objective.required === scenario.expectedObjective.required))),
    'expected-objectives-visible': Boolean(expectedTaskId && scenario.expectedObjectives)
      && frames.some((frame) => frame.tasks.some((task) => task.title === expectedTaskId
        && scenario.expectedObjectives.every((expected) => task.objectives.some((objective) =>
          objective.kind === expected.kind
          && objective.target === expected.target
          && objective.required === expected.required)))),
    'expected-completed-tasks': Array.isArray(scenario.expectedCompletedTaskIds)
      && scenario.expectedCompletedTaskIds.every((taskId) =>
        final?.tasks.some((task) => task.title === taskId && task.status === '已完成')),
    'expected-active-tasks': Array.isArray(scenario.expectedActiveTaskIds)
      && scenario.expectedActiveTaskIds.every((taskId) =>
        final?.tasks.some((task) => task.title === taskId && task.status === '进行中')),
    'expected-milestone-inventory': expectedMilestoneInventory != null
      && milestoneInventoryFrame != null
      && expectedMilestoneInventory.items.every((expected) =>
        recoveryItemQuantity(milestoneInventoryFrame, expected.name)
          >= (expected.quantity ?? 1)),
    'expected-final-inventory': Array.isArray(scenario.expectedFinalInventory)
      && scenario.expectedFinalInventory.every((expected) =>
        recoveryItemQuantity(final, expected.name) >= (expected.quantity ?? 1)),
    'expected-final-absent-items': Array.isArray(scenario.expectedFinalAbsentItems)
      && scenario.expectedFinalAbsentItems.every((name) =>
        recoveryItemQuantity(final, name) === 0),
    'expected-map-visible': typeof scenario.expectedMapName === 'string'
      && frames.some((frame) => frame.mapName === scenario.expectedMapName
        && frame.map?.ready === true && (frame.map?.cells_drawn ?? 0) > 0),
    'two-player-team': frames.some((frame) =>
      frame.partner?.team?.members?.length === 2
        && frame.partner.team.members.some((member) => member.name === frame.player?.name)
        && frame.partner.team.members.some((member) =>
          member.name === frame.partner?.player?.name)),
    'expected-objective-progress': Boolean(expectedTaskId && scenario.expectedObjectiveProgress)
      && objectiveReached(
        frames,
        expectedTaskId,
        scenario.expectedObjectiveProgress,
        scenario.objectiveReachedCapture,
      ),
    'objective-reached-required': Boolean(expectedTaskId && scenario.expectedObjective)
      && objectiveReached(frames, expectedTaskId, {
        kind: scenario.expectedObjective.kind,
        target: scenario.expectedObjective.target,
        progress: scenario.expectedObjective.required,
      }, scenario.objectiveReachedCapture),
    'all-objectives-reached-required': Boolean(expectedTaskId && scenario.expectedObjectives)
      && scenario.expectedObjectives.every((expected) => objectiveReached(
        frames,
        expectedTaskId,
        { ...expected, progress: expected.required },
        scenario.objectiveReachedCapture,
      )),
    'task-completed': rewardAfter?.tasks.some((task) =>
      task.title === expectedTaskId && task.status === '已完成') === true,
    'turn-in-reward-exact': rewardGrantedExactlyOnce,
    'turn-in-cost-exact': turnInCostExact,
    'item-consumptions-exact': itemConsumptionExact,
    'expected-reward-deltas': expectedRewardDeltasExact,
    'item-lifecycle-exact': itemLifecycleExact,
    'completed-state-persists-after-reconnect': rewardAfterReconnect?.tasks.some((task) =>
      task.title === expectedTaskId && task.status === '已完成') === true
      && sameRewardState(rewardAfter, rewardAfterReconnect),
    'duplicate-turn-in-no-reward': sameRewardState(rewardAfterReconnect, rewardAfterDuplicate),
    'task-persists-after-reconnect': Boolean(taskBeforeReconnect && taskAfterReconnect)
      && JSON.stringify(taskBeforeReconnect) === JSON.stringify(taskAfterReconnect),
    'task-cleared-after-reconnect': taskBeforeReconnect == null
      && taskAfterReconnect == null
      && sameRewardState(rewardAfter, rewardAfterReconnect),
    'typed-command-only': commands
      .filter((entry) => entry.channel !== 'browser-lifecycle')
      .every((entry) => ['window.xlqy_cmd', 'window.xlqy_ui'].includes(entry.channel)),
    'clock-exact': frames.every((frame) => {
      const origin = segmentOrigins.get(frame.clockSegment);
      return typeof origin?.seconds === 'number'
        && frame.timeline?.paused === true
        && Math.abs(
          (frame.timeline.seconds - origin.seconds) * 1000
          - (frame.logicalMs - origin.logicalMs),
        ) < 1;
    }),
  };
  const assertions = scenario.assertions.map((name) => ({ name, passed: checks[name] === true }));
  const uniqueErrors = [...new Set(errors)];
  const expectedNavigationErrors = uniqueErrors.filter((error) =>
    isExpectedMountFallbackPathError(error, controllerEvents));
  const unexpectedErrors = uniqueErrors.filter((error) =>
    !isExpectedMountFallbackPathError(error, controllerEvents));
  return {
    id: scenario.id,
    arc: scenario.arc ?? '未分类',
    title: scenario.title,
    url: session.url,
    selectedNpc,
    talkRangeEvidence,
    expectedTaskId,
    commands,
    controllerEvents,
    frames,
    timeline20ms,
    // Test-report JSON is allowed by the repository boundary rule. Preserve
    // every gameplay packet while dropping heartbeat-only batches so a failed
    // command can be diagnosed even when its normal controller event was not
    // reached.
    websocketFrames: websocketFrames.filter(({ flatbufferTypes }) =>
      flatbufferTypes.some((type) => type !== 63)),
    websocketSentFrames,
    assertions,
    failure,
    errors: unexpectedErrors,
    expectedNavigationErrors,
    wireEvents: consoleLines.filter(({ text }) => text.includes('[fbs]')),
    passed: failure == null
      && assertions.every((assertion) => assertion.passed)
      && unexpectedErrors.length === 0,
  };
}
