import {
  afkOutcomeReached,
  assertAfkOutcome,
  assertAfkPrerequisites,
  assertAfkRunHealthy,
  assertAfkStopped,
  createAfkObservations,
  observeAfkState,
} from './assertions.mjs';
import {
  diffAfkState,
  serializeAfkDelta,
  serializeAfkState,
  snapshotAfkState,
} from './state.mjs';

function validateDriver(driver) {
  for (const method of ['readRender', 'configureAssistant', 'startAssistant', 'stopAssistant', 'advance']) {
    if (typeof driver?.[method] !== 'function') throw new Error(`AFK driver is missing ${method}()`);
  }
}

export async function runAfkScenario({ scenario, driver }) {
  validateDriver(driver);
  const checkpoints = [];
  const capture = async (id, state) => {
    const evidence = typeof driver.checkpoint === 'function'
      ? await driver.checkpoint(id, state)
      : null;
    checkpoints.push({ id, state: serializeAfkState(state), evidence });
  };

  // Arrange
  const baseline = snapshotAfkState(await driver.readRender());
  assertAfkPrerequisites(scenario, baseline);
  await driver.configureAssistant(scenario.assistant);
  await capture('00-arranged', baseline);

  const observations = createAfkObservations();
  observeAfkState(observations, baseline);
  let finalState = baseline;
  let started = false;
  let simulatedMilliseconds = 0;
  try {
    // Act
    await driver.startAssistant();
    started = true;
    while (simulatedMilliseconds < scenario.run.maximumSimulatedMilliseconds) {
      await driver.advance(scenario.run.stepMilliseconds);
      simulatedMilliseconds += scenario.run.stepMilliseconds;
      finalState = snapshotAfkState(await driver.readRender());
      observeAfkState(observations, finalState);
      assertAfkRunHealthy(finalState);
      if (afkOutcomeReached(scenario, baseline, finalState)) break;
    }

    // Assert
    const delta = diffAfkState(baseline, finalState);
    assertAfkOutcome(scenario, baseline, finalState, observations, delta);
    await capture('01-outcome', finalState);
    await driver.stopAssistant();
    started = false;
    const stoppedState = snapshotAfkState(await driver.readRender());
    assertAfkStopped(stoppedState);
    await capture('02-stopped', stoppedState);
    let reconnectedState = null;
    if (scenario.run.reconnectAfterStop) {
      if (typeof driver.reconnect !== 'function') {
        throw new Error('AFK driver is missing reconnect() for reconnectAfterStop scenario');
      }
      await driver.reconnect();
      reconnectedState = snapshotAfkState(await driver.readRender());
      assertAfkPrerequisites(scenario, reconnectedState);
      assertAfkStopped(reconnectedState);
      await capture('03-reconnected', reconnectedState);
    }
    return {
      scenarioId: scenario.id,
      simulatedMilliseconds,
      baseline: serializeAfkState(baseline),
      final: serializeAfkState(finalState),
      stopped: serializeAfkState(stoppedState),
      reconnected: reconnectedState ? serializeAfkState(reconnectedState) : null,
      delta: serializeAfkDelta(delta),
      observations: {
        targetNames: [...observations.targetNames].sort(),
        assistantMotion: observations.assistantMotion,
        initialPosition: observations.initialPosition,
        finalPosition: observations.finalPosition,
        presentedSkillIds: [...observations.presentedSkillIds].sort(),
        releasedSkillIds: [...observations.releasedSkillIds].sort(),
        maximumKills: observations.maximumKills,
      },
      checkpoints,
    };
  } finally {
    if (started) await driver.stopAssistant();
  }
}
