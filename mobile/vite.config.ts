import { resolve } from 'node:path';
import { defineConfig, loadEnv, type Plugin } from 'vite';
import { cspFor } from './scripts/csp.mjs';

function cspPlugin(csp: string): Plugin {
  return {
    name: 'xlqy-mobile-csp',
    transformIndexHtml: (html) => html.replace('%XLQY_CSP%', csp),
  };
}

export default defineConfig(({ command, mode }) => {
  const env = loadEnv(mode, process.cwd(), 'VITE_');
  const csp = cspFor({ dev: command === 'serve', wsUrl: env.VITE_XLQY_WS_URL });
  return {
    plugins: [cspPlugin(csp)],
    server: { allowedHosts: ['.ts.net'] },
    preview: { allowedHosts: ['.ts.net'] },
    build: {
      target: 'es2022',
      sourcemap: false,
      manifest: false,
      assetsInlineLimit: 0,
      modulePreload: { polyfill: false },
      rollupOptions: {
        input: {
          main: resolve(import.meta.dirname, 'index.html'),
          // M0 renderer spike (docs/mobile-redesign.md §8); not part of the app.
          spike: resolve(import.meta.dirname, 'spike.html'),
        },
      },
    },
    test: {
      include: ['test/**/*.test.ts', 'test/**/*.test.tsx'],
      environment: 'happy-dom',
      css: false,
    },
  };
});
