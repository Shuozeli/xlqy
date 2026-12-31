"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { describeCards, preferFastCard } = require("./graphics_card");

function commandLine(...given) {
  const switches = new Set(given);
  return { switches, hasSwitch: (name) => switches.has(name), appendSwitch: (name) => switches.add(name) };
}

test("Windows asks for the fast graphics card", () => {
  // Arrange
  const line = commandLine();

  // Act
  const asked = preferFastCard(line, "win32");

  // Assert
  assert.equal(asked, true);
  assert.deepEqual([...line.switches], ["force_high_performance_gpu"]);
});

test("other systems keep their own choice", () => {
  // Arrange
  const line = commandLine();

  // Act
  const asked = [preferFastCard(line, "darwin"), preferFastCard(line, "linux")];

  // Assert
  assert.deepEqual(asked, [false, false]);
  assert.equal(line.switches.size, 0);
});

test("a player who asked for the slow card gets it", () => {
  // Arrange
  const line = commandLine("force_low_power_gpu");

  // Act
  const asked = preferFastCard(line, "win32");

  // Assert
  assert.equal(asked, false);
  assert.deepEqual([...line.switches], ["force_low_power_gpu"]);
});

test("the log line names every card", () => {
  // Arrange
  const info = {
    gpuDevice: [
      { vendorId: 0x8086, deviceId: 0x9bc4 },
      { vendorId: 0x10de, deviceId: 0x2520 },
    ],
  };

  // Act
  const line = describeCards(info);

  // Assert
  assert.equal(line, "Intel 0x8086:0x9bc4, NVIDIA 0x10de:0x2520");
});

test("a computer without a known card is described too", () => {
  // Arrange
  const answers = [undefined, {}, { gpuDevice: [] }];

  // Act
  const lines = answers.map(describeCards);

  // Assert
  assert.deepEqual(lines, ["none found", "none found", "none found"]);
});
