// Small shared tools of the pixel world: noise and palettes.

export type Rgb = readonly [number, number, number];
export const hex = (s: string): Rgb => [parseInt(s.slice(0, 2), 16), parseInt(s.slice(2, 4), 16), parseInt(s.slice(4, 6), 16)];
/** dark … light */
export const ramp = (s: string): Rgb[] => s.split(' ').map(hex);

export function hash(x: number, y: number, s = 0): number {
  let h = Math.imul(x | 0, 374761393) + Math.imul(y | 0, 668265263) + Math.imul(s, 69069);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

/** Smooth blotches, 0..1. */
export function cloud(x: number, y: number, size: number, s: number): number {
  const gx = Math.floor(x / size), gy = Math.floor(y / size);
  const fx = x / size - gx, fy = y / size - gy;
  const u = fx * fx * (3 - 2 * fx), v = fy * fy * (3 - 2 * fy);
  const a = hash(gx, gy, s), b = hash(gx + 1, gy, s), c = hash(gx, gy + 1, s), d = hash(gx + 1, gy + 1, s);
  return (a + (b - a) * u) * (1 - v) + (c + (d - c) * u) * v;
}

const luma = (c: Rgb): number => c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;

const known = new Map<number, Rgb[]>();
/** Five shades around a measured colour, brighter and cleaner than it, in the sheets' warm-light, violet-dark manner. */
export function shades(c: Rgb): Rgb[] {
  // Near colours share one palette.
  const q = c.map((v) => Math.round(v / 12) * 12) as unknown as Rgb;
  const key = (q[0] << 16) | (q[1] << 8) | q[2];
  const old = known.get(key);
  if (old) return old;
  const l = Math.max(12, luma(q)), wanted = 62 + l * 0.72;
  const clean = q.map((v) => l + (v - l) * 1.3) as unknown as Rgb;
  const made = [0.42, 0.72, 0.92, 1.08, 1.27].map((k, i) => clean.map((v, axis) => {
    const base = Math.max(0, v) * (wanted / l) * k;
    const tint = i === 0 ? [30, 16, 34][axis] * 0.35 : i === 4 ? [16, 12, 0][axis] : 0;
    return Math.max(0, Math.min(255, Math.round(base + tint)));
  }) as unknown as Rgb);
  known.set(key, made);
  return made;
}

const far = (a: Rgb, b: Rgb): number => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]);
/**
 * Calms a map: colours that nearly agree become one, the commoner one.
 * Measured pieces of one cave differ a little each, which reads as patchwork.
 */
export function settle(colours: Iterable<Rgb>, limit: number): (c: Rgb) => Rgb {
  const count = new Map<string, { c: Rgb; n: number }>();
  for (const c of colours) {
    const e = count.get(String(c));
    if (e) e.n++;
    else count.set(String(c), { c, n: 1 });
  }
  const kept: Rgb[] = [];
  for (const { c } of [...count.values()].sort((a, b) => b.n - a.n)) if (!kept.some((k) => far(k, c) < limit)) kept.push(c);
  return (c) => kept.reduce((best, k) => (far(k, c) < far(best, c) ? k : best), kept[0] ?? c);
}
