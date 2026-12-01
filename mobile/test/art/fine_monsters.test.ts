import { describe, expect, it } from 'vitest';
import { drawMonster, monsterSpecies, type MonsterInput, type MonsterPose, type Species } from '../../src/art/fine/monsters';
import { MockCtx, type Bounds } from './mock_ctx';

/** MockCtx plus the Canvas2D calls the monster painters use (clips intersect shape bounds). */
class MonsterMock extends MockCtx {
  globalAlpha = 1;
  lineCap = 'butt';
  lineJoin = 'miter';
  readonly calls: string[] = [];
  private stack: (Bounds | null)[] = [];
  private clipBox: Bounds | null = null;
  private pathBox: Bounds = { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity };
  /** Translate + scale transform (enough for the painters' elliptical glows). */
  private tf = { tx: 0, ty: 0, sx: 1, sy: 1 };
  private tfs: { tx: number; ty: number; sx: number; sy: number }[] = [];

  translate(x: number, y: number): void {
    this.tf = { ...this.tf, tx: this.tf.tx + x * this.tf.sx, ty: this.tf.ty + y * this.tf.sy };
  }
  scale(x: number, y: number): void {
    this.tf = { ...this.tf, sx: this.tf.sx * x, sy: this.tf.sy * y };
  }
  private grow(x0: number, y0: number): void {
    const x = this.tf.tx + x0 * this.tf.sx;
    const y = this.tf.ty + y0 * this.tf.sy;
    const p = this.pathBox;
    p.x0 = Math.min(p.x0, x);
    p.y0 = Math.min(p.y0, y);
    p.x1 = Math.max(p.x1, x);
    p.y1 = Math.max(p.y1, y);
    super.lineTo(x, y);
  }
  override beginPath(): void {
    this.pathBox = { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity };
    super.beginPath();
  }
  override moveTo(x: number, y: number): void {
    this.grow(x, y);
  }
  override lineTo(x: number, y: number): void {
    this.grow(x, y);
  }
  override arc(x: number, y: number, r: number): void {
    this.grow(x - r, y - r);
    this.grow(x + r, y + r);
  }
  override ellipse(x: number, y: number, rx: number, ry: number, rot = 0): void {
    const c = Math.cos(rot);
    const s = Math.sin(rot);
    const hx = Math.hypot(rx * c, ry * s);
    const hy = Math.hypot(rx * s, ry * c);
    this.grow(x - hx, y - hy);
    this.grow(x + hx, y + hy);
  }
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void {
    this.grow(cx, cy);
    this.grow(x, y);
  }
  bezierCurveTo(ax: number, ay: number, bx: number, by: number, x: number, y: number): void {
    this.grow(ax, ay);
    this.grow(bx, by);
    this.grow(x, y);
  }
  private clipped(): void {
    const last = this.shapes[this.shapes.length - 1];
    const c = this.clipBox;
    if (!c) return;
    const b = last.bounds;
    last.bounds = { x0: Math.max(b.x0, c.x0), y0: Math.max(b.y0, c.y0), x1: Math.min(b.x1, c.x1), y1: Math.min(b.y1, c.y1) };
  }
  override fill(): void {
    this.calls.push('fill');
    super.fill();
    this.clipped();
  }
  override stroke(): void {
    this.calls.push('stroke');
    super.stroke();
    this.clipped();
  }
  clip(): void {
    const p = { ...this.pathBox };
    const c = this.clipBox;
    this.clipBox = c ? { x0: Math.max(p.x0, c.x0), y0: Math.max(p.y0, c.y0), x1: Math.min(p.x1, c.x1), y1: Math.min(p.y1, c.y1) } : p;
  }
  save(): void {
    this.stack.push(this.clipBox && { ...this.clipBox });
    this.tfs.push({ ...this.tf });
  }
  restore(): void {
    this.clipBox = this.stack.pop() ?? null;
    this.tf = this.tfs.pop() ?? { tx: 0, ty: 0, sx: 1, sy: 1 };
  }
  createLinearGradient(): CanvasGradient {
    return { addColorStop() {} } as CanvasGradient;
  }
  createRadialGradient(): CanvasGradient {
    return { addColorStop() {} } as CanvasGradient;
  }
}

