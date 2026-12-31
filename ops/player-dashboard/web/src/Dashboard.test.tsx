import { MantineProvider } from '@mantine/core';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { Dashboard } from './Dashboard';
import { decodeReport } from './report';

const report = () => decodeReport(new Uint8Array(readFileSync('src/fixtures/sample-report.bin')));

beforeAll(() => {
  // Charts measure their box; happy-dom has no layout.
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function show(nowIso = '2026-12-08T00:00:00Z') {
  return render(
    <MantineProvider>
      <Dashboard
        report={report()}
        nowMs={Date.parse(nowIso)}
        live="live"
        refreshing={false}
        loadError={null}
        onRefresh={() => {}}
      />
    </MantineProvider>,
  );
}

describe('Dashboard', () => {
  it('shows the figures and what each online player is doing', () => {
    // Act
    show();
    // Assert
    expect(screen.getByText('仙侣奇缘2 · 玩家监控')).toBeTruthy();
    expect(screen.getByRole('tab', { name: '实时' })).toBeTruthy();
    expect(screen.getAllByText('实时')).toHaveLength(2); // the tab and the live badge
    expect(screen.getByText('昨天 1')).toBeTruthy();
    expect(screen.getByText('3 / 2')).toBeTruthy();
    expect(screen.getByText('挂机')).toBeTruthy();
    expect(screen.getByText('小妖×3')).toBeTruthy();
    expect(screen.getByText(/账号 acct-a · 已在线 1 小时 0 分/)).toBeTruthy();
    expect(screen.getAllByText('击败了小妖，经验+130').length).toBe(2); // card and feed
    expect(screen.getByText('800/1000')).toBeTruthy();
    expect(screen.getByText('最近一分钟：攻击×4、移动×2')).toBeTruthy();
    expect(screen.getByText(/杭州城（10140, 10265）/)).toBeTruthy();
    expect(screen.queryByText('聊天')).toBeNull(); // chat is never logged
  });

  it('warns when the save has not been read for a long time', () => {
    // Act
    show('2026-12-09T00:00:00Z');
    // Assert
    expect(screen.getByText(/存档很久没有读到了/)).toBeTruthy();
  });

  it('shows a player-typed name as text, never as markup', async () => {
    // Arrange
    const { container } = show();
    // Act
    (await screen.findByRole('tab', { name: /上线记录/ })).click();
    // Assert
    expect(await screen.findByText('<img src=x onerror=alert(1)>')).toBeTruthy();
    expect(container.querySelector('img, b')).toBeNull();
  });

  it('has a 反馈 tab with the number of new ones', async () => {
    // Arrange
    const list = readFileSync('src/fixtures/sample-feedback.bin');
    vi.stubGlobal('fetch', vi.fn(async () => new Response(list)));
    show();
    // Act
    fireEvent.click(screen.getByRole('tab', { name: /反馈\s*2/ }));
    // Assert
    expect(await screen.findByRole('article', { name: '反馈 #3' })).toBeTruthy();
  });

  it('opens a player history from a name', async () => {
    // Arrange
    const detail = readFileSync('src/fixtures/sample-detail.bin');
    const fetch = vi.fn(async () => new Response(detail, { headers: { 'content-type': 'application/x-flatbuffers' } }));
    vi.stubGlobal('fetch', fetch);
    show();
    // Act
    fireEvent.click(screen.getAllByRole('button', { name: '甲侠客' })[0]);
    // Assert
    expect(await screen.findByText('在线 · 挂机')).toBeTruthy();
    expect(await screen.findByText('加载更早的日志')).toBeTruthy();
    expect(screen.getAllByText('474,441')).toHaveLength(2); // the card and the drawer
    expect(fetch).toHaveBeenCalledWith('api/player/acct-a/%E7%94%B2%E4%BE%A0%E5%AE%A2', expect.anything());
  });
});
