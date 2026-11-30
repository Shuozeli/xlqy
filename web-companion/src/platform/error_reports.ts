// Error reporting of the companion page (docs/architecture/client-observability.md).
// The DSN is build configuration (VITE_XLQY_SENTRY_DSN, else XLQY_SENTRY_DSN,
// injected by vite.config.ts). Empty: the SDK chunk is not even built and
// nothing is sent. Otherwise the pinned Sentry SDK loads as its own chunk
// after start-up and reports straight to the DSN host (GlitchTip). The
// 发送错误报告 switch is remembered per browser (`xlqy.error-reports`).
// Nothing from client/web/observe is imported here: the policy and the SDK
// stay in the lazy chunk (error_reports_sdk.ts), outside the page budget.
import type { ReportBridge } from '../../../client/web/observe/src/bridge.js';

/** client/web/observe/src/policy.js OPT_OUT_KEY (bridge.js reads it at load). */
const OPT_OUT_KEY = 'xlqy.error-reports';

declare global {
  interface Window {
    xlqyReport?: ReportBridge;
  }
}

export interface ErrorReportStore {
  load(): boolean;
  save(on: boolean): void;
}

export function browserErrorReportStore(storage: () => Storage = () => localStorage): ErrorReportStore {
  return {
    load() {
      try {
        return storage().getItem(OPT_OUT_KEY) !== '0';
      } catch {
        return true;
      }
    },
    save(on) {
      try {
        storage().setItem(OPT_OUT_KEY, on ? '1' : '0');
      } catch {
        /* private mode or blocked storage: the choice holds for this page */
      }
    },
  };
}

/** Load the SDK chunk and start reporting (no-op without a DSN). */
export async function startErrorReports(): Promise<void> {
  if (!import.meta.env.VITE_XLQY_SENTRY_DSN) return;
  const { startSdk } = await import('./error_reports_sdk');
  const bridge = startSdk(window, {
    dsn: import.meta.env.VITE_XLQY_SENTRY_DSN as string,
    environment: import.meta.env.VITE_XLQY_SENTRY_ENVIRONMENT as string | undefined,
    release: import.meta.env.VITE_XLQY_SENTRY_RELEASE as string | undefined,
  });
  if (bridge) window.xlqyReport = bridge;
}

/** 发送错误报告 changed: remembered and applied at once. */
export function setErrorReports(store: ErrorReportStore, on: boolean): void {
  store.save(on);
  if (typeof window !== 'undefined') window.xlqyReport?.setEnabled(on);
}
