// Types of bridge.js for the web companion (TypeScript).
export interface ObserveConfig {
  dsn: string;
  environment: string;
  release?: string;
}

export interface SentryFacade {
  init(config: ObserveConfig, hooks: { beforeSend(event: unknown): unknown; beforeBreadcrumb(crumb: unknown): unknown }): void;
  captureException(error: unknown, hint?: unknown): unknown;
  captureMessage(message: string, hint?: unknown): unknown;
  addBreadcrumb(crumb: unknown): unknown;
}

export interface ReportBridge {
  enabled(): boolean;
  setEnabled(on: boolean): void;
  setCharacter(tag: string): void;
  panic(text: string): boolean;
  loadingFailed(stage: string, error: unknown): boolean;
  gpuFailed(message: string): boolean;
  assetFailed(url: string, reason: string): boolean;
  renderPath(path: string, detail?: string): void;
  socketOpened(): void;
  socketClosed(code: number, clean: boolean): boolean;
}

export const MARKER: string;
export function readPageConfig(document: Document): ObserveConfig | null;
export function createBridge(options: {
  window: Window;
  config: ObserveConfig | null;
  sentry: SentryFacade;
  now?: () => number;
  log?: (line: string) => void;
}): ReportBridge;
