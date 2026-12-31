import * as flatbuffers from 'flatbuffers';
import { readFileSync } from 'node:fs';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { FeedbackState, copyText, decodeFeedback, describeFeedback, encodeChange } from './feedback';
import { SetFeedback } from './generated/xlqy/ops/dashboard/set-feedback.js';
import { decodeReport } from './report';

// Encoded by the Rust side (src/report/tests.rs, sample_fixtures_are_current).
const bytes = (name: string) => new Uint8Array(readFileSync(`src/fixtures/${name}.bin`));

afterEach(() => vi.unstubAllGlobals());

describe('decodeFeedback', () => {
  it('reads the Rust-encoded sample list', () => {
    // Act
    const list = decodeFeedback(bytes('sample-feedback'));
    // Assert
    expect([list.version, list.total]).toEqual([7, 3]);
    expect(list.items.map((f) => [f.id, f.state])).toEqual([
      [3, FeedbackState.New],
      [2, FeedbackState.New],
      [1, FeedbackState.Fixed],
    ]);
    expect(list.items[0]).toMatchObject({ source: 'game', account: 'acct-a', level: 60, map: '天台山', x: 4521, y: 880 });
    expect(list.items[1].text).toBe('<img src=x onerror=alert(2)> "引号" \u001f');
    expect(list.items[2].note).toBe('3.0.3 修了');
  });

  it('refuses a report', () => {
    // Act / Assert
    expect(() => decodeFeedback(bytes('sample-report'))).toThrow(/not a feedback list/);
  });

  it('finds the count in the report', () => {
    // Act
    const { feedback } = decodeReport(bytes('sample-report'));
    // Assert
    expect(feedback).toMatchObject({ version: 7, newCount: 2, noFile: false, lastError: '' });
  });
});

describe('encodeChange', () => {
  it('writes a SetFeedback with its identifier', () => {
    // Act
    const body = encodeChange({ source: 'game', id: 7, state: FeedbackState.NotABug, note: '是设定 🐉' });
    // Assert
    const bb = new flatbuffers.ByteBuffer(body);
    expect(bb.__has_identifier('XPDT')).toBe(true);
    const set = SetFeedback.getRootAsSetFeedback(bb);
    expect([set.source(), set.id(), set.state(), set.note()]).toEqual(['game', 7n, FeedbackState.NotABug, '是设定 🐉']);
  });
});

describe('describeFeedback', () => {
  it('has all a developer needs and not the account', () => {
    // Arrange
    const item = decodeFeedback(bytes('sample-feedback')).items[0];
    // Act
    const text = describeFeedback(item, 480);
    // Assert
    expect(text).toBe(
      [
        '反馈 #3',
        '时间：2026-12-08 07:30（UTC+8）',
        '角色：甲侠客，60 级',
        '位置：天台山（4521, 880）',
        '客户端：3.0.2 | Windows 11 | 示例显卡 | 60 fps | 1280x720',
        '',
        '骑乘时点背包\n画面会黑一下',
      ].join('\n'),
    );
    expect(text).not.toContain(item.account);
  });
});

describe('copyText', () => {
  it('copies without navigator.clipboard, which plain HTTP does not have', async () => {
    // Arrange
    vi.stubGlobal('navigator', {});
    let copied = '';
    document.execCommand = vi.fn(() => {
      copied = document.querySelector('textarea')!.value;
      return true;
    });
    // Act
    const done = await copyText('第一行\n第二行');
    // Assert
    expect([done, copied]).toEqual([true, '第一行\n第二行']);
    expect(document.querySelector('textarea')).toBeNull();
  });
});
