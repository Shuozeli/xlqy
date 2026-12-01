import { describe, expect, it } from 'vitest';
import { equipmentLooks, playerVariant, sheetKey } from '../../src/render/facade_source';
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
  it('maps a profession text and gender to the atlas variant', () => {
    // Arrange
    const cases: [string, number][] = [['武士', 0], ['法师', 1], ['道士', 0], ['', 1]];

    // Act
    const variants = cases.map(([p, g]) => playerVariant(p, g));

    // Assert
    expect(variants).toEqual(['player/warrior-male', 'player/mage-female', 'player/taoist-male', 'player/warrior-female']);
  });

  it('reads the clothes and weapon looks of a sprite extra, defaulting to 1', () => {
    // Arrange
    const extras = ['cloth=3&weapon=9&cloth_class=2', 'weapon=12', ''];

    // Act
    const looks = extras.map(equipmentLooks);

    // Assert
    expect(looks).toEqual([{ cloth: 3, weapon: 9 }, { cloth: 1, weapon: 1 }, { cloth: 1, weapon: 1 }]);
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
