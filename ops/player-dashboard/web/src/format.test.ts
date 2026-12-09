import { describe, expect, it } from 'vitest';
import { bucketConcurrency, describeCharacter, formatDuration, formatTime, formatZone } from './format';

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
