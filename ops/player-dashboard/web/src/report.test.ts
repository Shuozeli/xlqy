import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { Doing, SessionEnd, decodeDetail, decodeReport, detailUrl } from './report';

// Encoded by the Rust side (src/report/tests.rs, sample_fixtures_are_current).
const reportBytes = () => new Uint8Array(readFileSync('src/fixtures/sample-report.bin'));
const detailBytes = () => new Uint8Array(readFileSync('src/fixtures/sample-detail.bin'));

describe('decodeReport', () => {
  it('reads the Rust-encoded sample report', () => {
    // Act
    const report = decodeReport(reportBytes());
    // Assert
    expect([report.tzOffsetMinutes, report.version]).toEqual([480, 42]);
    expect([report.accountsTotal, report.charactersTotal]).toEqual([3, 2]);
    expect([report.activeToday, report.activeYesterday, report.active7d]).toEqual([2, 1, 2]);
    expect(report.days).toHaveLength(3);
    expect(report.online[0]).toMatchObject({ character: '甲侠客', account: 'acct-a', endMs: null, end: SessionEnd.Online });
    expect(report.status).toMatchObject({ following: true, pollSecs: 10, lastError: '' });
  });

  it('reads what each online player is doing', () => {
    // Act
    const player = decodeReport(reportBytes()).onlinePlayers[0];
    // Assert
    expect(player).toMatchObject({ doing: Doing.Auto, doingDetail: '小妖×3', kills10m: 3, kills1h: 3, exp1h: 370 });
    expect(player.recent[0]).toMatchObject({ kind: 'Kill', category: 'Combat', text: '击败了小妖，经验+130', place: '杭州城' });
  });

  it('reads the feed newest first and the characters with their saved place', () => {
    // Act
    const report = decodeReport(reportBytes());
    // Assert
    expect(report.feed.map((e) => e.seq)).toEqual([6, 5, 4, 3, 2, 1]);
    expect(report.characters.get('甲侠客')).toMatchObject({
      level: 120,
      profession: 'Taoist',
      ascClass: 'Fourth',
      map: '杭州城',
      x: 10139,
      gold: 474441,
      deleted: false,
    });
    expect(report.characters.get('旧角色')?.deleted).toBe(true);
  });

  it('keeps session maps, ends and refusal counts', () => {
    // Act
    const report = decodeReport(reportBytes());
    // Assert
    expect(report.sessions.map((s) => s.end)).toEqual([SessionEnd.Online, SessionEnd.Leave, SessionEnd.Save]);
    expect(report.sessions[2].maps).toEqual(['杭州城', '天台山']);
    expect(report.refusals).toEqual([{ reason: 'login refused: wrong password', counts: [0, 0, 1] }]);
  });

  it('refuses bytes that are not a report, including a player detail', () => {
    // Arrange
    const junk = new TextEncoder().encode('{"not":"a report"}');
    // Act / Assert
    expect(() => decodeReport(junk)).toThrow(/not a player dashboard report/);
    expect(() => decodeReport(new Uint8Array(3))).toThrow();
    expect(() => decodeReport(detailBytes())).toThrow(/not a player dashboard report/);
  });
});

describe('decodeDetail', () => {
  it('reads the Rust-encoded sample detail', () => {
    // Act
    const detail = decodeDetail(detailBytes());
    // Assert
    expect(detail.character.name).toBe('甲侠客');
    expect(detail.entries.map((e) => e.seq)).toEqual([6, 5, 4, 3]);
    expect(detail.nextBeforeSeq).toBe(3);
    expect(detail.kills).toEqual([{ name: '小妖', count: 3, total: 370 }]);
    expect(detail.items[0]).toMatchObject({ name: '金创药', count: 2 });
    expect(detail.levels[0].level).toBe(120);
    expect(detail.online?.doing).toBe(Doing.Auto);
    expect(detail.trail).toHaveLength(2);
  });

  it('refuses a report', () => {
    // Act / Assert
    expect(() => decodeDetail(reportBytes())).toThrow(/not a player detail/);
  });

  it('builds an escaped URL', () => {
    // Act
    const url = detailUrl({ account: 'a/b', name: '甲 侠', before: 12, category: 'Combat' });
    // Assert
    expect(url).toBe('api/player/a%2Fb/%E7%94%B2%20%E4%BE%A0?before=12&category=Combat');
  });
});

describe('live presence and chat', () => {
  it('reads the live presence of an online player and the chat newest first', () => {
    // Act
    const report = decodeReport(reportBytes());
    // Assert
    expect(report.onlinePlayers[0].live).toMatchObject({ map: '杭州城', x: 10140, life: 800, lifeMax: 1000, commands: 'Attack:4,Move:2' });
    expect(report.chat.map((c) => [c.character, c.channel, c.to, c.text])).toEqual([
      ['甲侠客', 0, '', '大家好'],
      ['<img src=x onerror=alert(1)>', 5, '甲侠客', '<b>hi</b>'],
    ]);
    expect(decodeDetail(detailBytes()).chat).toHaveLength(2);
  });
});
