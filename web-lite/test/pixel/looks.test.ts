import { readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { ArtTables, ObjectKind } from '../../src/art/tables';
import { actorSprite, heroSprite, mountSprite, resourceLook } from '../../src/pixel/looks';
import { SPRITE_NAMES, has, sizeOf } from '../../src/pixel/sprites';

const root = path.resolve(import.meta.dirname, '../..');
const figures = JSON.parse(readFileSync(path.join(root, 'scripts/pixel/plan/figures.json'), 'utf8')) as { of: Record<string, string> };
const objects = JSON.parse(readFileSync(path.join(root, 'scripts/pixel/plan/objects.json'), 'utf8')) as { use: Record<string, [string, string]> };
const LETTER: Record<string, string> = { enemies: 'e', npcs: 'n', pets: 'pet' };

describe('the look of everything in the game', () => {
  it('gives every figure of the game its own planned drawing', () => {
    // Arrange
    const all = Object.entries(figures.of).map(([asset, look]) => {
      const [category, id] = asset.split('/');
      // The six summoned spirits come without a file; they are known by name.
      const file = LETTER[category] ? `art/${LETTER[category]}/${id}.webp` : '';
      return { look, entity: { sprite_asset: file, name: file ? '' : look, kind: 'enemy' } };
    });

    // Act
    const wrong = all.filter(({ look, entity }) => actorSprite(entity) !== look);

    // Assert
    expect(all.length).toBeGreaterThan(900);
    expect(wrong.map((w) => w.look)).toEqual([]);
  });

  it('has a picture for every map object that stands by itself', () => {
    // Arrange
    const bytes = readFileSync(path.join(root, 'public/art/objects.bin'));
    const tables = new ArtTables({ objects: bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.length) as ArrayBuffer });
    const wanted = Object.entries(objects.use).filter(([, [kind]]) => kind === 's');

    // Act
    const missing = wanted.filter(([file, [, look]]) => {
      const meta = tables.objectMeta(file);
      return meta?.kind !== ObjectKind.Sprite || SPRITE_NAMES[meta.look] !== look;
    });

    // Assert
    expect(wanted.length).toBeGreaterThan(1300);
    expect(missing.map(([file]) => file)).toEqual([]);
  });

  it('knows each class on foot and in the air', () => {
    // Arrange
    const classes = ['释家', '儒家', '道家'];

    // Act
    const names = classes.flatMap((c) => [`${heroSprite(c, true)}_f0`, `${heroSprite(c, false)}_s3`, mountSprite(c)]);

    // Assert
    expect(names.filter((n) => !has(n) || sizeOf(n)[0] < 8)).toEqual([]);
    expect(new Set(names).size).toBe(9);
  });

  it('recognizes gathering resources (灵石/矿藏/药草/泉水/原木) instead of human fallback', () => {
    expect(resourceLook({ name: '二级灵石', kind: 'task', interaction: 5, sprite_asset: '' })).toBe('stone');
    expect(resourceLook({ name: '二级灵石', kind: 'npc', interaction: 0, sprite_asset: '' })).toBe('stone');
    expect(resourceLook({ name: '一级矿藏', kind: 'task', interaction: 5, sprite_asset: '' })).toBe('ore');
    expect(resourceLook({ name: '三级药草', kind: 'task', interaction: 6, sprite_asset: '' })).toBe('herb');
    expect(resourceLook({ name: '山泉水', kind: 'task', interaction: 6, sprite_asset: '' })).toBe('spring');
    expect(resourceLook({ name: '紫檀木', kind: 'task', interaction: 6, sprite_asset: '' })).toBe('wood');
    // Atlas-drawn lotus keeps its own sprite; normal NPC/monster stay null
    expect(resourceLook({ name: '莲花', kind: 'task', interaction: 6, sprite_asset: '' })).toBeNull();
    expect(resourceLook({ name: '布店老板娘', kind: 'npc', interaction: 1, sprite_asset: '' })).toBeNull();
    expect(resourceLook({ name: '野狼', kind: 'enemy', interaction: 2, sprite_asset: '' })).toBeNull();
  });
});
