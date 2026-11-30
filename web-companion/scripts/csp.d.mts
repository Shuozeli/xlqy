export declare const PROD_WS: string;
export declare function reportOrigin(dsn?: string): string | null;
export declare function cspFor(opts: { dev: boolean; wsUrl?: string; sentryDsn?: string }): string;
