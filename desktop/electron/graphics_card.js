// Which graphics card the game window draws with.
//
// Windows laptops with two cards (one inside the processor, one fast) give a
// program the slow one unless it asks. Chromium's `force_high_performance_gpu`
// switch (spelled with underscores: it is one of its driver workarounds) puts
// its whole graphics process on the fast one. Chromium ignores it on a computer
// with one card. A player whose fast card misbehaves can start the game with
// `--force_low_power_gpu`.
"use strict";

const FAST = "force_high_performance_gpu";
const SLOW = "force_low_power_gpu";

/** Ask for the fast card. Only works before Electron's `ready` event. */
function preferFastCard(commandLine, platform) {
  if (platform !== "win32" || commandLine.hasSwitch(SLOW) || commandLine.hasSwitch(FAST)) return false;
  commandLine.appendSwitch(FAST);
  return true;
}

const VENDORS = { 0x10de: "NVIDIA", 0x1002: "AMD", 0x8086: "Intel", 0x106b: "Apple", 0x1414: "Microsoft" };
const hex = (number) => `0x${Number(number || 0).toString(16).padStart(4, "0")}`;

/** `app.getGPUInfo("basic")` as one log line: every card, not which one draws (Electron does not say). */
function describeCards(info) {
  const cards = (info && info.gpuDevice) || [];
  if (cards.length === 0) return "none found";
  return cards
    .map((card) => `${VENDORS[card.vendorId] || "vendor"} ${hex(card.vendorId)}:${hex(card.deviceId)}`)
    .join(", ");
}

module.exports = { FAST, SLOW, describeCards, preferFastCard };
