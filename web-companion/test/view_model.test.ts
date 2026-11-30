import { describe, expect, it } from 'vitest';
import { Screen, toSnapshot } from '../src/app/view_model';
import { fakeView, freeable } from './support/fakes';

describe('toSnapshot', () => {
  it('copies the in-world sheet into plain objects and frees the wasm views', () => {
    // Arrange
    const sword = freeable({
      slot: 7,
      slot_label: '武器',
      name: '玄铁剑',
      icon_id: '0123456789abcdef',
      quantity: 1,
      quality: 2,
      usable: false,
      equippable: true,
      detail: ['需要等级 30'],
    });
    const friend = freeable({ name: '网页好友', presence: '网页端在线' });
    const sheet = freeable({
      name: '网页角色',
      level: 30,
      profession: '道家',
      map: '杭州城',
      presence: '网页端在线',
      attributes: [],
      equipment: [sword],
      bag: [],
      warehouse: [],
      friends: [friend],
    });
    const view = fakeView({ screen: 4, sheet });

    // Act
    const snapshot = toSnapshot(view);

    // Assert
    expect(snapshot.screen).toBe(Screen.InWorld);
    expect(snapshot.sheet?.presence).toBe('网页端在线');
    expect(snapshot.sheet?.equipment[0]).toEqual({
      slot: 7,
      slotLabel: '武器',
      name: '玄铁剑',
      iconId: '0123456789abcdef',
      quantity: 1,
      quality: 2,
      usable: false,
      equippable: true,
      detail: ['需要等级 30'],
    });
    expect(snapshot.sheet?.friends).toEqual([{ name: '网页好友', presence: '网页端在线' }]);
    expect([sword.freed, friend.freed, sheet.freed]).toEqual([true, true, true]);
  });

  it('has no sheet outside the world', () => {
    // Arrange
    const view = fakeView({ screen: 2, characters: [freeable({ name: '甲', level: 3, archetype: '武士男', map: '杭州城' })] });

    // Act
    const snapshot = toSnapshot(view);

    // Assert
    expect(snapshot.sheet).toBeNull();
    expect(snapshot.characters).toEqual([{ name: '甲', level: 3, archetype: '武士男', map: '杭州城' }]);
  });
});
