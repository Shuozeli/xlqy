// Types of policy.js for the web companion (TypeScript).
export const OPT_OUT_KEY: string;
export function observeConfig(page: { dsn?: string; environment?: string; release?: string }): import('./bridge.js').ObserveConfig | null;
export function reportingAllowed(storage: Pick<Storage, 'getItem'> | null): boolean;
export function parseDsn(dsn: string): { origin: string; envelope: string; canonical: string } | null;
