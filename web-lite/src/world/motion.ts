// Display positions: the facade jumps an actor to each new server position;
// the screen glides there at run speed so movement reads as walking, and the
// glide decides the walk pose and facing.

/** Source running speed is ~ 4 cells (128x64) per second; glide a bit faster. */
const GLIDE_PX_PER_MS = 0.36;
/** Farther than this is a teleport (portal, revive): snap. */
const SNAP_DISTANCE = 600;

export interface Glide {
  x: number;
  y: number;
  moving: boolean;
  /** Source facing 0..7 while moving. */
  heading: number;
}

export function step(glide: Glide | undefined, targetX: number, targetY: number, dtMs: number): Glide {
  if (!glide) return { x: targetX, y: targetY, moving: false, heading: -1 };
  const dx = targetX - glide.x;
  const dy = targetY - glide.y;
  const distance = Math.hypot(dx, dy);
  if (distance > SNAP_DISTANCE) return { x: targetX, y: targetY, moving: false, heading: glide.heading };
  const reach = GLIDE_PX_PER_MS * Math.max(0, Math.min(dtMs, 100));
  if (distance <= reach || distance < 0.5) return { x: targetX, y: targetY, moving: false, heading: glide.heading };
  const k = reach / distance;
  return { x: glide.x + dx * k, y: glide.y + dy * k, moving: true, heading: headingOf(dx, dy) };
}

/** Source eight-way code for a screen vector (0 = down, 2 = left, 4 = up, 6 = right). */
export function headingOf(dx: number, dy: number): number {
  const angle = Math.atan2(-dx, dy); // 0 at +y (down), positive toward -x (left)
  const sector = Math.round(angle / (Math.PI / 4));
  return ((sector % 8) + 8) % 8;
}