const POSES: readonly MonsterPose[] = ['idle', 'walk', 'attack', 'hurt', 'dead'];
const FEET_X = 300;
const FEET_Y = 400;
const HEIGHT = 80;

/** One sample name per species. */
const SAMPLES: Record<Species, string> = {
  canine: '神犬', feline: '吊睛虎', bear: '黑熊', hoofed: '野猪怪', guard: '羊头卫士', ape: '魔猴崽',
  rabbit: '野兔', rat: '刺猬', bat: '吸血蝙蝠', bird: '猎鹰', butterfly: '红蝴蝶', ant: '红蚂蚁',
  beetle: '金龟子', bee: '毒蜂', scorpion: '野蝎子', mantis: '螳螂', centipede: '赤蜈蚣', spider: '沼泽花蜘蛛',
  snake: '毒蛇', dragon: '火龙蛟', toad: '癞蛤蟆', turtle: '水龟', fish: '金鱼妖', octopus: '章鱼',
  crab: '螃蟹', croc: '猛鳄', ghost: '幽冥孤魂', skeleton: '骷髅兵', zombie: '无头行尸', treant: '树妖',
  flower: '食人花', vine: '千年古藤', golem: '石傀儡', fairy: '女狐妖', bandit: '强盗', demon: '焰魔',
  slime: '魔水灵', beast: '守护兽',
};

function render(over: Partial<MonsterInput>): MonsterMock {
  const ctx = new MonsterMock();
  const input: MonsterInput = { feetX: FEET_X, feetY: FEET_Y, height: HEIGHT, dir: 0, pose: 'idle', phase: 0.25, name: '神犬', boss: false, ...over };
  drawMonster(ctx as unknown as CanvasRenderingContext2D, input);
  return ctx;
}

describe('monsterSpecies', () => {
  it('maps sample names to their species by keyword', () => {
    // Arrange
    const expected: [string, Species][] = [
      ['神犬', 'canine'], ['暗翼蝠王', 'bat'], ['羊头卫士', 'guard'], ['红蝴蝶', 'butterfly'], ['野兔', 'rabbit'],
      ['红蚂蚁', 'ant'], ['蓝蝴蝶', 'butterfly'], ['赤血蝶', 'butterfly'], ['花蝴蝶', 'butterfly'], ['毒蛇', 'snake'],
      ['树妖', 'treant'], ['骷髅兵', 'skeleton'], ['牛头卫士', 'guard'], ['吊睛虎', 'feline'], ['黑熊', 'bear'],
      ['野猪怪', 'hoofed'], ['魔猴崽', 'ape'], ['猎鹰', 'bird'], ['毒蜂王', 'bee'], ['野蝎子', 'scorpion'],
      ['碧玉螳螂', 'mantis'], ['沼泽花蜘蛛', 'spider'], ['火龙蛟', 'dragon'], ['癞蛤蟆', 'toad'], ['水龟', 'turtle'],
      ['金鱼妖', 'fish'], ['螃蟹', 'crab'], ['猛鳄', 'croc'], ['幽冥孤魂', 'ghost'], ['无头行尸', 'zombie'],
      ['食人花', 'flower'], ['千年古藤', 'vine'], ['石傀儡', 'golem'], ['女狐妖', 'fairy'], ['强盗', 'bandit'],
      ['焰魔', 'demon'], ['九尾狐妖', 'canine'], ['巨斧牛魔', 'guard'], ['金龟子', 'beetle'], ['龙虾', 'crab'],
    ];

    // Act
    const got = expected.map(([name]) => [name, monsterSpecies(name)]);

    // Assert
    expect(got).toEqual(expected);
  });

  it('falls back to a slime for unknown names', () => {
    // Arrange
    const name = '灭寂果';

    // Act
    const species = monsterSpecies(name);

    // Assert
    expect(species).toBe('slime');
  });
});

