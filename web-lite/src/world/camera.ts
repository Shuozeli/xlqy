// World <-> screen mapping. Portrait phones show 720 world px of height
// (inside the server's ±512x±384 entity coverage around the hero, so every
// visible actor is in the snapshot); landscape shows the source 600.

export const PORTRAIT_WORLD_HEIGHT = 720;
export const LANDSCAPE_WORLD_HEIGHT = 600;
/** Source half-view width; landscape never shows more than 800 world px. */
const MAX_HALF_WIDTH = 400;

export interface Camera {
  /** World point at the screen centre. */
  cx: number;
  cy: number;
  /** CSS px per world px. */
  scale: number;
  /** Half the visible world extent. */
  halfW: number;
  halfH: number;
  width: number;
  height: number;
}

export function makeCamera(width: number, height: number, focusX: number, focusY: number, worldW: number, worldH: number): Camera {
  const portrait = height >= width;
  const viewH = portrait ? PORTRAIT_WORLD_HEIGHT : LANDSCAPE_WORLD_HEIGHT;
  let scale = height / viewH;
  if (!portrait && width / scale > 2 * MAX_HALF_WIDTH) scale = width / (2 * MAX_HALF_WIDTH);
  const halfW = width / scale / 2;
  const halfH = height / scale / 2;
  return {
    cx: clampAxis(focusX, halfW, worldW),
    cy: clampAxis(focusY, halfH, worldH),
    scale,
    halfW,
    halfH,
    width,
    height,
  };
}

/** Keep the view inside the map when the map is larger than the view. */
function clampAxis(focus: number, half: number, size: number): number {
  if (!(size > 0) || size <= 2 * half) return size > 0 ? size / 2 : focus;
  return Math.min(Math.max(focus, half), size - half);
}

export function toScreen(camera: Camera, x: number, y: number): [number, number] {
  return [(x - camera.cx) * camera.scale + camera.width / 2, (y - camera.cy) * camera.scale + camera.height / 2];
}

export function toWorld(camera: Camera, sx: number, sy: number): [number, number] {
  return [(sx - camera.width / 2) / camera.scale + camera.cx, (sy - camera.height / 2) / camera.scale + camera.cy];
}

/** Whether a world rect touches the view (with a margin in world px). */
export function inView(camera: Camera, x1: number, y1: number, x2: number, y2: number, margin = 0): boolean {
  return x2 >= camera.cx - camera.halfW - margin && x1 <= camera.cx + camera.halfW + margin
    && y2 >= camera.cy - camera.halfH - margin && y1 <= camera.cy + camera.halfH + margin;
}

/** A camera whose art pixels (`unit` CSS px, `worldPerPx` world px) stay on one grid while it moves. */
export function pixelCamera(width: number, height: number, unit: number, worldPerPx: number, focusX: number, focusY: number, worldW: number, worldH: number): Camera {
  const scale = unit / worldPerPx;
  const halfW = width / scale / 2;
  const halfH = height / scale / 2;
  const snap = (v: number) => Math.round(v / worldPerPx) * worldPerPx;
  return { cx: snap(clampAxis(focusX, halfW, worldW)), cy: snap(clampAxis(focusY, halfH, worldH)), scale, halfW, halfH, width, height };
}
