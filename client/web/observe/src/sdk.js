// The Sentry SDK facade the bridge drives, shared by the game page bundle
// (page.js) and the web companion: `sdk` is the `@sentry/browser` module of
// the caller's own pinned dependency. Errors only, straight to the DSN host's
// envelope endpoint (GlitchTip speaks the Sentry envelope API): no tunnel,
// tracing, sessions, replay, profiling, feedback or client reports.
import { BREADCRUMB_LIMIT, CONTROL_FLOW } from "./policy.js";

export function sentryFacade(sdk) {
  return {
    init(config, hooks) {
      sdk.init({
        dsn: config.dsn,
        environment: config.environment,
        release: config.release,
        sendDefaultPii: false,
        sampleRate: 1,
        maxBreadcrumbs: BREADCRUMB_LIMIT,
        sendClientReports: false,
        defaultIntegrations: false,
        integrations: [
          sdk.eventFiltersIntegration(),
          sdk.functionToStringIntegration(),
          sdk.browserApiErrorsIntegration(),
          // The last log lines: console breadcrumbs come from consoleIntegration
          // (SDK 11); no DOM, fetch or history noise.
          sdk.consoleIntegration(),
          sdk.breadcrumbsIntegration({ console: true, dom: false, fetch: false, xhr: false, history: false, sentry: false }),
          sdk.globalHandlersIntegration(),
          sdk.linkedErrorsIntegration(),
          sdk.dedupeIntegration(),
          sdk.httpContextIntegration(),
        ],
        ignoreErrors: [CONTROL_FLOW],
        beforeSend: hooks.beforeSend,
        beforeBreadcrumb: hooks.beforeBreadcrumb,
      });
    },
    captureException: (error, hint) => sdk.captureException(error, hint),
    captureMessage: (message, hint) => sdk.captureMessage(message, hint),
    addBreadcrumb: (crumb) => sdk.addBreadcrumb(crumb),
  };
}