describe('drawMonster', () => {
  it('keeps every species, facing and pose inside the drawing limits', () => {
    // Arrange
    const cases: { name: string; boss: boolean; dir: number; pose: MonsterPose; phase: number }[] = [];
    for (const name of Object.values(SAMPLES)) {
      for (const boss of [false, true]) for (let dir = 0; dir < 8; dir++) for (const pose of POSES) for (const phase of [0, 0.3, 0.55, 0.8]) {
        cases.push({ name, boss, dir, pose, phase });
      }
    }

    // Act
    const outside = cases.filter((c) => {
      const b = render(c).bounds();
      if (process.env.DBG && c.dir === 0 && c.pose === 'idle' && c.phase === 0 && !c.boss) console.log(c.name, JSON.stringify(b));
      const half = 1.2 * HEIGHT * (c.boss ? 1.5 : 1);
      return b.x0 < FEET_X - half || b.x1 > FEET_X + half || b.y0 < FEET_Y - 1.6 * HEIGHT || b.y1 > FEET_Y + 0.2 * HEIGHT || !(b.x1 > b.x0);
    }).map((c) => `${c.name} boss=${c.boss} dir=${c.dir} ${c.pose}@${c.phase}`);

    // Assert
    expect(outside).toEqual([]);
  });

  it('is deterministic', () => {
    // Arrange
    const input = { name: '暗翼蝠王', dir: 3, pose: 'walk' as const, phase: 0.4, boss: true };

    // Act
    const a = render(input);
    const b = render(input);

    // Assert
    expect(a.shapes).toEqual(b.shapes);
  });

  it('moves the body between walk frames for every species', () => {
    // Arrange
    const names = Object.values(SAMPLES);

    // Act
    const still = names.filter((name) => JSON.stringify(render({ name, dir: 6, pose: 'walk', phase: 0 }).shapes) === JSON.stringify(render({ name, dir: 6, pose: 'walk', phase: 0.25 }).shapes));

    // Assert
    expect(still).toEqual([]);
  });

  it('draws the dead pose lower than the idle pose', () => {
    // Arrange
    const cases = Object.values(SAMPLES).flatMap((name) => [0, 2, 4, 6].map((dir) => ({ name, dir })));

    // Act
    const higher = cases.filter(({ name, dir }) => render({ name, dir, pose: 'dead' }).bounds().y0 <= render({ name, dir, pose: 'idle' }).bounds().y0).map(({ name, dir }) => `${name}@${dir}`);

    // Assert
    expect(higher).toEqual([]);
  });

  it('draws a boss bigger than the same monster when normal', () => {
    // Arrange
    const names = Object.values(SAMPLES);

    // Act
    const notBigger = names.filter((name) => {
      const n = render({ name, dir: 7, boss: false }).bounds();
      const b = render({ name, dir: 7, boss: true }).bounds();
      return b.x1 - b.x0 <= (n.x1 - n.x0) * 1.2 || b.y1 - b.y0 <= (n.y1 - n.y0) * 1.2;
    });

    // Assert
    expect(notBigger).toEqual([]);
  });

  it('draws outlined, gradient-lit bodies (many fills and strokes) for every species', () => {
    // Arrange
    const names = Object.values(SAMPLES);

    // Act
    const sparse = names.filter((name) => {
      const ctx = render({ name, dir: 1 });
      const fills = ctx.calls.filter((c) => c === 'fill').length;
      const strokes = ctx.calls.filter((c) => c === 'stroke').length;
      return fills < 8 || strokes < 4;
    });

    // Assert
    expect(sparse).toEqual([]);
  });

  it('draws distinct silhouettes for the front, side and back views', () => {
    // Arrange
    const names = Object.values(SAMPLES).filter((n) => monsterSpecies(n) !== 'slime');
    const grid = (name: string, dir: number): Set<number> => {
      const cells = new Set<number>();
      const shapes = render({ name, dir }).shapes.slice(1).filter((s) => s.kind === 'fill');
      for (const { bounds: b } of shapes) {
        for (let y = Math.floor(b.y0 / 8); y <= Math.floor(b.y1 / 8); y++) for (let x = Math.floor(b.x0 / 8); x <= Math.floor(b.x1 / 8); x++) cells.add(y * 1000 + x);
      }
      return cells;
    };
    const differ = (a: Set<number>, b: Set<number>): number => {
      let d = 0;
      for (const k of a) if (!b.has(k)) d++;
      for (const k of b) if (!a.has(k)) d++;
      return d / Math.max(a.size + b.size, 1);
    };

    // Act
    const same = names.filter((name) => {
      const [front, side, back] = [0, 2, 4].map((dir) => grid(name, dir));
      return differ(front, side) < 0.05 || differ(side, back) < 0.05;
    });

    // Assert
    expect(same).toEqual([]);
  });
});
