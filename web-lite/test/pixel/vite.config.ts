import { defineConfig } from 'vite';
export default defineConfig({ root: import.meta.dirname, base: './', build: { target: 'es2022', assetsInlineLimit: 0, rollupOptions: { input: 'test/pixel/gallery.html' } } });
