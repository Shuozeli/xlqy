import { defineConfig, loadEnv, type Plugin } from 'vite';
import { cspFor } from './scripts/csp.mjs';

function cspPlugin(csp: string): Plugin {
  return {
    name: 'xlqy-phone-csp',
    transformIndexHtml: (html) => html.replace('%XLQY_CSP%', csp),
  };
}

export default defineConfig(({ command, mode }) => {
  const env = loadEnv(mode, process.cwd(), 'VITE_');
  const csp = cspFor({ dev: command === 'serve', wsUrl: env.VITE_XLQY_WS_URL });
  return {
    // Relative, so the same build runs at a domain root or below a path.
    base: './',
    plugins: [cspPlugin(csp)],
    server: { allowedHosts: ['.ts.net'] },
    preview: { allowedHosts: ['.ts.net'] },
    build: {
      target: 'es2022',
      sourcemap: false,
      manifest: false,
      assetsInlineLimit: 0,
      modulePreload: { polyfill: false },
    },
    test: {
      include: ['test/**/*.test.ts', 'test/**/*.test.tsx'],
      environment: 'happy-dom',
      css: false,
    },
  };
});
