import { describe, expect, it } from 'vitest';
import {
  bucketConcurrency,
  category,
  describeCommands,
  describeCharacter,
  formatAgo,
  formatClock,
  formatDuration,
  formatSigned,
  formatTime,
  formatZone,
} from './format';

const utc = (text: string) => Date.parse(`${text}Z`);

describe('formatTime', () => {
  it('shows the time in the report time zone', () => {
    // Act
    const shown = [formatTime(utc('2026-12-07T16:20:00'), 480), formatTime(utc('2026-12-07T16:20:00'), 480, true)];
    // Assert
    expect(shown).toEqual(['12-08 00:20', '2026-12-08 00:20']);
  });

  it('shows a dash for no time', () => {
    expect(formatTime(null, 480)).toBe('—');
  });
});

describe('formatDuration', () => {
  it('uses minutes, hours and a floor for short visits', () => {
    // Act
    const shown = [formatDuration(0), formatDuration(20_000), formatDuration(45 * 60_000), formatDuration(207 * 60_000)];
    // Assert
    expect(shown).toEqual(['0 分', '<1 分', '45 分', '3 小时 27 分']);
  });
});

describe('formatZone and describeCharacter', () => {
  it('describe the zone and a character in the game words', () => {
    // Act
    const zone = [formatZone(480), formatZone(-330)];
    const character = describeCharacter({
      name: '甲',
      account: 'a',
      level: 120,
      profession: 'Buddhist',
      ascClass: 'Fourth',
      deleted: true,
      onlineSecs: null,
      savedMs: null,
      map: '',
      x: null,
      y: null,
      gold: null,
      exp: null,
      vending: false,
      guild: '',
    });
    // Assert
    expect(zone).toEqual(['UTC+8', 'UTC-5:30']);
    expect(character).toBe('Lv120 武士 四转 已删');
  });
});

describe('bucketConcurrency', () => {
  it('keeps the most at once inside each bucket, including short visits', () => {
    // Arrange: 0 → 2 for one minute inside the second bucket, then 1
    const points = [
      { atMs: 0, count: 0 },
      { atMs: 12, count: 2 },
      { atMs: 13, count: 1 },
      { atMs: 40, count: 1 },
    ];
    // Act
    const buckets = bucketConcurrency(points, 0, 40, 10);
    // Assert
    expect(buckets.map((b) => b.count)).toEqual([0, 2, 1, 1]);
    expect(buckets.map((b) => b.atMs)).toEqual([0, 10, 20, 30]);
  });
});

describe('formatClock and formatAgo', () => {
  it('show seconds in the report time zone and a rough age', () => {
    // Arrange
    const at = utc('2026-12-07T16:20:05');
    // Act
    const shown = [
      formatClock(at, 480),
      formatAgo(at, at + 30_000),
      formatAgo(at, at + 5 * 60_000),
      formatAgo(at, at + 3 * 3_600_000),
      formatAgo(at, at + 50 * 3_600_000),
      formatAgo(null, at),
    ];
    // Assert
    expect(shown).toEqual(['00:20:05', '刚刚', '5 分钟前', '3 小时前', '2 天前', '—']);
  });
});

describe('formatSigned and category', () => {
  it('sign gains and name unknown categories', () => {
    // Act
    const shown = [formatSigned(1200), formatSigned(-30), formatSigned(0), category('Combat').label, category('New').label];
    // Assert
    expect(shown).toEqual(['+1,200', '-30', '0', '战斗', 'New']);
  });
});

describe('describeCommands', () => {
  it('names commands in the game words, most first, merging synonyms', () => {
    // Act
    const text = describeCommands('Move:2,Attack:4,MoveCommand:1,Mystery:2');
    // Assert
    expect(text).toBe('攻击×4、移动×3、Mystery×2');
  });
});
