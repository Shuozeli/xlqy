import { createRoot } from 'react-dom/client';
import { GameDriver, TICK_MS } from './app/driver';
import { gameServerUrl } from './config';
import init, { WebFacade } from './generated/facade/xlqy_web_facade.js';
import { browserAccountStore } from './platform/remembered_account';
import { browserLoginStore } from './platform/remembered_login';
import { browserLocaleStore } from './platform/locale_pref';
import { startErrorReports } from './platform/error_reports';
import { fetchStaticBytes } from './platform/static_asset';
import type { SocketLike } from './platform/socket';
import { Root } from './ui/Root';
import './styles/mantine.css';
import './styles/app.css';

// Smoke observability: CSP violations are counted on <html data-csp-violations>
// (the browser smoke scripts require none; Mantine must not need inline styles).
document.addEventListener('securitypolicyviolation', (event) => {
  const root = document.documentElement;
  root.dataset.cspViolations = String(Number(root.dataset.cspViolations ?? '0') + 1);
  root.dataset.cspLast = `${event.effectiveDirective} ${event.blockedURI} ${event.sample}`;
});

async function start(root: HTMLElement): Promise<void> {
  // Error reporting first, so a failing start-up is reported (no DSN: no-op).
  if (import.meta.env.VITE_XLQY_SENTRY_DSN) void startErrorReports().catch(() => {});
  await init();
  const accounts = browserAccountStore();
  const driver = new GameDriver({
    facade: new WebFacade(accounts.load()),
    url: gameServerUrl(),
    createSocket: (url, protocol) => new WebSocket(url, protocol) as unknown as SocketLike,
    accounts,
    logins: browserLoginStore(),
    locales: browserLocaleStore(),
    systemLanguage: navigator.language,
    loadAsset: fetchStaticBytes,
  });
  setInterval(() => driver.tick(), TICK_MS);
  createRoot(root).render(<Root driver={driver} />);
}

const root = document.getElementById('app');
if (root) {
  start(root).catch(() => {
    // The facade (and its tables) may be what failed to load: the remembered
    // or browser language picks the text directly (a stored `zh`/`en` code
    // reads like a language tag). The English text sits in index.html
    // (`data-failed-en`) to keep the JS budget.
    root.textContent = /^zh/i.test(browserLocaleStore().load() ?? navigator.language)
      ? '网页版加载失败，请刷新页面重试。'
      : root.dataset.failedEn!;
  });
}
