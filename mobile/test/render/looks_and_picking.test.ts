import { describe, expect, it } from 'vitest';
import { equipmentLooks, playerVariant, sheetKey, sourceDirectionFromVector } from '../../src/render/facade_source';
import { ActorAction, type Actor } from '../../src/render/frame_source';
import { nameColor, pickActor } from '../../src/render/overlay';
import { mountPrefix } from '../../src/render/world_renderer';

function actor(over: Partial<Actor>): Actor {
  return {
    id: 'a', look: '', composite: false, mounted: false, x: 0, y: 0, direction: 0,
    action: ActorAction.Stand, since: 0, hpRatio: 1, name: '', kind: 'monster', hp: 10, hpMax: 10,
    tap: 'attack', cloth: 1, weapon: 1, top: NaN, ...over,
  };
}

describe('player looks', () => {
  it('maps the 门派 the server sends (释家/道家/儒家) and gender to the atlas variant', () => {
    // Arrange: 儒家 is the mage (it used to fall through to the warrior).
    const cases: [string, number][] = [['儒家', 0], ['儒家', 1], ['道家', 0], ['释家', 1], ['', 0]];

    // Act
    const variants = cases.map(([p, g]) => playerVariant('', p, g));

    // Assert
    expect(variants).toEqual(['player/mage-male', 'player/mage-female', 'player/taoist-male', 'player/warrior-female', 'player/warrior-male']);
  });

  it("takes another player's exact sheet from the facade first", () => {
    // Arrange
    const sheet = 'player/mage-female';

    // Act
    const variant = playerVariant(sheet, '释家', 0);

    // Assert
    expect(variant).toBe('player/mage-female');
  });

  it('reads clothes (at least 1) and weapon (0 = bare hands) looks of a sprite extra', () => {
    // Arrange
    const extras = ['cloth=3&weapon=9&cloth_class=2', 'weapon=12', '', 'cloth=2&weapon=0'];

    // Act
    const looks = extras.map(equipmentLooks);

    // Assert
    expect(looks).toEqual([{ cloth: 3, weapon: 9 }, { cloth: 1, weapon: 0 }, { cloth: 1, weapon: 0 }, { cloth: 2, weapon: 0 }]);
  });

  it('faces a move the way the source does (8 directions, KmNpc tangent bands)', () => {
    // Arrange
    const moves: [number, number][] = [[0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1], [1, 0], [1, 1], [2, 1], [1, 3]];

    // Act
    const facing = moves.map(([dx, dy]) => sourceDirectionFromVector(dx, dy));

    // Assert
    expect(facing).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 7, 0]);
  });

  it('names the rider composite of a player variant', () => {
    // Arrange
    const looks = ['player/mage-female', 'player/warrior-male'];

    // Act
    const prefixes = looks.map(mountPrefix);

    // Assert
    expect(prefixes).toEqual(['mount/法师-001-女', 'mount/武士-001-男']);
  });

  it('turns an actor sheet path into its atlas key', () => {
    // Arrange
    const sheet = 'static/enemies/sheets/00baff85d5a8acab5b70.png';

    // Act
    const key = sheetKey(sheet);

    // Assert
    expect(key).toBe('enemies/00baff85d5a8acab5b70');
  });
});

describe('tap picking', () => {
  it('picks the front-most tappable actor under the point', () => {
    // Arrange
    const back = actor({ id: 'back', x: 100, y: 200, top: 120 });
    const front = actor({ id: 'front', x: 110, y: 230, top: 150 });

    // Act
    const hit = pickActor([back, front], 105, 190);

    // Assert
    expect(hit?.id).toBe('front');
  });

  it('ignores the hero and actors without a tap action', () => {
    // Arrange
    const hero = actor({ id: 'hero', kind: 'hero', tap: '' });
    const scenery = actor({ id: 'pet', tap: '' });

    // Act
    const hit = pickActor([hero, scenery], 0, -20);

    // Assert
    expect(hit).toBeNull();
  });

  it('misses a point away from every actor', () => {
    // Arrange
    const monster = actor({ x: 100, y: 200, top: 120 });

    // Act
    const hit = pickActor([monster], 400, 200);

    // Assert
    expect(hit).toBeNull();
  });

  it('colours NPC names green and monsters white', () => {
    // Arrange
    const npc = { kind: 'npc', tap: 'talk' };
    const monster = { kind: 'monster', tap: 'attack' };

    // Act
    const colors = [nameColor(npc), nameColor(monster)];

    // Assert
    expect(colors).toEqual(['#8ee88e', '#f2f2f2']);
  });
});

describe('atlas page budget', () => {
  it('sizes the page slots by device memory, with an override', async () => {
    // Arrange
    const { pageBudgetBytes } = await import('../../src/ui/world/World');
    const page = 2048 * 2048 * 4;

    // Act
    const slots = [pageBudgetBytes(8, null), pageBudgetBytes(4, null), pageBudgetBytes(2, null), pageBudgetBytes(8, '24')].map((b) => b / page);

    // Assert
    expect(slots).toEqual([32, 20, 12, 24]);
  });
});
