// Persist, restore, clamp, and widen Electron main window bounds safely.
//
// Pure Node (no Electron dependency) so every clamping and widening edge case
// runs directly under `node --test`.
"use strict";

const fs = require("node:fs");
const path = require("node:path");

const DEFAULT_WIDTH = 1024;
const DEFAULT_HEIGHT = 768;
const MIN_WINDOW_WIDTH = 800;
const MIN_WINDOW_HEIGHT = 600;
const MIN_SIDE_CHAT_SPARE = 200;
const TARGET_SIDE_CHAT_WIDTH = 320;

function validWorkArea(display) {
  const area = display && (display.workArea || display.bounds);
  if (!area || typeof area !== "object") return null;
  const x = Number(area.x);
  const y = Number(area.y);
  const width = Number(area.width);
  const height = Number(area.height);
  if (![x, y, width, height].every(Number.isFinite) || width <= 0 || height <= 0) return null;
  return { x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height) };
}

function intersectionArea(a, b) {
  const left = Math.max(a.x, b.x);
  const top = Math.max(a.y, b.y);
  const right = Math.min(a.x + a.width, b.x + b.width);
  const bottom = Math.min(a.y + a.height, b.y + b.height);
  if (right <= left || bottom <= top) return 0;
  return (right - left) * (bottom - top);
}

function pickWorkArea(saved, displays) {
  const areas = (Array.isArray(displays) ? displays : []).map(validWorkArea).filter(Boolean);
  if (areas.length === 0) return null;
  if (saved && Number.isFinite(saved.x) && Number.isFinite(saved.y)) {
    const rect = { x: saved.x, y: saved.y, width: saved.width, height: saved.height };
    const cx = rect.x + rect.width / 2;
    const cy = rect.y + rect.height / 2;
    const containing = areas.find((a) => cx >= a.x && cx < a.x + a.width && cy >= a.y && cy < a.y + a.height);
    if (containing) return containing;
    let best = areas[0];
    let bestArea = intersectionArea(rect, best);
    for (let i = 1; i < areas.length; i += 1) {
      const overlap = intersectionArea(rect, areas[i]);
      if (overlap > bestArea) {
        best = areas[i];
        bestArea = overlap;
      }
    }
    if (bestArea > 0) return best;
  }
  return areas[0];
}

/**
 * Validate and clamp saved bounds into a visible display workArea so the
 * window can never open off-screen or smaller than its minimum usable size.
 */
function clampBounds(saved, displays = []) {
  if (!saved || typeof saved !== "object") {
    return { restored: false, width: DEFAULT_WIDTH, height: DEFAULT_HEIGHT, maximized: false };
  }
  const rawW = Number(saved.width);
  const rawH = Number(saved.height);
  if (!Number.isFinite(rawW) || !Number.isFinite(rawH) || rawW <= 0 || rawH <= 0) {
    return { restored: false, width: DEFAULT_WIDTH, height: DEFAULT_HEIGHT, maximized: false };
  }

  let width = Math.max(MIN_WINDOW_WIDTH, Math.round(rawW));
  let height = Math.max(MIN_WINDOW_HEIGHT, Math.round(rawH));
  const rawX = saved.x == null ? NaN : Number(saved.x);
  const rawY = saved.y == null ? NaN : Number(saved.y);
  const hasPos = Number.isFinite(rawX) && Number.isFinite(rawY);
  const area = pickWorkArea(hasPos ? { x: rawX, y: rawY, width, height } : null, displays);

  if (area) {
    const minW = Math.min(MIN_WINDOW_WIDTH, area.width);
    const minH = Math.min(MIN_WINDOW_HEIGHT, area.height);
    width = Math.max(minW, Math.min(width, area.width));
    height = Math.max(minH, Math.min(height, area.height));
    const maxX = area.x + Math.max(0, area.width - width);
    const maxY = area.y + Math.max(0, area.height - height);
    const x = hasPos ? Math.min(Math.max(Math.round(rawX), area.x), maxX) : Math.round(area.x + (area.width - width) / 2);
    const y = hasPos ? Math.min(Math.max(Math.round(rawY), area.y), maxY) : Math.round(area.y + (area.height - height) / 2);
    return { restored: true, x, y, width, height, maximized: Boolean(saved.maximized) };
  }

  const out = { restored: true, width, height, maximized: Boolean(saved.maximized) };
  if (hasPos) {
    out.x = Math.round(rawX);
    out.y = Math.round(rawY);
  }
  return out;
}

