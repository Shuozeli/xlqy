import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { defineConfig, loadEnv, searchForWorkspaceRoot, type Plugin } from 'vite';
import { cspFor } from './scripts/csp.mjs';

// Error reporting (docs/architecture/client-observability.md): the DSN is
// build configuration, VITE_XLQY_SENTRY_* or the shared XLQY_SENTRY_* names.
// Empty DSN: the SDK chunk is not built and the CSP gains nothing.
function reportingEnv(env: Record<string, string>): Record<string, string> {
  const pick = (name: string) => (env[`VITE_${name}`] || process.env[name] || '').trim();
  const dsn = pick('XLQY_SENTRY_DSN');
  let release = pick('XLQY_SENTRY_RELEASE');
  if (dsn && !release) {
    const manifest = readFileSync(new URL('../desktop/electron/package.json', import.meta.url), 'utf8');
    const version = /"version":\s*"([^"]+)"/.exec(manifest)?.[1] ?? '0.0.0';
    let sha = 'unknown';
    try {
      sha = execFileSync('git', ['rev-parse', '--short', 'HEAD'], { encoding: 'utf8' }).trim();
    } catch {
      // not a checkout
    }
    release = `xlqy@${version}+${sha}`;
  }
  return {
    VITE_XLQY_SENTRY_DSN: dsn,
    VITE_XLQY_SENTRY_ENVIRONMENT: pick('XLQY_SENTRY_ENVIRONMENT') || 'production',
    VITE_XLQY_SENTRY_RELEASE: release,
  };
}

// Injects the Content-Security-Policy meta (design §7). Production is strict;
// dev additionally allows the Vite HMR socket and injected <style> tags.
// React + Mantine need no inline styles in production: CSS ships as files,
// MantineProvider runs with withCssVariables/withGlobalClasses off, and
// component variables are set through the CSSOM (not blocked by style-src).
function cspPlugin(csp: string): Plugin {
  return {
    name: 'xlqy-csp',
    transformIndexHtml: (html) => html.replace('%XLQY_CSP%', csp),
  };
}

export default defineConfig(({ command, mode }) => {
  const env = loadEnv(mode, process.cwd(), 'VITE_');
  const reporting = reportingEnv(env);
  const csp = cspFor({ dev: command === 'serve', wsUrl: env.VITE_XLQY_WS_URL, sentryDsn: reporting.VITE_XLQY_SENTRY_DSN });
  return {
    plugins: [cspPlugin(csp)],
    define: Object.fromEntries(
      Object.entries(reporting).map(([name, value]) => [`import.meta.env.${name}`, JSON.stringify(value)]),
    ),
    // Reached through the Tailscale MagicDNS name (scripts/dev.mjs binds the Tailscale IP).
    // The shared reporting policy lives in client/web/observe/src.
    server: {
      allowedHosts: ['.ts.net'],
      fs: { allow: [searchForWorkspaceRoot(process.cwd()), '../client/web/observe/src'] },
    },
    preview: { allowedHosts: ['.ts.net'] },
    build: {
      target: 'es2022',
      sourcemap: false,
      // No JSON manifests in dist/ (no-JSON gate, scripts/no-json-gate.mjs).
      manifest: false,
      assetsInlineLimit: 0,
      modulePreload: { polyfill: false },
      // The vendor chunks change rarely, so returning phones keep them cached.
      chunkSizeWarningLimit: 400,
      rolldownOptions: {
        output: {
          codeSplitting: {
            groups: [
              // The lazily loaded error-report SDK (only built with a DSN).
              { name: 'sentry', test: /node_modules[\\/]@sentry[\\/]/, priority: 3 },
              { name: 'react', test: /node_modules[\\/](react|react-dom|scheduler)[\\/]/ },
              { name: 'mantine', test: /node_modules[\\/]/ },
            ],
          },
        },
        // Mantine ships "use client" directives (irrelevant for a client-only page).
        onwarn(warning, warn) {
          if (warning.code === 'MODULE_LEVEL_DIRECTIVE') return;
          warn(warning);
        },
      },
    },
    test: {
      include: ['test/**/*.test.ts', 'test/**/*.test.tsx'],
      // Component tests (*.test.tsx) opt into happy-dom with a file docblock.
      environment: 'node',
      css: false,
      setupFiles: ['test/setup-dom.ts'],
    },
  };
});
