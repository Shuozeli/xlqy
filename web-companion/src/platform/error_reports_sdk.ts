// The lazily loaded reporting chunk: the pinned Sentry browser SDK and the
// shared bridge (client/web/observe). Imported only by error_reports.ts when
// the build has a DSN; bundle-budget.mjs gives this chunk its own budget.
// Named imports only: the namespace would pull replay and feedback in.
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
} from '@sentry/browser';
import { createBridge } from '../../../client/web/observe/src/bridge.js';
import type { ObserveConfig, ReportBridge } from '../../../client/web/observe/src/bridge.js';
import { observeConfig } from '../../../client/web/observe/src/policy.js';
import { sentryFacade } from '../../../client/web/observe/src/sdk.js';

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

/** The build's reporting configuration; null for a missing or invalid DSN. */
export function reportingConfig(env: { dsn?: string; environment?: string; release?: string }): ObserveConfig | null {
  return observeConfig(env);
}

/** The started bridge, or null when the DSN is not a project DSN. */
export function startSdk(window: Window, env: { dsn?: string; environment?: string; release?: string }): ReportBridge | null {
  const config = reportingConfig(env);
  return config ? createBridge({ window, config, sentry: sentryFacade(sdk) }) : null;
}
