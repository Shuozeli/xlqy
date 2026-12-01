import { existsSync, readdirSync, statSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, test } from 'vitest';
import { coverage, describedPart, materialOf, paintObject } from '../../src/art/material';

describe('scene materials', () => {
  test('folder names pick the material, never the map name', () => {
    // Arrange
    const cases: [string, string][] = [
      ['img/华东/杭州城/民居/001_f000.png', 'building'],
      ['img/华东/杭州城/城墙/002_f000.png', 'wall'],
      ['img/华东/杭州城/护城河/003_f000.png', 'water'],
      ['img/华东/杭州城/砖地/001/路面右斜_f000.png', 'paving'],
      ['img/华东/杭州城/桥/001_f000.png', 'wood'],
      ['img/华东/天台山/树木/001_f000.png', 'tree'],
      ['img/树木/侧柏/001_f000.png', 'tree'],
      ['img/动画/灯笼/003_f001.png', 'light'],
      ['img/华中/某山/石头阴影/1_f000.png', 'shadow'],
    ];

    // Act
    const got = cases.map(([p]) => materialOf(p));

    // Assert
    expect(got).toEqual(cases.map(([, m]) => m));
    expect(describedPart('img/华东/天台山/树木/x.png')).toBe('树木/x.png');
  });

  test('a silhouette bit covers its cell and nothing far from it', () => {
    // Arrange: only cell (0, 0) on.
    const mask = new Uint8Array(32);
    mask[0] = 1;

    // Act / Assert
    expect(coverage(mask, 1 / 32, 1 / 32)).toBeCloseTo(1);
    expect(coverage(mask, 0.5, 0.5)).toBe(0);
  });

  test('painting fills only inside the silhouette', () => {
    // Arrange: left half of the mask on.
    const mask = new Uint8Array(32);
    for (let y = 0; y < 16; y++) for (let x = 0; x < 8; x++) mask[(y * 16 + x) >> 3] |= 1 << ((y * 16 + x) & 7);
    const image = { width: 64, height: 64, data: new Uint8ClampedArray(64 * 64 * 4) };

    // Act
    paintObject(image, { material: 'paving', box: { x0: 0, y0: 0, x1: 64, y1: 64 }, mask, color: [140, 130, 120], seed: 1, frame: 0, scale: 1 });

    // Assert
    const alpha = (x: number, y: number) => image.data[(y * 64 + x) * 4 + 3];
    expect(alpha(10, 32)).toBe(255);
    expect(alpha(54, 32)).toBe(0);
  });

  const root = path.resolve(__dirname, '../../../assets/img');
  test.skipIf(!existsSync(root))('almost every packaged scene image gets a material', () => {
    // Arrange
    const paths: string[] = [];
    const walk = (dir: string) => {
      for (const name of readdirSync(dir)) {
        const full = path.join(dir, name);
        if (statSync(full).isDirectory()) walk(full);
        else if (name.endsWith('.png')) paths.push(`img/${path.relative(root, full).split(path.sep).join('/')}`);
      }
    };
    walk(root);

    // Act
    const plain = paths.filter((p) => materialOf(p) === 'plain');

    // Assert
    console.log(`${paths.length} images, ${plain.length} plain:`, [...new Set(plain.map((p) => describedPart(p).split('/')[0]))].slice(0, 40).join(' '));
    expect(plain.length / paths.length).toBeLessThan(0.1);
  });
});
