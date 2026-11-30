// Playwright's CRBrowser asserts that every auto-attached CDP target carries a
// browserContextId. An extension service worker of the dedicated CDP Chrome
// profile (for example a component extension's thunk.js) can re-attach
// mid-run without one; the assertion then throws from a CDP event handler,
// outside any awaited call, and kills the harness although no test page was
// touched. Those targets never belong to a test, so this filter ignores
// exactly that assertion for non-page targets and keeps every other
// uncaught exception fatal.

const ASSERTION_PREFIX = 'targetInfo: ';

export function foreignTargetFromAttachAssertion(error) {
  if (!(error instanceof Error)) return null;
  if (!error.message.startsWith(ASSERTION_PREFIX)) return null;
  if (!String(error.stack ?? '').includes('_onAttachedToTarget')) return null;
  let targetInfo;
  try {
    targetInfo = JSON.parse(error.message.slice(ASSERTION_PREFIX.length));
  } catch {
    return null;
  }
  if (!targetInfo || typeof targetInfo !== 'object') return null;
  if (targetInfo.type === 'page' || targetInfo.browserContextId) return null;
  return targetInfo;
}

let installed = false;

export function installCdpTargetFilter(target = process, log = console) {
  if (target === process && installed) return;
  if (target === process) installed = true;
  target.on('uncaughtException', (error) => {
    const foreign = foreignTargetFromAttachAssertion(error);
    if (foreign) {
      log.warn(`[cdp-target-filter] ignored non-page CDP target ${foreign.type} ${foreign.url ?? ''}`);
      return;
    }
    log.error(error);
    target.exit(1);
  });
}
