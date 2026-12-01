import { describe, expect, it } from 'vitest';
import { drawFigure, facing, poseOf, type Pose } from '../../src/art/figure';
import { drawMount, npcLook, playerLook } from '../../src/art/figure_looks';
import { MockCtx } from './mock_ctx';

const POSES: Pose[] = ['idle', 'walk', 'attack', 'cast', 'sit', 'dead', 'jump'];
const FEET_X = 160;
const FEET_Y = 192;

function draw(variant: string, dir: number, pose: Pose, phase: number): MockCtx {
  const ctx = new MockCtx();
  drawFigure(ctx, FEET_X, FEET_Y, dir, pose, phase, playerLook(variant, 0, 1));
  return ctx;
}

describe('poseOf', () => {
  it('maps source action names to poses', () => {
    // Arrange
    const names = [undefined, '站立', '跑步', '攻击', '打坐', '死亡', '施法', '跳跃'];

    // Act
    const poses = names.map(poseOf);

    // Assert
    expect(poses).toEqual(['idle', 'idle', 'walk', 'attack', 'sit', 'dead', 'cast', 'jump']);
  });
});

describe('facing', () => {
  it('uses the source compass (0 down, 2 left, 4 up, 6 right)', () => {
    // Arrange
    const dirs = [0, 2, 4, 6, 8, -2];

    // Act
    const vs = dirs.map((d) => facing(d).map((x) => Math.round(x)));

    // Assert
    expect(vs).toEqual([[0, 1], [-1, 0], [0, -1], [1, 0], [0, 1], [1, 0]]);
  });
});

describe('drawFigure', () => {
  it('keeps every facing and pose within the expected box around the feet', () => {
    // Arrange
    const height = playerLook('taoist-female', 0, 1).height;
    const cases = POSES.flatMap((pose) => Array.from({ length: 8 }, (_, dir) => ({ pose, dir })));

    // Act
    const boxes = cases.map(({ pose, dir }) => ({ pose, dir, b: draw('taoist-female', dir, pose, 0.4).bounds() }));

    // Assert
    for (const { pose, dir, b } of boxes) {
      const label = `${pose} dir ${dir}`;
      expect(b.x0, label).toBeGreaterThanOrEqual(FEET_X - height * 0.75);
      expect(b.x1, label).toBeLessThanOrEqual(FEET_X + height * 0.75);
      expect(b.y0, label).toBeGreaterThanOrEqual(FEET_Y - height * 1.45);
      // A seated figure's sword hangs below the feet line (as in Rust).
      expect(b.y1, label).toBeLessThanOrEqual(FEET_Y + height * (pose === 'sit' ? 0.2 : 0.12));
      expect(b.y1 - b.y0, label).toBeGreaterThan(height * 0.2);
    }
  });

  it('stands about its height tall when idle', () => {
    // Arrange
    const look = playerLook('warrior-male', 0, 0);
    const ctx = new MockCtx();

    // Act
    drawFigure(ctx, FEET_X, FEET_Y, 0, 'idle', 0, look);

    // Assert
    const b = ctx.bounds();
    expect(FEET_Y - b.y0).toBeGreaterThan(look.height * 0.9);
    expect(FEET_Y - b.y0).toBeLessThan(look.height * 1.1);
  });

  it('moves the limbs between walk frames', () => {
    // Arrange
    const a = draw('taoist-female', 6, 'walk', 0);

    // Act
    const b = draw('taoist-female', 6, 'walk', 0.25);

    // Assert
    expect(b.shapes).not.toEqual(a.shapes);
  });

  it('leans the weapon toward the facing', () => {
    // Arrange / Act
    const right = draw('warrior-male', 6, 'idle', 0).centroidX();
    const left = draw('warrior-male', 2, 'idle', 0).centroidX();

    // Assert
    expect(right).toBeGreaterThan(left + 1);
  });
});

describe('looks', () => {
  it('gives professions their weapons and robes', () => {
    // Arrange
    const variants = ['warrior-male', 'taoist-female', 'mage-male'];

    // Act
    const looks = variants.map((v) => playerLook(v, 0, 1));

    // Assert
    expect(looks.map((l) => [l.weapon, l.robe, l.longHair])).toEqual([
      ['blade', false, false],
      ['sword', true, true],
      ['staff', true, false],
    ]);
    expect(playerLook('warrior-male', 0, 0).weapon).toBe('none');
  });

  it('dresses an NPC from its table colour and is stable per id', () => {
    // Arrange
    const id = 'npc_042';

    // Act
    const [a, b] = [npcLook(id, [100, 50, 20]), npcLook(id, [100, 50, 20])];

    // Assert
    expect(b).toEqual(a);
    expect(a.cloth[0]).toBeGreaterThan(a.cloth[2]);
  });

  it('draws a mount with its rider above the saddle', () => {
    // Arrange
    const ctx = new MockCtx();
    const look = playerLook('mage-female', 2, 1);

    // Act
    drawMount(ctx, FEET_X, FEET_Y, 6, true, 0.25, look, 3);

    // Assert
    const b = ctx.bounds();
    expect(b.y1).toBeLessThanOrEqual(FEET_Y + 9);
    expect(b.y0).toBeLessThan(FEET_Y - look.height);
    expect(b.x1 - b.x0).toBeGreaterThan(50);
  });
});
