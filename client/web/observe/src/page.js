// Error reporting of the game page (browser web client and the Electron
// window): bundled with the pinned Sentry browser SDK into
// dist/xlqy-observe.js and inlined into client/index.html before loading.js.
//
// Always defines `window.xlqyReport` (the bridge the WASM client and
// loading.js call); without a DSN in the page every method is a no-op and
// Sentry is never initialised, so nothing is sent.
import {
  addBreadcrumb,
  breadcrumbsIntegration,
  browserApiErrorsIntegration,
  captureException,
  captureMessage,
  consoleIntegration,
  dedupeIntegration,
  eventFiltersIntegration,
  functionToStringIntegration,
  globalHandlersIntegration,
  httpContextIntegration,
  init,
  linkedErrorsIntegration,
} from "@sentry/browser";
import { createBridge, readPageConfig } from "./bridge.js";
import { sentryFacade } from "./sdk.js";

const sdk = {
  addBreadcrumb,
  breadcrumbsIntegration,
  browserApiErrorsIntegration,
  captureException,
  captureMessage,
  consoleIntegration,
  dedupeIntegration,
  eventFiltersIntegration,
  functionToStringIntegration,
  globalHandlersIntegration,
  httpContextIntegration,
  init,
  linkedErrorsIntegration,
};

const root = typeof window !== "undefined" ? window : globalThis;
if (root.document) {
  root.xlqyReport = createBridge({
    window: root,
    config: readPageConfig(root.document),
    sentry: sentryFacade(sdk),
  });
}
