import { defineConfig } from 'vitest/config';

// The page is served by the Rust binary (`serve --web-dir web/dist`).
// For development, `pnpm dev` proxies /api to a running server:
// DASHBOARD_API=http://<host>:<port> (default http://127.0.0.1:9993) and
// binds to TAILSCALE_IP when set.
export default defineConfig({
  base: './',
  build: {
    outDir: 'dist',
    target: 'es2022',
    sourcemap: false,
    // No JSON manifests in dist/ (no-JSON gate, scripts/no-json-gate.mjs).
    manifest: false,
    chunkSizeWarningLimit: 1500,
    rolldownOptions: {
      // Mantine ships "use client" directives (irrelevant for a client-only page).
      onwarn(warning, warn) {
        if (warning.code === 'MODULE_LEVEL_DIRECTIVE') return;
        warn(warning);
      },
    },
  },
  server: {
    host: process.env.TAILSCALE_IP || '127.0.0.1',
    proxy: {
      // ws: the live socket goes through too.
      '/api': { target: process.env.DASHBOARD_API || 'http://127.0.0.1:9993', ws: true },
    },
  },
  test: {
    environment: 'happy-dom',
    include: ['src/**/*.test.ts', 'src/**/*.test.tsx'],
  },
});
