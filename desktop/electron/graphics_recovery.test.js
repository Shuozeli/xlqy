"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const {
  CALM_MS,
  GraphicsRecovery,
  applyDrawingLevel,
  argumentsFor,
  drawingLevel,
} = require("./graphics_recovery");

const NO_CONTEXT = "[gpu] no context";
const LOST = "[gpu] context lost";

function commandLine(value = "") {
  const switches = new Map(value ? [["xlqy-graphics", value]] : []);
  return {
    switches,
    getSwitchValue: (name) => switches.get(name) || "",
    appendSwitch: (name, given) => switches.set(name, given),
  };
}

/** A recovery whose waits end at once; `steps` lists what it did. */
function recovery(value, { platform = "win32" } = {}) {
  const steps = [];
  const clock = { now: 0 };
  const unit = new GraphicsRecovery({
    level: drawingLevel(commandLine(value), platform),
    reload: () => steps.push("reload"),
    restart: (name) => steps.push(`restart ${name}`),
    giveUp: (cause) => steps.push(cause === "graphics" ? "give up" : `give up: ${cause}`),
    now: () => clock.now,
    wait: (action, delay) => {
      clock.now += delay;
      action();
    },
  });
  return { unit, steps, clock };
}

function trouble(unit, times, line = NO_CONTEXT) {
  for (let count = 0; count < times; count += 1) unit.observe(line);
}

test("a page without a context is loaded again twice, then the program starts with a plain window", () => {
  // Arrange
  const { unit, steps } = recovery("");

  // Act
  trouble(unit, 3);

  // Assert
  assert.deepEqual(steps, ["reload", "reload", "restart plain"]);
});

test("a program that is ending does nothing more", () => {
  // Arrange
  const { unit, steps } = recovery("");

  // Act
  trouble(unit, 50, LOST);

  // Assert
  assert.deepEqual(steps, ["reload", "reload", "restart plain"]);
});

test("every way to draw is tried once and the last one ends with the message", () => {
  // Arrange
  const levels = ["plain", "software"];

  // Act
  const steps = levels.map((name) => {
    const { unit, steps: taken } = recovery(name);
    trouble(unit, 50);
    return taken;
  });

  // Assert
  assert.deepEqual(steps, [
    ["reload", "restart software"],
    ["reload", "give up"],
  ]);
});

test("systems without the plain window go straight to drawing without the card", () => {
  // Arrange
  const { unit, steps } = recovery("", { platform: "darwin" });

  // Act
  trouble(unit, 3);

  // Assert
  assert.deepEqual(steps, ["reload", "reload", "restart software"]);
});

test("one broken page counts once however often it complains", () => {
  // Arrange
  const steps = [];
  const unit = new GraphicsRecovery({
    level: drawingLevel(commandLine(), "win32"),
    reload: () => steps.push("reload"),
    restart: () => steps.push("restart"),
    giveUp: () => steps.push("give up"),
    wait: () => {}, // still waiting for the reload
  });

  // Act
  unit.observe(NO_CONTEXT);
  unit.observe(LOST);
  unit.observe(LOST);

  // Assert
  assert.equal(unit.reloads, 1);
  assert.deepEqual(steps, []);
});

test("trouble after a long calm gets all its reloads again", () => {
  // Arrange
  const { unit, steps, clock } = recovery("");
  trouble(unit, 2, LOST);

  // Act
  clock.now += CALM_MS;
  trouble(unit, 2, LOST);

  // Assert
  assert.deepEqual(steps, ["reload", "reload", "reload", "reload"]);
});

test("other lines, also a chat line that quotes one, change nothing", () => {
  // Arrange
  const { unit, steps } = recovery("");

  // Act
  for (const line of [`[chat] ${LOST}`, `${LOST}!`, "[gpu] card: ANGLE (AMD)", "constructor", ""]) unit.observe(line);

  // Assert
  assert.deepEqual(steps, []);
});

const DRAWING_STOPPED =
  "%cERROR%c /cargo/registry/src/bevy_render-0.19.1/src/error_handler.rs:79%c Quitting the application due to DeviceLost RenderError color: red; background: #444";

test("a card without memory left counts like a lost context", () => {
  // Arrange
  const { unit, steps } = recovery("");

  // Act
  trouble(unit, 3, DRAWING_STOPPED);

  // Assert
  assert.deepEqual(steps, ["reload", "reload", "restart plain"]);
});

test("a page whose process ended is loaded again, one that closed is not", () => {
  // Arrange
  const { unit, steps } = recovery("");

  // Act
  for (const reason of ["clean-exit", "crashed", "oom", "killed"]) unit.pageGone(reason);

  // Assert
  assert.deepEqual(steps, ["reload", "reload", "give up: page"]);
});

test("a chat line that quotes the end of the drawing changes nothing", () => {
  // Arrange
  const { unit, steps } = recovery("");

  // Act
  for (const line of [`[chat] ${DRAWING_STOPPED}`, "Quitting the application due to DeviceLost RenderError"]) {
    unit.observe(line);
  }

  // Assert
  assert.deepEqual(steps, []);
});

test("the way to draw becomes Chromium's switches; the usual one and an unknown name add none", () => {
  // Arrange
  const lines = ["", "plain", "software", "nonsense"].map((name) => commandLine(name));

  // Act
  for (const line of lines) applyDrawingLevel(line, drawingLevel(line, "win32"));

  // Assert
  assert.deepEqual(
    lines.map((line) => [...line.switches.keys()].filter((name) => name !== "xlqy-graphics")),
    [[], ["disable-gpu-compositing"], ["disable-gpu"], []],
  );
});

test("a new start keeps the other arguments and names one way to draw", () => {
  // Arrange
  const args = ["--xlqy-content=C:\\game", "--xlqy-graphics=plain", "--online"];

  // Act
  const next = [argumentsFor(args, "software"), argumentsFor(args, "normal")];

  // Assert
  assert.deepEqual(next, [
    ["--xlqy-content=C:\\game", "--online", "--xlqy-graphics=software"],
    ["--xlqy-content=C:\\game", "--online"],
  ]);
});
