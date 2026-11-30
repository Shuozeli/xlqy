import { renderedFrames } from './browser.mjs';

export function createClock(page, serverBase) {
  const clientPages = [page];
  const readClientSeconds = (targetPage) => targetPage.evaluate(() => {
    try {
      return JSON.parse(window.xlqy_render?.() ?? 'null')?.timeline?.seconds ?? null;
    } catch {
      return null;
    }
  });
  const waitForClientPausedState = async (targetPage, paused) => {
    await targetPage.waitForFunction(
      (expected) => {
        try {
          return JSON.parse(window.xlqy_render?.() ?? 'null')?.timeline?.paused === expected;
        } catch {
          return false;
        }
      },
      paused,
      { polling: 10, timeout: 5_000 },
    );
  };
  const waitForClientSeconds = async (targetPage, expectedSeconds) => {
    await targetPage.waitForFunction(
      (expected) => {
        try {
          const actual = JSON.parse(window.xlqy_render?.() ?? 'null')?.timeline?.seconds;
          return Number.isFinite(actual) && Math.abs(actual - expected) < 0.0005;
        } catch {
          return false;
        }
      },
      expectedSeconds,
      { polling: 10, timeout: 5_000 },
    );
  };
  const serverCommand = async (command, milliseconds = 0) => {
    const suffix = command === 'advance'
      ? `/advance/${milliseconds}`
      : command === 'set-unix-ms'
        ? `/set-unix-ms/${milliseconds}`
        : `/${command}`;
    for (let attempt = 1; attempt <= 4; attempt += 1) {
      try {
        const response = await fetch(`${serverBase}/debug/simulation${suffix}`, {
          method: 'POST',
          signal: AbortSignal.timeout(15_000),
        });
        if (!response.ok) throw new Error(`server clock ${command} failed: ${response.status}`);
        return;
      } catch (error) {
        const timedOut = error?.name === 'TimeoutError' || error?.name === 'AbortError';
        if (!timedOut || attempt === 4) throw error;
        // Source dialogue may still be committing the FlatBuffer state that
        // prompted this clock request. Let both paused clients consume queued
        // frames before retrying the same idempotent debug-clock operation.
        await Promise.all(clientPages.map((targetPage) =>
          clientCommand(targetPage, 'advance', 0)));
        await Promise.all(clientPages.map((targetPage) => renderedFrames(targetPage)));
      }
    }
  };
  const clientCommand = (targetPage, command, milliseconds = 0) => targetPage.evaluate(
    ({ command: name, milliseconds: delta }) => window.xlqy_time(name, delta),
    { command, milliseconds },
  );
  const drainClients = async () => {
    await Promise.all(clientPages.map((targetPage) =>
      clientCommand(targetPage, 'advance', 0)));
    await Promise.all(clientPages.map((targetPage) => renderedFrames(targetPage)));
  };
  const control = async (command, milliseconds = 0) => {
    // Source dialogue can atomically spawn several actors and enqueue their
    // initial FlatBuffer state while the server still owns the world lock.
    // Let every paused browser consume that state before the next debug-clock
    // request tries to acquire the same lock.
    await drainClients();
    const beforeSeconds = command === 'advance' && milliseconds > 0
      ? await Promise.all(clientPages.map((targetPage) => readClientSeconds(targetPage)))
      : null;
    await serverCommand(command, milliseconds);
    await Promise.all(clientPages.map((targetPage) =>
      clientCommand(targetPage, command, milliseconds)));
    await Promise.all(clientPages.map((targetPage) => renderedFrames(targetPage)));
    // requestAnimationFrame may remain suppressed for the lifetime of a
    // Playwright Page, including across reloads. A frame wait is therefore a
    // settling hint, not proof that Bevy consumed the queued clock command.
    // Confirm pause/resume through the typed render projection before taking
    // evidence or issuing an advance that requires the paused state.
    if (command === 'pause' || command === 'resume') {
      await Promise.all(clientPages.map((targetPage) =>
        waitForClientPausedState(targetPage, command === 'pause')));
    }
    if (beforeSeconds) {
      await Promise.all(clientPages.map((targetPage, index) => {
        const before = beforeSeconds[index];
        if (!Number.isFinite(before)) {
          throw new Error('client timeline was unavailable before advance');
        }
        return waitForClientSeconds(targetPage, before + milliseconds / 1000);
      }));
    }
  };
  return {
    addClient: (targetPage) => {
      if (!clientPages.includes(targetPage)) clientPages.push(targetPage);
    },
    pause: () => control('pause'),
    pauseClient: async () => {
      await clientCommand(page, 'pause');
      await renderedFrames(page);
      await waitForClientPausedState(page, true);
    },
    resume: () => control('resume'),
    advance: (milliseconds) => control('advance', milliseconds),
    setUnixMs: async (unixMs) => {
      await drainClients();
      await serverCommand('set-unix-ms', unixMs);
    },
    // Drain the paused Bevy clients without touching authoritative server
    // time. This is required while awaiting a command acknowledgement: a
    // stream of debug-clock HTTP requests can contend with the source-script
    // transaction that is trying to accept the command itself.
    advanceClients: async (milliseconds = 0) => {
      if (milliseconds === 0) {
        await drainClients();
        return;
      }
      const beforeSeconds = await Promise.all(clientPages.map((targetPage) =>
        readClientSeconds(targetPage)));
      await Promise.all(clientPages.map((targetPage) =>
        clientCommand(targetPage, 'advance', milliseconds)));
      await Promise.all(clientPages.map((targetPage) => renderedFrames(targetPage)));
      await Promise.all(clientPages.map((targetPage, index) => {
        const before = beforeSeconds[index];
        if (!Number.isFinite(before)) {
          throw new Error('client timeline was unavailable before client-only advance');
        }
        return waitForClientSeconds(targetPage, before + milliseconds / 1000);
      }));
    },
  };
}
