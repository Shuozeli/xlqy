import { MantineProvider } from '@mantine/core';
import { cleanup, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Dashboard } from './Dashboard';
import { decodeReport } from './report';

const report = () =>
  decodeReport(new Uint8Array(readFileSync('src/fixtures/sample-report.bin')));

beforeAll(() => {
  // Charts measure their box; happy-dom has no layout.
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});
afterEach(cleanup);

function show(nowIso = '2026-12-08T00:00:00Z') {
  return render(
    <MantineProvider>
      <Dashboard report={report()} nowMs={Date.parse(nowIso)} refreshing={false} loadError={null} onRefresh={() => {}} />
    </MantineProvider>,
  );
}

describe('Dashboard', () => {
  it('shows the figures and who is online', () => {
    // Act
    show();
    // Assert
    expect(screen.getByText('仙侣奇缘2 · 玩家活跃')).toBeTruthy();
    expect(screen.getByText('昨天 1')).toBeTruthy();
    expect(screen.getByText('3 / 2')).toBeTruthy();
    expect(screen.getAllByText('甲侠客').length).toBeGreaterThan(0);
    expect(screen.getByText('1 小时 0 分')).toBeTruthy(); // online since 23:00:01Z
  });

  it('warns when the log has not been fetched for a long time', () => {
    // Act
    show('2026-12-09T00:00:00Z');
    // Assert
    expect(screen.getByText(/日志很久没有更新/)).toBeTruthy();
  });

  it('shows a player-typed name as text, never as markup', async () => {
    // Arrange
    const { container } = show();
    // Act
    (await screen.findByRole('tab', { name: /会话/ })).click();
    // Assert
    expect(await screen.findByText('<img src=x onerror=alert(1)>')).toBeTruthy();
    expect(container.querySelector('img')).toBeNull();
  });
});
