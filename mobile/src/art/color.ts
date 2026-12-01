// Straight-alpha RGBA colours in 0..1 (the Rust `Rgba`), plus CSS output.

export type Rgba = readonly [number, number, number, number];
export type Rgb8 = readonly [number, number, number];

export function rgb(r: number, g: number, b: number): Rgba {
  return [r / 255, g / 255, b / 255, 1];
}

export function rgb8(color: Rgb8): Rgba {
  return [color[0] / 255, color[1] / 255, color[2] / 255, 1];
}

/** Hue in turns, saturation and value 0..1. */
export function hsv(h: number, s: number, v: number): Rgba {
  const hh = (((h % 1) + 1) % 1) * 6;
  const c = v * s;
  const x = c * (1 - Math.abs((hh % 2) - 1));
  const m = v - c;
  switch (Math.floor(hh)) {
    case 0:
      return [c + m, x + m, m, 1];
    case 1:
      return [x + m, c + m, m, 1];
    case 2:
      return [m, c + m, x + m, 1];
    case 3:
      return [m, x + m, c + m, 1];
    case 4:
      return [x + m, m, c + m, 1];
    default:
      return [c + m, m, x + m, 1];
  }
}

export function alpha(c: Rgba, a: number): Rgba {
  return [c[0], c[1], c[2], c[3] * a];
}

export function mix(c: Rgba, o: Rgba, t: number): Rgba {
  const k = t < 0 ? 0 : t > 1 ? 1 : t;
  return [
    c[0] + (o[0] - c[0]) * k,
    c[1] + (o[1] - c[1]) * k,
    c[2] + (o[2] - c[2]) * k,
    c[3] + (o[3] - c[3]) * k,
  ];
}

/** Multiply brightness (k > 1 lightens toward white). */
export function shade(c: Rgba, k: number): Rgba {
  if (k <= 1) return [c[0] * k, c[1] * k, c[2] * k, c[3]];
  return mix(c, [1, 1, 1, c[3]], Math.min(k - 1, 1));
}

function byte(v: number): number {
  return Math.floor((v < 0 ? 0 : v > 1 ? 1 : v) * 255 + 0.5);
}

/** 0..255 channels (alpha too), rounded like the Rust canvas. */
export function bytes(c: Rgba): [number, number, number, number] {
  return [byte(c[0]), byte(c[1]), byte(c[2]), byte(c[3])];
}

/** A CSS `rgba()` string for Canvas2D fill/stroke styles. */
export function css(c: Rgba): string {
  const a = c[3] < 0 ? 0 : c[3] > 1 ? 1 : c[3];
  return `rgba(${byte(c[0])},${byte(c[1])},${byte(c[2])},${Math.round(a * 1000) / 1000})`;
}
