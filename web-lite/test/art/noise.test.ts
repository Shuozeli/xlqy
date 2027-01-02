import { describe, expect, it } from 'vitest';
import { fbm, fnv1a, fnv1aPair, fnvLow, fnvMod, frameOf, hash2, Rng, seedOf, stemOf, unit, value } from '../../src/art/noise';

// Expected values printed by the Rust client's `noise.rs` / `meta::fnv1a`
// (compiled verbatim with rustc -O).
const FNV: [string, bigint, number][] = [
  ['', 0xcbf29ce484222325n, 2],
  ['a', 0xaf63dc4c8601ec8cn, 1],
  ['abc123', 0x62cca2412f0aff65n, 2],
  ['pet9', 0xdfbdc20dd70aa9a5n, 3],
  ['tiles/七星洞/0085_f000.png', 0x435c26b2202f5161n, 2],
  ['img/树木/侧柏/001', 0xa5a5fef2d2c63f4cn, 3],
];

describe('fnv1a', () => {
  it('matches the Rust hash for ASCII and CJK paths', () => {
    // Arrange
    const inputs = FNV.map(([text]) => text);

    // Act
    const hashes = inputs.map((text) => fnv1a(text));

    // Assert
    expect(hashes).toEqual(FNV.map(([, hash]) => hash));
  });

  it('agrees across the pair, low-word and modulo forms', () => {
    // Arrange
    const text = 'tiles/七星洞/0085_f000.png';

    // Act
    const pair = fnv1aPair(text);
    const low = fnvLow(text);
    const mods = [5, 6, 7].map((m) => fnvMod(text, m));

    // Assert
    const big = fnv1a(text);
    expect((BigInt(pair.hi) << 32n) | BigInt(pair.lo)).toBe(big);
    expect(low).toBe(Number(big & 0xffffffffn));
    expect(mods).toEqual([5n, 6n, 7n].map((m) => Number(big % m)));
  });

  it('hashes supplementary-plane characters as 4-byte UTF-8', () => {
    // Arrange
    const text = 'a😀b';

    // Act
    const hash = fnv1a(text);

    // Assert
    let ref = 0xcbf29ce484222325n;
    for (const byte of new TextEncoder().encode(text)) {
      ref = ((ref ^ BigInt(byte)) * 0x100000001b3n) & 0xffffffffffffffffn;
    }
    expect(hash).toBe(ref);
  });
});

describe('hash2 and unit', () => {
  it('match the Rust values bit for bit', () => {
    // Arrange
    const cases: [number, number, number, number][] = [
      [0, 0, 0, 0],
      [1, 2, 3, 1356373216],
      [-5, 7, 11, 1081093520],
      [123456, -98765, 0x9e3779b9, 1375176208],
    ];

    // Act
    const hashes = cases.map(([x, y, s]) => hash2(x, y, s));

    // Assert
    expect(hashes).toEqual(cases.map((c) => c[3]));
    expect(unit(1356373216)).toBeCloseTo(0.315805197, 8);
  });
});

describe('value and fbm', () => {
  it('match the Rust noise within f32 precision', () => {
    // Arrange
    const cases: [number, number, number, number, number, number][] = [
      [0.3, 0.7, 11, 4, 0.421192616, 0.385099977],
      [3.9, 1.2, 23, 0, 0.787560523, 0.785286486],
      [-0.4, 2.5, 37, 8, 0.5294801, 0.590799689],
      [5.25, 0.125, 11, 4, 0.219914466, 0.304790497],
    ];

    // Act
    const out = cases.map(([x, y, s, p]) => [value(x, y, s, p), fbm(x, y, s, p)]);

    // Assert
    out.forEach(([v, f], i) => {
      expect(v).toBeCloseTo(cases[i][4], 5);
      expect(f).toBeCloseTo(cases[i][5], 5);
    });
  });

  it('wraps with the period so tile edges meet', () => {
    // Arrange
    const y = 1.37;

    // Act
    const left = fbm(0, y, 11, 4);
    const right = fbm(4, y, 11, 4);

    // Assert
    expect(left).toBeCloseTo(right, 12);
  });
});

describe('Rng', () => {
  it('replays the Rust stream for a text seed and an integer seed', () => {
    // Arrange
    const a = Rng.ofText('abc123');
    const b = new Rng(42);

    // Act
    const fromText = Array.from({ length: 5 }, () => a.next());
    const fromInt = Array.from({ length: 3 }, () => b.next());

    // Assert
    [0.9645172, 0.87476665, 0.77748024, 0.815164, 0.593114].forEach((v, i) => expect(fromText[i]).toBeCloseTo(v, 6));
    [0.037017822, 0.86194193, 0.36361033].forEach((v, i) => expect(fromInt[i]).toBeCloseTo(v, 6));
  });

  it('folds the 64-bit hash into its seed like Rust', () => {
    // Arrange
    const big = fnv1a('abc123');

    // Act
    const seed = seedOf('abc123');

    // Assert
    expect(seed).toBe(Number((big ^ (big >> 32n)) & 0xffffffffn));
  });
});

describe('path helpers', () => {
  it('split the frame suffix off package names', () => {
    // Arrange
    const path = 'tiles/太湖/0012_f007.png';

    // Act
    const parts = [frameOf(path), stemOf(path), frameOf('img/x/y.png')];

    // Assert
    expect(parts).toEqual([7, 'tiles/太湖/0012', 0]);
  });
});
