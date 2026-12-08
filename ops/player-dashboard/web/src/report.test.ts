import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { SessionEnd, decodeReport } from './report';

// Encoded by the Rust side (src/report/tests.rs, sample_report_fixture_is_current).
const fixture = () => new Uint8Array(readFileSync('src/fixtures/sample-report.bin'));

describe('decodeReport', () => {
  it('reads the Rust-encoded sample report', () => {
    // Arrange
    const bytes = fixture();
    // Act
    const report = decodeReport(bytes);
    // Assert
    expect(report.tzOffsetMinutes).toBe(480);
    expect([report.accountsTotal, report.charactersTotal]).toEqual([3, 2]);
    expect([report.activeToday, report.activeYesterday, report.active7d]).toEqual([2, 1, 2]);
    expect(report.days).toHaveLength(3);
    expect(report.online).toHaveLength(1);
    expect(report.online[0]).toMatchObject({ character: '甲侠客', account: 'acct-a', endMs: null, end: SessionEnd.Online });
  });

  it('keeps session maps, ends and refusal counts', () => {
    // Act
    const report = decodeReport(fixture());
    // Assert
    expect(report.sessions.map((s) => s.end)).toEqual([SessionEnd.Online, SessionEnd.Leave, SessionEnd.Save]);
    expect(report.sessions[2].maps).toEqual(['杭州城', '天台山']);
    expect(report.refusals).toEqual([{ reason: 'login refused: wrong password', counts: [0, 0, 1] }]);
    expect(report.refusalDays).toHaveLength(3);
  });

  it('prefers a live character over a deleted one and keeps details', () => {
    // Act
    const report = decodeReport(fixture());
    // Assert
    expect(report.characters.get('甲侠客')).toMatchObject({ level: 120, profession: 'Taoist', ascClass: 'Fourth', deleted: false });
    expect(report.characters.get('旧角色')?.deleted).toBe(true);
  });

  it('refuses bytes that are not a report', () => {
    // Arrange
    const junk = new TextEncoder().encode('{"not":"a report"}');
    // Act / Assert
    expect(() => decodeReport(junk)).toThrow(/not a player dashboard report/);
    expect(() => decodeReport(new Uint8Array(3))).toThrow();
  });
});
