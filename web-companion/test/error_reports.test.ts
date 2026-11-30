import { describe, expect, it } from 'vitest';
import { cspFor, reportOrigin } from '../scripts/csp.mjs';
import { browserErrorReportStore, setErrorReports } from '../src/platform/error_reports';
import { reportingConfig } from '../src/platform/error_reports_sdk';

function memoryStorage(entries: Record<string, string> = {}): Storage {
  const map = new Map(Object.entries(entries));
  return {
    getItem: (key: string) => map.get(key) ?? null,
    setItem: (key: string, value: string) => void map.set(key, value),
    removeItem: (key: string) => void map.delete(key),
    clear: () => map.clear(),
    key: () => null,
    get length() {
      return map.size;
    },
  };
}

describe('error reports (companion)', () => {
  it('is on by default and remembers the 发送错误报告 opt-out', () => {
    // Arrange
    const storage = memoryStorage();
    const store = browserErrorReportStore(() => storage);

    // Act
    const before = store.load();
    setErrorReports(store, false);
    const after = store.load();

    // Assert
    expect(before).toBe(true);
    expect(after).toBe(false);
    expect(storage.getItem('xlqy.error-reports')).toBe('0');
  });

  it('has no configuration without a DSN', () => {
    // Arrange
    const env = { dsn: '', environment: 'production' };

    // Act
    const config = reportingConfig(env);

    // Assert
    expect(config).toBeNull();
  });

  it('allows connect-src to the DSN host only when a DSN is configured', () => {
    // Arrange
    const dsn = 'https://k3y@errors.example.test/7';

    // Act
    const withDsn = cspFor({ dev: false, sentryDsn: dsn });
    const without = cspFor({ dev: false, sentryDsn: '' });

    // Assert
    expect(reportOrigin(dsn)).toBe('https://errors.example.test');
    expect(withDsn).toMatch(/connect-src [^;]*https:\/\/errors\.example\.test/);
    expect(without).not.toContain('errors.example.test');
  });
});