function loadWindowBounds(filePath, displays = [], fsImpl = fs) {
  if (!filePath) return clampBounds(null, displays);
  try {
    const parsed = JSON.parse(fsImpl.readFileSync(filePath, "utf8"));
    return clampBounds(parsed, displays);
  } catch {
    return clampBounds(null, displays);
  }
}

function saveWindowBounds(filePath, bounds, fsImpl = fs) {
  if (!filePath || !bounds || typeof bounds !== "object") return false;
  const width = Math.round(Number(bounds.width));
  const height = Math.round(Number(bounds.height));
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return false;
  const payload = { width, height, maximized: Boolean(bounds.maximized) };
  if (Number.isFinite(Number(bounds.x)) && Number.isFinite(Number(bounds.y))) {
    payload.x = Math.round(Number(bounds.x));
    payload.y = Math.round(Number(bounds.y));
  }
  try {
    fsImpl.mkdirSync(path.dirname(filePath), { recursive: true });
    const tmp = `${filePath}.${process.pid}.tmp`;
    fsImpl.writeFileSync(tmp, `${JSON.stringify(payload)}\n`, "utf8");
    fsImpl.renameSync(tmp, filePath);
    return true;
  } catch {
    try {
      fsImpl.writeFileSync(filePath, `${JSON.stringify(payload)}\n`, "utf8");
      return true;
    } catch {
      return false;
    }
  }
}

/**
 * Compute widened outer window bounds so the 4:3 game viewport has at least
 * `minSpareWidth` (targeting `targetPanelWidth`) for the external chat panel
 * while staying strictly inside `workArea`.
 */
function widenBoundsForSideChat({
  contentSize,
  bounds,
  workArea,
  minSpareWidth = MIN_SIDE_CHAT_SPARE,
  targetPanelWidth = TARGET_SIDE_CHAT_WIDTH,
}) {
  const cw = Math.max(1, Math.round(Number(contentSize.width) || DEFAULT_WIDTH));
  const ch = Math.max(1, Math.round(Number(contentSize.height) || DEFAULT_HEIGHT));
  const bw = Math.max(cw, Math.round(Number(bounds.width) || cw));
  const bh = Math.max(ch, Math.round(Number(bounds.height) || ch));
  const bx = Math.round(Number(bounds.x) || 0);
  const by = Math.round(Number(bounds.y) || 0);
  const chromeW = Math.max(0, bw - cw);
  const chromeH = Math.max(0, bh - ch);

  const gameWidth = Math.floor((ch * 4) / 3);
  const spareWidth = cw - gameWidth;
  const area = validWorkArea({ workArea }) || { x: bx, y: by, width: gameWidth + targetPanelWidth + chromeW, height: bh };
  const maxContentW = Math.max(320, area.width - chromeW);
  const desiredContentW = gameWidth + targetPanelWidth;
  // The menu can still widen an already visible but constrained panel.
  // Never shorten an existing game view just to reach the preferred width.
  if (spareWidth >= minSpareWidth && cw >= Math.min(desiredContentW, maxContentW)) {
    return { widened: false, bounds: { x: bx, y: by, width: bw, height: bh } };
  }

  let nextContentW;
  let nextContentH = ch;
  if (gameWidth + minSpareWidth <= maxContentW) {
    nextContentW = Math.min(desiredContentW, maxContentW);
  } else {
    nextContentW = maxContentW;
    const maxGameW = Math.max(800, maxContentW - minSpareWidth);
    nextContentH = Math.max(MIN_WINDOW_HEIGHT, Math.min(ch, Math.floor((maxGameW * 3) / 4)));
  }

  const nextW = Math.min(area.width, nextContentW + chromeW);
  const nextH = Math.min(area.height, nextContentH + chromeH);
  const maxX = area.x + Math.max(0, area.width - nextW);
  const maxY = area.y + Math.max(0, area.height - nextH);
  const nextX = Math.min(Math.max(bx, area.x), maxX);
  const nextY = Math.min(Math.max(by, area.y), maxY);
  return {
    widened: true,
    bounds: { x: Math.round(nextX), y: Math.round(nextY), width: Math.round(nextW), height: Math.round(nextH) },
  };
}

module.exports = {
  DEFAULT_HEIGHT,
  DEFAULT_WIDTH,
  MIN_SIDE_CHAT_SPARE,
  MIN_WINDOW_HEIGHT,
  MIN_WINDOW_WIDTH,
  TARGET_SIDE_CHAT_WIDTH,
  clampBounds,
  loadWindowBounds,
  saveWindowBounds,
  widenBoundsForSideChat,
};
