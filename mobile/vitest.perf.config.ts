import { defineConfig } from 'vitest/config';

/** Measures frame times on a device; not part of the E2E run. */
export default defineConfig({
  test: {
    include: ['test/perf/**/*.perf.test.ts'],
    testTimeout: 600_000,
    hookTimeout: 120_000,
    fileParallelism: false,
  },
});
