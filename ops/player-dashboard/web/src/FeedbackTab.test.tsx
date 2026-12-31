import { MantineProvider } from '@mantine/core';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import * as flatbuffers from 'flatbuffers';
import { readFileSync } from 'node:fs';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { FeedbackLabel, FeedbackTab } from './FeedbackTab';
import { FeedbackState } from './feedback';
import { SetFeedback } from './generated/xlqy/ops/dashboard/set-feedback.js';
import { decodeReport, type FeedbackStatusModel } from './report';

const body = (name: string) => readFileSync(`src/fixtures/${name}.bin`);
const report = (status: Partial<FeedbackStatusModel> = {}) => {
  const r = decodeReport(new Uint8Array(body('sample-report')));
  return { ...r, feedback: { ...r.feedback, ...status } };
};
/** A list without items: version 7 like the sample's. */
function emptyList() {
  const builder = new flatbuffers.Builder(64);
  builder.startObject(3);
  builder.addFieldInt64(0, 7n, 0n);
  builder.finish(builder.endObject(), 'XPDF');
  return new Uint8Array(builder.asUint8Array());
}

function answer(bytes: Uint8Array, status = 200) {
  const fetch = vi.fn(async (_url: string, _init?: RequestInit) => new Response(new Uint8Array(bytes), { status }));
  vi.stubGlobal('fetch', fetch);
  return fetch;
}

function show(status: Partial<FeedbackStatusModel> = {}) {
  const onOpen = vi.fn();
  const page = (next: Partial<FeedbackStatusModel>) => (
    <MantineProvider>
      <FeedbackLabel report={report(next)} />
      <FeedbackTab report={report(next)} nowMs={Date.parse('2026-12-08T00:00:00Z')} onOpen={onOpen} />
    </MantineProvider>
  );
  const view = render(page(status));
  return { ...view, onOpen, update: (next: Partial<FeedbackStatusModel>) => view.rerender(page(next)) };
}

const entries = () => screen.getAllByRole('article').map((e) => e.getAttribute('aria-label'));

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('FeedbackTab', () => {
  it('lists the newest first with place, words and details', async () => {
    // Arrange
    answer(body('sample-feedback'));
    // Act
    show();
    // Assert
    const first = await screen.findByRole('article', { name: '反馈 #3' });
    expect(entries()).toEqual(['反馈 #3', '反馈 #2', '反馈 #1']);
    expect(within(first).getByText('2026-12-08 07:30')).toBeTruthy();
    expect(within(first).getByText('Lv60')).toBeTruthy();
    expect(within(first).getByText('天台山（4521, 880）')).toBeTruthy();
    expect(within(first).getByText('3.0.2 | Windows 11 | 示例显卡 | 60 fps | 1280x720')).toBeTruthy();
    const words = within(first).getByText(/骑乘时点背包/);
    expect([words.textContent, words.style.whiteSpace]).toEqual(['骑乘时点背包\n画面会黑一下', 'pre-wrap']);
    expect(screen.queryByText(/acct-a/)).toBeNull();
  });

  it('shows what a player typed as text, never as markup', async () => {
    // Arrange
    answer(body('sample-feedback'));
    // Act
    const { container } = show();
    // Assert
    expect(await screen.findByText(/<img src=x onerror=alert\(2\)>/)).toBeTruthy();
    expect(screen.getByRole('button', { name: '<b>乙</b>' })).toBeTruthy();
    expect(container.querySelector('img, b')).toBeNull();
  });

  it('filters by state and by text', async () => {
    // Arrange
    answer(body('sample-feedback'));
    show();
    await screen.findByRole('article', { name: '反馈 #3' });
    // Act
    fireEvent.click(screen.getByRole('radio', { name: '新（2）' }));
    const fresh = entries();
    fireEvent.click(screen.getByRole('radio', { name: '全部（3）' }));
    fireEvent.change(screen.getByPlaceholderText('搜索内容、角色、地图、备注'), { target: { value: '卡住' } });
    const found = entries();
    fireEvent.change(screen.getByPlaceholderText('搜索内容、角色、地图、备注'), { target: { value: '没有这个' } });
    // Assert
    expect(fresh).toEqual(['反馈 #3', '反馈 #2']);
    expect(found).toEqual(['反馈 #1']);
    expect(screen.getByText('没有符合的反馈。')).toBeTruthy();
  });

  it('opens the player from the name', async () => {
    // Arrange
    answer(body('sample-feedback'));
    const { onOpen } = show();
    // Act
    fireEvent.click((await screen.findAllByRole('button', { name: '甲侠客' }))[0]);
    // Assert
    expect(onOpen).toHaveBeenCalledWith('acct-a', '甲侠客');
  });

  it('sends the state together with the stored note', async () => {
    // Arrange
    const fetch = answer(body('sample-feedback'));
    show();
    // Act
    fireEvent.change(await screen.findByLabelText('反馈 #1的状态'), { target: { value: String(FeedbackState.Duplicate) } });
    // Assert
    await waitFor(() => expect(fetch).toHaveBeenCalledTimes(2));
    const [url, init] = fetch.mock.calls[1];
    const set = SetFeedback.getRootAsSetFeedback(new flatbuffers.ByteBuffer(init!.body as Uint8Array));
    expect([url, init!.method]).toEqual(['api/feedback', 'POST']);
    // Any other mode makes the browser send `Origin: null` under no-referrer.
    expect(init!.mode).toBeUndefined();
    expect([set.source(), set.id(), set.state(), set.note()]).toEqual(['game', 1n, FeedbackState.Duplicate, '3.0.3 修了']);
  });

  it('keeps a note that could not be stored', async () => {
    // Arrange
    answer(body('sample-feedback'));
    show();
    const note = (await screen.findByLabelText('反馈 #3的备注')) as HTMLInputElement;
    answer(new Uint8Array(), 403);
    // Act
    fireEvent.change(note, { target: { value: '在查背包' } });
    fireEvent.click(screen.getByRole('button', { name: '保存备注' }));
    // Assert
    expect(await screen.findByText('没有保存：服务器返回 403')).toBeTruthy();
    expect(note.value).toBe('在查背包');
  });

  it('fetches again only when the list changed', async () => {
    // Arrange
    const fetch = answer(body('sample-feedback'));
    const { update } = show();
    await screen.findByRole('article', { name: '反馈 #3' });
    // Act
    update({});
    const unchanged = fetch.mock.calls.length;
    update({ version: 8 });
    // Assert
    expect(unchanged).toBe(1);
    await waitFor(() => expect(fetch).toHaveBeenCalledTimes(2));
  });

  it('says that nobody wrote yet, which is no failure', async () => {
    // Arrange
    answer(emptyList());
    // Act
    show({ newCount: 0, noFile: true });
    // Assert
    expect(await screen.findByText(/还没有玩家发来反馈。游戏服务器收到第一条时/)).toBeTruthy();
    expect(screen.queryByText('读取失败')).toBeNull();
  });

  it('says when the last read failed and keeps the list', async () => {
    // Arrange
    answer(body('sample-feedback'));
    // Act
    show({ lastError: 'remote command failed: no route' });
    // Assert
    expect(await screen.findByRole('article', { name: '反馈 #3' })).toBeTruthy();
    expect(screen.getByText('读取失败')).toBeTruthy(); // on the tab
    expect(screen.getByText(/remote command failed: no route/)).toBeTruthy();
  });
});
