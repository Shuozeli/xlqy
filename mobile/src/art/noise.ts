// Deterministic hashing and noise: the only source of variation in the
// procedural art. Bit-exact ports of the Rust client's `noise.rs` and
// `meta::fnv1a` (integer parts exact; floats are f64 instead of f32).

/** FNV-1a 64 of the UTF-8 bytes of `text`, as two 32-bit halves. */
export interface Hash64 {
  hi: number;
  lo: number;
}

const PRIME_LO = 0x1b3; // 0x100000001b3 = 2^40 + 0x1b3
const TWO32 = 4294967296;

let fnvHi = 0;
let fnvLo = 0;

function fnvByte(byte: number): void {
  const lo = (fnvLo ^ byte) >>> 0;
  const t = lo * PRIME_LO;
  const carry = Math.floor(t / TWO32);
  fnvLo = t >>> 0;
  fnvHi = (fnvHi * PRIME_LO + carry + ((lo << 8) >>> 0)) >>> 0;
}

/** Hash `text` into the module scratch pair (no allocation). */
function fnvRun(text: string): void {
  fnvHi = 0xcbf29ce4;
  fnvLo = 0x84222325;
  for (let i = 0; i < text.length; i++) {
    let c = text.charCodeAt(i);
    if (c >= 0xd800 && c < 0xdc00 && i + 1 < text.length) {
      const d = text.charCodeAt(i + 1);
      if (d >= 0xdc00 && d < 0xe000) {
        c = 0x10000 + ((c - 0xd800) << 10) + (d - 0xdc00);
        i++;
      }
    } else if (c >= 0xd800 && c < 0xe000) {
      c = 0xfffd; // lone surrogate: what TextEncoder (and Rust's lossy UTF-8) emit
    }
    if (c < 0x80) {
      fnvByte(c);
    } else if (c < 0x800) {
      fnvByte(0xc0 | (c >> 6));
      fnvByte(0x80 | (c & 0x3f));
    } else if (c < 0x10000) {
      fnvByte(0xe0 | (c >> 12));
      fnvByte(0x80 | ((c >> 6) & 0x3f));
      fnvByte(0x80 | (c & 0x3f));
    } else {
      fnvByte(0xf0 | (c >> 18));
      fnvByte(0x80 | ((c >> 12) & 0x3f));
      fnvByte(0x80 | ((c >> 6) & 0x3f));
      fnvByte(0x80 | (c & 0x3f));
    }
  }
}

export function fnv1aPair(text: string): Hash64 {
  fnvRun(text);
  return { hi: fnvHi, lo: fnvLo };
}

/** FNV-1a 64 as a bigint (matches Rust `meta::fnv1a`). */
export function fnv1a(text: string): bigint {
  fnvRun(text);
  return (BigInt(fnvHi) << 32n) | BigInt(fnvLo);
}

/** Low 32 bits of FNV-1a 64: the key of the phone art tables. */
export function fnvLow(text: string): number {
  fnvRun(text);
  return fnvLo;
}

/** `fnv1a(text) % m` for a small modulus `m` (< 2^20), without bigint. */
export function fnvMod(text: string, m: number): number {
  fnvRun(text);
  return (((fnvHi % m) * (TWO32 % m)) % m + (fnvLo % m)) % m;
}

/** The 32-bit `Rng` seed Rust derives from `Rng::new(fnv1a(text))`. */
export function seedOf(text: string): number {
  fnvRun(text);
  return (fnvLo ^ fnvHi) >>> 0;
}

/** A path without its `_fNNN.png` frame suffix (one seed per animation). */
export function stemOf(path: string): string {
  const at = path.lastIndexOf('_f');
  return at < 0 ? path : path.slice(0, at);
}

/** The animation frame number in a `..._fNNN.png` name (0 when absent). */
export function frameOf(path: string): number {
  const at = path.lastIndexOf('_f');
  if (at < 0 || !path.endsWith('.png')) return 0;
  const digits = path.slice(at + 2, path.length - 4);
  return /^\d{1,9}$/.test(digits) ? Number(digits) : 0;
}

/** A well-mixed 32-bit hash of two integers and a seed. */
export function hash2(x: number, y: number, seed: number): number {
  let h = (seed ^ Math.imul(x | 0, 0x27d4eb2d) ^ Math.imul(y | 0, 0x165667b1)) >>> 0;
  h ^= h >>> 15;
  h = Math.imul(h, 0x85ebca6b) >>> 0;
  h ^= h >>> 13;
  h = Math.imul(h, 0xc2b2ae35) >>> 0;
  return (h ^ (h >>> 16)) >>> 0;
}

/** Uniform 0..1 from a hash. */
export function unit(h: number): number {
  return (h >>> 8) / 16777216;
}

/** A stream of uniform values for one seed (`Rng::new(seed)` in Rust). */
export class Rng {
  private state: number;

  /** `seed` is the folded 32-bit seed: `seedOf(text)` or a small integer. */
  constructor(seed: number) {
    this.state = (seed | 1) >>> 0;
  }

  static ofText(text: string): Rng {
    return new Rng(seedOf(text));
  }

  next(): number {
    this.state = hash2(this.state | 0, 0x5bd1, 0x9e3779b9);
    return unit(this.state);
  }

  range(lo: number, hi: number): number {
    return lo + (hi - lo) * this.next();
  }
}

function smooth(t: number): number {
  return t * t * (3 - 2 * t);
}

function wrap(a: number, p: number): number {
  return ((a % p) + p) % p;
}

/**
 * Value noise in 0..1, smooth across integer lattice cells. `period` (> 0)
 * wraps the lattice so a tile's edges meet its neighbours.
 */
export function value(x: number, y: number, seed: number, period: number): number {
  const fx0 = Math.floor(x);
  const fy0 = Math.floor(y);
  const fx = smooth(x - fx0);
  const fy = smooth(y - fy0);
  let x0 = fx0 | 0;
  let y0 = fy0 | 0;
  let x1 = x0 + 1;
  let y1 = y0 + 1;
  if (period > 0) {
    x0 = wrap(x0, period);
    y0 = wrap(y0, period);
    x1 = wrap(x1, period);
    y1 = wrap(y1, period);
  }
  const a = unit(hash2(x0, y0, seed));
  const b = unit(hash2(x1, y0, seed));
  const c = unit(hash2(x0, y1, seed));
  const d = unit(hash2(x1, y1, seed));
  const top = a + (b - a) * fx;
  const bottom = c + (d - c) * fx;
  return top + (bottom - top) * fy;
}

/** Four octaves of `value`, normalised to 0..1. */
export function fbm(x: number, y: number, seed: number, period: number): number {
  let sum = 0;
  let amp = 0.5;
  let freq = 1;
  let norm = 0;
  for (let octave = 0; octave < 4; octave++) {
    const p = period > 0 ? period * freq : 0;
    sum += amp * value(x * freq, y * freq, (seed + octave * 131) >>> 0, p);
    norm += amp;
    amp *= 0.5;
    freq *= 2;
  }
  return sum / norm;
}
